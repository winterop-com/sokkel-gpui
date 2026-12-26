//! Clip timeline (sokkel-design `parts/clip-timeline`): the timeline of a video editor, with more
//! than one track.

mod draw;
mod edit;
mod model;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, DragMoveEvent, ElementId, Entity, KeyDownEvent, Modifiers, MouseButton, MouseMoveEvent, MouseUpEvent,
    PinchEvent, Pixels, Point, Role, ScrollEvent, ScrollHandle, SharedString, Window, canvas, div, point, prelude::*,
    px,
};
use sokkel_gpui::{DragData, PaintExt, TextExt, TextRole, phrase, scroll_state, spoken, tokens, word};

use edit::{Edit, Grip, Landing};
use model::NEAR;
pub use model::{
    CLIP_ZOOM_MAX, CLIP_ZOOM_MIN, ClipChange, ClipTrackKind, TimelineClip, TimelineTrack, TrackChange, clip_fit_zoom,
    clip_zoom_step, format_timecode, place_clip,
};

/// A track's header and lane, and the ruler over them.
const ROW: Pixels = px(56.0);
const RULER: Pixels = px(32.0);
/// How near an edge comes to a time before it snaps to it.
const SNAP: f32 = 8.0;
const GRIP: Pixels = px(8.0);
/// How far a press goes before it is a drag.
const SLOP: f64 = 4.0;

/// A thing from another part that the user dropped on a track.
#[derive(Clone, Debug)]
pub struct ClipDrop {
    pub data: DragData,
    pub track: SharedString,
    /// The position of the drop. It snaps, and does not overlap the clips of the track when the
    /// length is known.
    pub at: f64,
}

/// A request to cut a clip in two.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipSplit {
    pub id: SharedString,
    /// The position of the cut, in seconds of the timeline.
    pub at: f64,
}

/// A request to delete clips.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipDelete {
    pub ids: Vec<SharedString>,
    /// Whether the clips after them move to fill the space, because the user held Shift.
    pub close_gap: bool,
}

/// A press on a toggle in the header of a track.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipTrackChange {
    pub track: SharedString,
    pub change: TrackChange,
}

type Hear<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;
type Accepts = Rc<dyn Fn(&DragData, &TimelineTrack) -> bool>;
type Lasts = Rc<dyn Fn(&DragData) -> Option<f64>>;

/// A timeline that fills its box, which must have a size. The app holds the edit and applies the
/// changes from the handlers. An action without a handler (move, split, delete, drop) is not
/// available.
#[derive(IntoElement)]
pub struct ClipTimeline {
    id: ElementId,
    model: Model,
}

#[derive(Clone)]
struct Model {
    tracks: Rc<[TimelineTrack]>,
    clips: Rc<[TimelineClip]>,
    duration: f64,
    playhead: f64,
    selected: Rc<[SharedString]>,
    zoom: Option<f32>,
    fps: f64,
    snap: bool,
    hears_playhead: Option<Hear<f64>>,
    hears_selected: Option<Hear<[SharedString]>>,
    hears_clips: Option<Hear<[ClipChange]>>,
    hears_split: Option<Hear<ClipSplit>>,
    hears_delete: Option<Hear<ClipDelete>>,
    hears_drop: Option<Hear<ClipDrop>>,
    accepts: Option<Accepts>,
    lasts: Option<Lasts>,
    hears_track: Option<Hear<ClipTrackChange>>,
    hears_zoom: Option<Hear<f32>>,
    hears_fit: Option<Hear<f32>>,
}

impl ClipTimeline {
    pub fn new(
        id: impl Into<ElementId>,
        tracks: impl IntoIterator<Item = TimelineTrack>,
        clips: impl IntoIterator<Item = TimelineClip>,
    ) -> Self {
        let model = Model {
            tracks: tracks.into_iter().collect(),
            clips: clips.into_iter().collect(),
            duration: 0.0,
            playhead: 0.0,
            selected: Rc::new([]),
            zoom: None,
            fps: 30.0,
            snap: true,
            hears_playhead: None,
            hears_selected: None,
            hears_clips: None,
            hears_split: None,
            hears_delete: None,
            hears_drop: None,
            accepts: None,
            lasts: None,
            hears_track: None,
            hears_zoom: None,
            hears_fit: None,
        };
        Self { id: id.into(), model }
    }

    /// The length of the edit, in seconds. The ruler continues farther when a clip does.
    pub fn duration(mut self, seconds: f64) -> Self {
        self.model.duration = seconds;
        self
    }

    /// The position of the playhead, in seconds.
    pub fn playhead(mut self, seconds: f64) -> Self {
        self.model.playhead = seconds;
        self
    }

    pub fn selected(mut self, ids: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.model.selected = ids.into_iter().map(Into::into).collect();
        self
    }

    /// The width of one second, in px. The default fits the length to the lanes.
    pub fn zoom(mut self, zoom: impl Into<Option<f32>>) -> Self {
        self.model.zoom = zoom.into();
        self
    }

    pub fn fps(mut self, fps: f64) -> Self {
        self.model.fps = fps;
        self
    }

    /// Whether a dragged edge snaps to the playhead, to the end of another clip and to 0. The
    /// default is true.
    pub fn snap(mut self, snap: bool) -> Self {
        self.model.snap = snap;
        self
    }

    /// Called when a press on the ruler or a key moves the playhead. The position is that of a
    /// frame.
    pub fn on_playhead_change(mut self, hear: impl Fn(&f64, &mut Window, &mut App) + 'static) -> Self {
        self.model.hears_playhead = Some(Rc::new(hear));
        self
    }

    /// Called with the ids of all clips in the new selection.
    pub fn on_select(mut self, hear: impl Fn(&[SharedString], &mut Window, &mut App) + 'static) -> Self {
        self.model.hears_selected = Some(Rc::new(hear));
        self
    }

    /// Lets the user move and trim clips. The function is called with the changes of each clip.
    pub fn on_clips_change(mut self, hear: impl Fn(&[ClipChange], &mut Window, &mut App) + 'static) -> Self {
        self.model.hears_clips = Some(Rc::new(hear));
        self
    }

    /// Lets the user split each selected clip at the playhead with S.
    pub fn on_split(mut self, hear: impl Fn(&ClipSplit, &mut Window, &mut App) + 'static) -> Self {
        self.model.hears_split = Some(Rc::new(hear));
        self
    }

    /// Lets the user delete the selected clips with Delete and Backspace.
    pub fn on_delete(mut self, hear: impl Fn(&ClipDelete, &mut Window, &mut App) + 'static) -> Self {
        self.model.hears_delete = Some(Rc::new(hear));
        self
    }

    /// Called when the user drops a thing from another part, with [`DragData`], on a track.
    pub fn on_drop(mut self, hear: impl Fn(&ClipDrop, &mut Window, &mut App) + 'static) -> Self {
        self.model.hears_drop = Some(Rc::new(hear));
        self
    }

    /// Whether a track accepts a thing. The default is every thing. A locked track accepts nothing.
    pub fn accepts(mut self, accepts: impl Fn(&DragData, &TimelineTrack) -> bool + 'static) -> Self {
        self.model.accepts = Some(Rc::new(accepts));
        self
    }

    /// The length of a thing that the user drags in, in seconds, when it is known. The thing then
    /// does not overlap the clips of the track.
    pub fn drop_duration(mut self, lasts: impl Fn(&DragData) -> Option<f64> + 'static) -> Self {
        self.model.lasts = Some(Rc::new(lasts));
        self
    }

    /// Called on a press of a toggle in a header: mute or hide, and lock.
    pub fn on_track_change(mut self, hear: impl Fn(&ClipTrackChange, &mut Window, &mut App) + 'static) -> Self {
        self.model.hears_track = Some(Rc::new(hear));
        self
    }

    /// Called with a new zoom from the wheel or a pinch. The app then sets it with
    /// [`ClipTimeline::zoom`]. Without this handler, the timeline controls its own zoom.
    pub fn on_zoom_change(mut self, hear: impl Fn(&f32, &mut Window, &mut App) + 'static) -> Self {
        self.model.hears_zoom = Some(Rc::new(hear));
        self
    }

    /// Called with the zoom that fits the length to the lanes, each time it changes. Use it for the
    /// zoom buttons of an app.
    pub fn on_fit_change(mut self, hear: impl Fn(&f32, &mut Window, &mut App) + 'static) -> Self {
        self.model.hears_fit = Some(Rc::new(hear));
        self
    }
}

/// A clip in hand.
#[derive(Clone)]
struct Carry {
    clip: SharedString,
    grip: Grip,
    pressed: Point<Pixels>,
    /// How far from the edge it carries the pointer was pressed, in seconds.
    grab: f64,
    /// Where the pointer is, once it has gone far enough to be a drag.
    at: Option<Point<Pixels>>,
}

/// What a timeline keeps between frames.
#[derive(Default)]
struct Held {
    zoom: Option<f32>,
    fit: f32,
    /// A zoom asked for: the time that stays under the pointer, how far in from the lanes' start
    /// that is, and the zoom it is asked from.
    anchor: Option<(f64, Pixels, f32)>,
    /// Whether the playhead has been brought into sight since it was last moved by a key.
    in_sight: bool,
    carry: Option<Carry>,
    /// The press that is ending was a drag, not a click.
    dragged: bool,
    /// A thing from outside over the lanes.
    visitor: Option<(DragData, Point<Pixels>)>,
    /// The clip that had the focus last, which stays drawn wherever the lanes are scrolled: the keys
    /// go to it.
    focused: Option<SharedString>,
    /// What the last change did.
    said: SharedString,
}

/// The timeline as one frame draws it, shared by its handlers.
#[derive(Clone)]
struct Scene {
    id: ElementId,
    model: Model,
    held: Entity<Held>,
    scroll: ScrollHandle,
    /// The lanes' box in the window, as last drawn.
    lanes: Rc<Cell<Bounds<Pixels>>>,
    /// How wide a second is, in px.
    pps: f32,
    /// How wide the lanes are inside their scroller, and what shows of them.
    width: Pixels,
    room: gpui::Size<Pixels>,
    fit: f32,
}

impl Scene {
    fn edit(&self) -> Edit<'_> {
        Edit {
            tracks: &self.model.tracks,
            clips: &self.model.clips,
            playhead: self.model.playhead,
            fps: self.model.fps,
            snap: self.model.snap,
            reach: f64::from(SNAP / self.pps),
        }
    }

    fn timecode(&self, seconds: f64) -> String {
        format_timecode(seconds, self.model.fps)
    }

    fn chosen(&self) -> Vec<&TimelineClip> {
        let clips = self.model.clips.iter();
        clips.filter(|clip| self.model.selected.contains(&clip.id)).collect()
    }

    /// How far a time stands from the lanes' own start.
    fn x(&self, time: f64) -> Pixels {
        px(time as f32 * self.pps)
    }

    /// The time under a point of the window.
    fn time_at(&self, x: Pixels) -> f64 {
        let along = x - self.lanes.get().left() - self.scroll.offset().x;
        f64::from(along / px(self.pps))
    }

    fn track_at(&self, at: Point<Pixels>) -> Option<&TimelineTrack> {
        let lanes = self.lanes.get();
        let down = at.y - lanes.top() - self.scroll.offset().y;
        (lanes.contains(&at) && down >= px(0.0)).then(|| self.model.tracks.get((down / ROW) as usize))?
    }

    fn total(&self) -> f64 {
        length(&self.model)
    }

    /// The frame at a time, or the nearest the lanes reach.
    fn within_reach(&self, time: f64) -> f64 {
        let edit = self.edit();
        let last = edit.to_frame(f64::from(self.width / px(self.pps)));
        edit.to_frame(time).clamp(0.0, last)
    }

    fn seek(&self, time: f64, window: &mut Window, cx: &mut App) {
        let at = self.within_reach(time);
        if let Some(hear) = self.model.hears_playhead.as_ref()
            && (at - self.model.playhead).abs() > NEAR
        {
            hear(&at, window, cx);
        }
    }

    fn choose(&self, clip: &SharedString, adding: bool, window: &mut Window, cx: &mut App) {
        let Some(hear) = &self.model.hears_selected else { return };
        let mut next = if adding {
            self.model.selected.to_vec()
        } else {
            Vec::new()
        };
        match next.iter().position(|id| id == clip) {
            Some(at) => {
                next.remove(at);
            }
            None => next.push(clip.clone()),
        }
        hear(&next, window, cx);
    }

    /// Where the clip in hand would land, and which it is.
    fn carried(&self, held: &Held) -> Option<(&TimelineClip, Grip, Landing)> {
        let carry = held.carry.as_ref()?;
        let at = carry.at?;
        let clip = self.model.clips.iter().find(|clip| clip.id == carry.clip)?;
        let asked = self.time_at(at.x) - carry.grab;
        let landing = self.edit().carry(clip, carry.grip, asked, self.track_at(at))?;
        Some((clip, carry.grip, landing))
    }

    /// Where a thing from outside would land, on a track that takes it.
    fn arriving(&self, data: &DragData, at: Point<Pixels>) -> Option<Landing> {
        self.model.hears_drop.as_ref()?;
        let track = self.track_at(at)?;
        let taken = !track.locked && self.model.accepts.as_ref().is_none_or(|accepts| accepts(data, track));
        let lasts = self.model.lasts.as_ref().and_then(|lasts| lasts(data));
        taken.then(|| self.edit().arrive(self.time_at(at.x), lasts, track))
    }

    fn grab(&self, clip: &TimelineClip, at: Point<Pixels>, cx: &mut App) {
        let time = self.time_at(at.x);
        let from_end = self.x(clip.end() - time);
        let grip = if from_end <= GRIP {
            Grip::End
        } else if self.x(time - clip.start) <= GRIP {
            Grip::Start
        } else {
            Grip::Move
        };
        let edge = if grip == Grip::End { clip.end() } else { clip.start };
        self.held.update(cx, |held, _| {
            held.dragged = false;
            held.carry = Some(Carry {
                clip: clip.id.clone(),
                grip,
                pressed: at,
                grab: time - edge,
                at: None,
            });
        });
    }

    fn say(&self, words: SharedString, cx: &mut App) {
        self.held.update(cx, |held, cx| {
            held.said = words;
            cx.notify();
        });
    }

    fn say_blocked(&self, clip: &SharedString, cx: &mut App) {
        let words = phrase(cx, "clipTimeline.blocked", &[("clip", clip.into())]);
        self.say(words, cx);
    }

    fn track_name(&self, id: &SharedString) -> SharedString {
        let track = self.model.tracks.iter().find(|track| track.id == *id);
        track.map_or_else(|| id.clone(), |track| track.name.clone())
    }

    fn say_change(&self, change: &ClipChange, cx: &mut App) {
        let Some(clip) = self.model.clips.iter().find(|clip| clip.id == change.id) else {
            return;
        };
        let words = match change.duration {
            Some(length) => {
                let args = [("clip", (&clip.label).into()), ("length", self.timecode(length).into())];
                phrase(cx, "clipTimeline.trimmed", &args)
            }
            None => {
                let track = change.track.as_ref().map(|track| self.track_name(track));
                let args = [
                    ("clip", (&clip.label).into()),
                    ("track", track.unwrap_or_else(|| "undefined".into()).into()),
                    ("at", self.timecode(change.start.unwrap_or(clip.start)).into()),
                ];
                phrase(cx, "clipTimeline.moved", &args)
            }
        };
        self.say(words, cx);
    }

    fn let_go(&self, window: &mut Window, cx: &mut App) {
        let (change, blocked) = {
            let carried = self.carried(self.held.read(cx));
            let blocked = carried.as_ref().filter(|(_, _, landing)| !landing.fits);
            let blocked = blocked.map(|(clip, ..)| clip.label.clone());
            let change = carried.and_then(|(clip, _, landing)| self.edit().change(clip, &landing));
            (change, blocked)
        };
        if self.model.hears_clips.is_some()
            && let Some(clip) = &blocked
        {
            self.say_blocked(clip, cx);
        }
        self.held.update(cx, |held, cx| {
            held.dragged = held.carry.take().is_some_and(|carry| carry.at.is_some());
            cx.notify();
        });
        if let (Some(change), Some(hear)) = (change, &self.model.hears_clips) {
            self.say_change(&change, cx);
            hear(&[change], window, cx);
        }
    }

    /// Asks for `by` times the zoom, the time under `x` staying there.
    fn zoom_by(&self, by: f32, x: Pixels, window: &mut Window, cx: &mut App) {
        let floor = (self.fit / 2.0).clamp(CLIP_ZOOM_MIN, CLIP_ZOOM_MAX);
        let next = (self.pps * by).clamp(floor, CLIP_ZOOM_MAX);
        if (next - self.pps).abs() < 1e-6 {
            return;
        }
        let anchor = (self.time_at(x), x - self.lanes.get().left(), self.pps);
        self.held.update(cx, |held, cx| {
            held.anchor = Some(anchor);
            if self.model.hears_zoom.is_none() {
                held.zoom = Some(next);
            }
            cx.notify();
        });
        if let Some(hear) = &self.model.hears_zoom {
            hear(&next, window, cx);
        }
    }

    /// What a key does while the focus is inside.
    fn key(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        let Modifiers {
            shift,
            alt,
            platform,
            control,
            ..
        } = event.keystroke.modifiers;
        if platform || control {
            return;
        }
        let edit = self.edit();
        let chosen = self.chosen();
        let trims = |grip| edit.trim_to_playhead(&chosen, grip);
        let key = event.keystroke.key.as_str();
        let to = match key {
            "left" | "right" => {
                let way = if key == "left" { -1.0 } else { 1.0 };
                if alt {
                    let changes = match edit.nudge(&chosen, way * edit.frame()) {
                        Ok(changes) => changes,
                        Err(clip) => {
                            if self.model.hears_clips.is_some() {
                                self.say_blocked(&clip.label, cx);
                            }
                            Vec::new()
                        }
                    };
                    self.changed(changes, window, cx);
                    return;
                }
                self.model.playhead + way * if shift { 1.0 } else { edit.frame() }
            }
            "home" => 0.0,
            "end" => self.total(),
            "i" if !alt => return self.changed(trims(Grip::Start), window, cx),
            "o" if !alt => return self.changed(trims(Grip::End), window, cx),
            "s" if !alt => {
                let Some(hear) = &self.model.hears_split else { return };
                cx.stop_propagation();
                for clip in edit.split(&chosen) {
                    let split = ClipSplit {
                        id: clip.id.clone(),
                        at: edit.to_frame(self.model.playhead),
                    };
                    let args = [("clip", (&clip.label).into()), ("at", self.timecode(split.at).into())];
                    self.say(phrase(cx, "clipTimeline.split", &args), cx);
                    hear(&split, window, cx);
                }
                return;
            }
            "delete" | "backspace" => {
                let free = chosen.iter().filter(|clip| !edit.locked(clip));
                let ids: Vec<_> = free.map(|clip| clip.id.clone()).collect();
                if let Some(hear) = self.model.hears_delete.as_ref().filter(|_| !ids.is_empty()) {
                    cx.stop_propagation();
                    let args = [("count", ids.len().into()), ("ripple", shift.to_string().into())];
                    self.say(phrase(cx, "clipTimeline.deleted", &args), cx);
                    hear(&ClipDelete { ids, close_gap: shift }, window, cx);
                }
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        self.held.update(cx, |held, _| held.in_sight = false);
        let at = self.timecode(self.within_reach(to));
        self.say(phrase(cx, "clipTimeline.at", &[("at", at.into())]), cx);
        self.seek(to, window, cx);
    }

    fn changed(&self, changes: Vec<ClipChange>, window: &mut Window, cx: &mut App) {
        cx.stop_propagation();
        if let Some(hear) = self.model.hears_clips.as_ref().filter(|_| !changes.is_empty()) {
            // a trim of several says the last, a move of several nothing
            if let [change] = changes.as_slice() {
                self.say_change(change, cx);
            } else if let Some(change) = changes.last().filter(|change| change.duration.is_some()) {
                self.say_change(change, cx);
            }
            hear(&changes, window, cx);
        }
    }

    /// Hears the pointer and Escape wherever they are while a clip is in hand, and the wheel over
    /// the lanes before they scroll by it.
    fn listener(&self) -> impl IntoElement + use<> {
        let scene = self.clone();
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                let zooms = scene.clone();
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    let held = event.modifiers.platform || event.modifiers.control;
                    if phase.capture() && held && hitbox.is_hovered(window) {
                        let rate = if event.delta.precise() { 0.01 } else { 0.002 };
                        let by = event.delta.pixel_delta(window.line_height()).y / px(1.0);
                        cx.stop_propagation();
                        zooms.zoom_by((by * rate).exp(), event.position.x, window, cx);
                    }
                });
                let moves = scene.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.capture() && moves.held.read(cx).carry.is_some() {
                        moves.held.update(cx, |held, cx| {
                            if event.pressed_button != Some(MouseButton::Left) {
                                // it was let go where nobody told
                                held.carry = None;
                                cx.notify();
                            } else if let Some(carry) = &mut held.carry
                                && (carry.at.is_some() || (event.position - carry.pressed).magnitude() > SLOP)
                            {
                                carry.at = Some(event.position);
                                cx.notify();
                            }
                        });
                    }
                });
                let ends = scene.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                    if phase.capture() && ends.held.read(cx).carry.is_some() {
                        ends.let_go(window, cx);
                    }
                });
                window.on_key_event(move |event: &KeyDownEvent, phase, _, cx| {
                    let carries = scene.held.read(cx).carry.is_some();
                    if phase.capture() && carries && event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        scene.held.update(cx, |held, cx| {
                            held.dragged = held.carry.take().is_some_and(|carry| carry.at.is_some());
                            cx.notify();
                        });
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }
}

/// How long the edit is: its own length, or as far as its last clip.
fn length(model: &Model) -> f64 {
    let ends = model.clips.iter().map(TimelineClip::end);
    ends.fold(model.duration.max(0.0), f64::max)
}

impl RenderOnce for ClipTimeline {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (id, model) = (self.id, self.model);
        let held = window.use_keyed_state((id.clone(), "held"), cx, |_, _| Held::default());
        let scroll = scroll_state((id.clone(), "lanes"), window, cx);
        let lanes = window
            .use_keyed_state((id.clone(), "box"), cx, |_, _| Rc::new(Cell::new(Bounds::default())))
            .read(cx)
            .clone();
        if held.read(cx).visitor.is_some() && !cx.has_active_drag() {
            held.update(cx, |held, _| held.visitor = None);
        }
        let narrow = window.viewport_size().width < px(640.0);
        let header = px(if narrow { 112.0 } else { 176.0 });
        let box_id = id.clone();
        let whole = gpui::container_query(move |size, window, cx| {
            let room = (size.width - header).max(px(1.0));
            let total = length(&model);
            let fit = clip_fit_zoom(room / px(1.0), total);
            let own = held.read(cx).zoom;
            let pps = model.zoom.or(own).unwrap_or(fit).max(CLIP_ZOOM_MIN);
            let shown = gpui::size(room, size.height - RULER);
            let scene = Scene {
                id,
                room: shown,
                width: px(total as f32 * pps).max(room),
                model,
                held,
                scroll,
                lanes,
                pps,
                fit,
            };
            scene.settle(shown, window, cx);
            let keys = scene.clone();
            let pinched = scene.clone();
            let visits = scene.clone();
            div()
                .id("timeline")
                .relative()
                .size_full()
                .on_key_down(move |event, window, cx| keys.key(event, window, cx))
                .on_pinch(move |event: &PinchEvent, window, cx| {
                    pinched.zoom_by(1.0 + event.delta, event.position.x, window, cx);
                })
                .on_drag_move(move |event: &DragMoveEvent<DragData>, _, cx| {
                    let data = event.drag(cx).clone();
                    let at = event.event.position;
                    let inside = visits.lanes.get().contains(&at).then_some((data, at));
                    visits.held.update(cx, |held, cx| {
                        if inside.is_some() || held.visitor.is_some() {
                            held.visitor = inside;
                            cx.notify();
                        }
                    });
                })
                .child(spoken("said", scene.held.read(cx).said.clone()))
                .children(scene.draw(header, window, cx))
        });
        div()
            .id(box_id)
            .role(Role::Group)
            .aria_label(word(cx, "clipTimeline.label"))
            .relative()
            .size_full()
            .overflow_hidden()
            .corner(&t, "surface")
            .border_1()
            .paint(t.paint("clip-timeline.base.rest.box"))
            .text_role(&t, TextRole::Body)
            .child(whole)
    }
}

impl Scene {
    /// Brings the scroll to where a zoom or the playhead asks, inside its reach, and says a new fit.
    fn settle(&self, room: gpui::Size<Pixels>, window: &mut Window, cx: &mut App) {
        let mut at = -self.scroll.offset();
        self.held.update(cx, |held, _| {
            if let Some((time, x, from)) = held.anchor
                && from != self.pps
            {
                at.x = self.x(time) - x;
                held.anchor = None;
            }
            if !held.in_sight {
                let head = self.x(self.model.playhead);
                if head < at.x {
                    at.x = head - room.width / 4.0;
                } else if head > at.x + room.width {
                    at.x = head - room.width * 0.75;
                }
                held.in_sight = true;
            }
        });
        let tall = ROW * self.model.tracks.len() as f32;
        let last = point(self.width - room.width, tall - room.height);
        let held_in = point(
            at.x.clamp(px(0.0), last.x.max(px(0.0))),
            at.y.clamp(px(0.0), last.y.max(px(0.0))),
        );
        self.scroll.set_offset(-held_in);
        if self.held.read(cx).fit != self.fit {
            self.held.update(cx, |held, _| held.fit = self.fit);
            if let Some(hear) = self.model.hears_fit.clone() {
                let fit = self.fit;
                window.defer(cx, move |window, cx| hear(&fit, window, cx));
            }
        }
    }
}
