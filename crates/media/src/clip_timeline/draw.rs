//! The parts of the timeline: the lanes with their clips, the ruler, the headers and the corner.

use gpui::{
    AnyElement, App, ClickEvent, CursorStyle, KeyDownEvent, MouseButton, PathBuilder, Pixels, Role, SharedString,
    Window, canvas, div, fill, point, prelude::*, px, size,
};
use sokkel_gpui::{
    ControlSize, DragAt, DragPhase, IconButton, Layer, PaintExt, TextExt, TextRole, Tokens, code_line, col, drag_area,
    focus, icons, over_window, paint_line, phrase, probe, ring, row, scrollbar, scrollbar_across, tokens, word,
};

use super::edit::{Grip, Landing};
use super::model::{NEAR, tick_step};
use super::{
    ClipDrop, ClipTrackChange, ClipTrackKind, GRIP, ROW, RULER, Scene, TimelineClip, TimelineTrack, TrackChange,
};
use crate::detection_gallery::around;

/// A clip's room from its lane's top and bottom.
const INSET: Pixels = px(4.0);
const CLIP_MIN: Pixels = px(2.0);
/// The room the card at the pointer needs before the window's end.
const CARD_ROOM: Pixels = px(184.0);
/// Minor ticks are drawn only while they are at least this far apart.
const MINOR_ROOM: f64 = 8.0;

fn paint(t: &Tokens, state: &str, piece: &str) -> sokkel_gpui::Paint {
    t.paint(&format!("clip-timeline.base.{state}.{piece}"))
}

/// A piece with its rules, whose color is not its frame's.
fn ruled<E: Styled>(piece: E, look: sokkel_gpui::Paint) -> E {
    piece.paint(look).border_color(look.rule.unwrap_or_default())
}

impl Scene {
    pub(super) fn draw(&self, header: Pixels, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
        let t = tokens(window, cx);
        // the headers' toggles come before the playhead and the clips in the tab order
        let headers = self.headers(&t, header, cx).into_any_element();
        let ruler = self.ruler(&t, window, cx).into_any_element();
        let lanes = self.lanes(&t, window, cx).into_any_element();
        let corner = ruled(row(), paint(&t, "rest", "corner"))
            .absolute()
            .top_0()
            .left_0()
            .w(header)
            .h(RULER)
            .px(px(12.0))
            .border_r_1()
            .border_b_1()
            .code_role(&t, TextRole::Help)
            .child(self.timecode(self.model.playhead));
        let place = |over: Pixels, piece: AnyElement| {
            let piece = div().absolute().left(header).top(over).right_0().child(piece);
            if over == RULER {
                piece.bottom_0()
            } else {
                piece.h(RULER)
            }
            .into_any_element()
        };
        vec![
            headers,
            place(px(0.0), ruler),
            place(RULER, lanes),
            corner.into_any_element(),
        ]
    }

    fn headers(&self, t: &Tokens, width: Pixels, cx: &mut App) -> impl IntoElement + use<> {
        let last = self.model.tracks.len().saturating_sub(1);
        let rows = self.model.tracks.iter().enumerate().map(|(nth, track)| {
            let toggles = self.model.hears_track.clone().map(|hear| {
                let toggle = |name: &'static str, icon, on: bool, change: TrackChange| {
                    let (hear, id) = (hear.clone(), track.id.clone());
                    let key = (self.id.clone(), SharedString::from(format!("{name}-{}", track.id)));
                    IconButton::new(key, icon, word(cx, &format!("clipTimeline.{name}")))
                        .size(ControlSize::Xs)
                        .pressed(on)
                        .on_click(move |_, window, cx| {
                            let track = id.clone();
                            hear(&ClipTrackChange { track, change }, window, cx);
                        })
                };
                let (muted, hidden, locked) = (track.muted, track.hidden, track.locked);
                let quiet = if track.kind == ClipTrackKind::Audio {
                    let icon = if muted { icons::VOLUME_X } else { icons::VOLUME_2 };
                    toggle("mute", icon, muted, TrackChange::Muted(!muted))
                } else {
                    let icon = if hidden { icons::EYE_OFF } else { icons::EYE };
                    toggle("hide", icon, hidden, TrackChange::Hidden(!hidden))
                };
                let icon = if locked { icons::LOCK } else { icons::LOCK_OPEN };
                let lock = toggle("lock", icon, locked, TrackChange::Locked(!locked));
                // the icons line up with the name's own
                row().ml(px(-6.0)).child(quiet).child(lock)
            });
            ruled(col(), paint(t, "rest", "trackHeader"))
                .id(track.id.clone())
                .h(ROW)
                .justify_center()
                .gap(px(2.0))
                .px(px(12.0))
                .when(nth < last, |head| head.border_b_1())
                .child(
                    row()
                        .id("name")
                        .aria_label(word(cx, track.kind.word()))
                        .gap(px(6.0))
                        .child(track.kind.icon().size(px(14.0)).ink(t.color("muted-foreground")))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_role(t, TextRole::Badge)
                                .child(track.name.clone()),
                        ),
                )
                .children(toggles)
        });
        ruled(div(), paint(t, "rest", "headers"))
            .absolute()
            .left_0()
            .top(RULER)
            .bottom_0()
            .w(width)
            .overflow_hidden()
            .border_r_1()
            .child(
                col()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(self.scroll.offset().y)
                    .children(rows),
            )
    }

    fn ruler(&self, t: &Tokens, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let own = focus((self.id.clone(), "playhead"), window, cx);
        let (scene, head) = (self.clone(), own.handle.clone());
        let presses = drag_area(
            (self.id.clone(), "ruler"),
            window,
            cx,
            move |at: &DragAt, window, cx| {
                if at.phase == DragPhase::Start {
                    window.focus(&head, cx);
                    window.prevent_default();
                }
                if at.phase != DragPhase::End {
                    scene.seek(scene.time_at(at.position.x), window, cx);
                }
            },
        );
        let name = word(cx, "clipTimeline.playhead");
        let look = paint(t, "rest", "playhead");
        let mini = t.radius("mini");
        let along = self.scroll.offset().x + self.x(self.model.playhead.clamp(0.0, self.reach()));
        let knob = div()
            .id((self.id.clone(), "playhead"))
            .role(Role::Slider)
            .aria_label(name.clone())
            .aria_min_numeric_value(0.0)
            .aria_max_numeric_value(self.total())
            .aria_numeric_value(self.model.playhead)
            .aria_value(self.timecode(self.model.playhead))
            .key_context("Slider")
            .track_focus(&own.handle.clone().tab_stop(true))
            .absolute()
            .bottom_0()
            .left(along - px(6.0))
            .w(px(12.0))
            .h(px(16.0))
            .rounded_b(mini)
            .paint(look)
            .when(own.visible, |knob| {
                knob.children(
                    paint(t, "focus", "playhead")
                        .outline
                        .map(|line| ring(line, mini, px(0.0))),
                )
            })
            .child(probe(name));
        let line = div().absolute().top_0().bottom_0().left(along).w(px(1.0)).paint(look);
        ruled(div(), paint(t, "rest", "ruler"))
            .relative()
            .size_full()
            .overflow_hidden()
            .border_b_1()
            .cursor(CursorStyle::ResizeColumn)
            .child(self.ticks())
            .child(presses)
            .child(line)
            .child(knob)
    }

    /// How far the ruler reaches, in seconds.
    fn reach(&self) -> f64 {
        f64::from(self.width / px(self.pps))
    }

    fn ticks(&self) -> impl IntoElement + use<> {
        let scene = self.clone();
        canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let t = tokens(window, cx);
                let step = tick_step(scene.pps, scene.model.fps);
                let minor = step / 5.0;
                let start = bounds.left() + scene.scroll.offset().x;
                let shown = |time: f64| start + scene.x(time);
                let tick = paint(&t, "rest", "tick");
                let (rule, ink) = (tick.rule.unwrap_or_default(), tick.ink.unwrap_or_default());
                let small = paint(&t, "rest", "minorTick").ground.unwrap_or_default();
                // from the first tick whose label may still reach in
                let from = scene.time_at(scene.lanes.get().left() - px(120.0)).max(0.0);
                let to = scene.time_at(bounds.right()).min(scene.reach() + NEAR);
                let mut nth = (from / minor).floor() as u64;
                while nth as f64 * minor <= to {
                    let x = shown(nth as f64 * minor);
                    if nth.is_multiple_of(5) {
                        let line = gpui::Bounds::new(point(x, bounds.top()), size(px(1.0), bounds.size.height));
                        window.paint_quad(fill(line, rule));
                        let words = scene.timecode(nth as f64 * minor);
                        let label = code_line(&t, &words, TextRole::TwoXs, None, ink, window);
                        let middle = bounds.top() + px(4.0) + px(t.role(TextRole::TwoXs).line_height) / 2.0;
                        paint_line(&label, x + px(5.0), middle, window, cx);
                    } else if minor * f64::from(scene.pps) >= MINOR_ROOM {
                        let foot = point(x, bounds.bottom() - px(6.0));
                        window.paint_quad(fill(gpui::Bounds::new(foot, size(px(1.0), px(6.0))), small));
                    }
                    nth += 1;
                }
            },
        )
        .absolute()
        .inset_0()
    }

    fn lanes(&self, t: &Tokens, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let tracks = self.model.tracks.clone();
        let rows = tracks.iter().enumerate().map(|(nth, track)| {
            let clears = self
                .model
                .hears_selected
                .clone()
                .filter(|_| !self.model.selected.is_empty());
            let state = if track.locked { "locked" } else { "rest" };
            ruled(div(), paint(t, state, "lane"))
                .id(SharedString::from(format!("lane-{}", track.id)))
                .absolute()
                .top(ROW * nth as f32)
                .left_0()
                .w(self.width)
                .h(ROW)
                .when(nth + 1 < tracks.len(), |lane| lane.border_b_1())
                .when_some(clears, |lane, clear| {
                    lane.on_click(move |_, window, cx| clear(&[], window, cx))
                })
        });
        let rows: Vec<_> = rows.collect();

        let (carried, arriving, card) = {
            let held = self.held.read(cx);
            let carried = self.carried(held);
            let arriving = held.visitor.as_ref().and_then(|(data, at)| self.arriving(data, *at));
            let at = held.carry.as_ref().and_then(|carry| carry.at);
            (
                carried.map(|(clip, grip, landing)| (clip.id.clone(), grip, landing)),
                arriving,
                at,
            )
        };
        let mut clips = Vec::new();
        let mut rings = Vec::new();
        for (nth, track) in tracks.iter().enumerate() {
            let in_hand = |clip: &TimelineClip| carried.as_ref().is_some_and(|(id, ..)| *id == clip.id);
            for clip in self.shown(nth, track, in_hand, cx) {
                let in_hand = in_hand(clip);
                clips.push(self.clip(clip, track, nth, in_hand, t, window, cx));
                if self.model.selected.contains(&clip.id) {
                    let edge = paint(t, "chosen", "clip").ring;
                    let edge = edge.map(|edge| around(edge, t.radius("control")));
                    rings.push(self.place(nth, clip.start, Some(clip.duration)).children(edge));
                }
            }
        }
        let landing = carried.as_ref().map(|(_, _, landing)| (landing, "rest"));
        let landing = landing.or(arriving.as_ref().map(|landing| (landing, "arriving")));
        let mark = landing.and_then(|(landing, state)| self.landing(landing, state, t));
        let snapped = landing.and_then(|(landing, _)| landing.snapped);
        let line = |time: f64, piece: &str| {
            div()
                .absolute()
                .top_0()
                .h_full()
                .left(self.x(time))
                .w(px(1.0))
                .paint(paint(t, "rest", piece))
        };
        let head = line(self.model.playhead.clamp(0.0, self.reach()), "playhead");
        let words = carried.map(|(_, grip, landing)| {
            if grip == Grip::Move {
                phrase(cx, "clipTimeline.start", &[("at", self.timecode(landing.start).into())])
            } else {
                let length = self.timecode(landing.duration.unwrap_or(0.0));
                phrase(cx, "clipTimeline.length", &[("length", length.into())])
            }
        });
        let card = card.zip(words).map(|(at, words)| {
            over_window(Layer::Popover, move |room, window, cx| {
                let t = tokens(window, cx);
                div()
                    .absolute()
                    .map(|card| {
                        if at.x > room.width - CARD_ROOM {
                            card.right(px(8.0))
                        } else {
                            card.left(at.x + px(12.0))
                        }
                    })
                    .top(at.y + px(12.0))
                    .px(px(8.0))
                    .py(px(4.0))
                    .corner(&t, "surface")
                    .elevation(&t, "pop")
                    .paint(paint(&t, "rest", "card"))
                    .code_role(&t, TextRole::Help)
                    .whitespace_nowrap()
                    .child(words)
            })
        });

        let tall = ROW * tracks.len() as f32;
        let lands = self.clone();
        let content = div()
            .relative()
            .flex_none()
            .w(self.width)
            .min_h_full()
            .h(tall)
            .children(rows)
            .children(clips)
            .children(rings)
            .children(mark)
            .children(snapped.map(|at| line(at, "snapLine")))
            .child(head);
        let seen = self.lanes.clone();
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .id("lanes")
                    .size_full()
                    .overflow_scroll()
                    .track_scroll(&self.scroll)
                    .on_drop(move |data: &sokkel_gpui::DragData, window, cx| {
                        let visitor = lands.held.update(cx, |held, _| held.visitor.take());
                        let landing = visitor.and_then(|(_, at)| lands.arriving(data, at));
                        if landing.as_ref().is_some_and(|landing| !landing.fits) {
                            lands.say_blocked(&data.label, cx);
                        }
                        if let (Some(landing), Some(hear)) = (landing.filter(|l| l.fits), &lands.model.hears_drop) {
                            let args = [
                                ("item", (&data.label).into()),
                                ("track", lands.track_name(&landing.track).into()),
                                ("at", lands.timecode(landing.start).into()),
                            ];
                            lands.say(phrase(cx, "clipTimeline.dropped", &args), cx);
                            let drop = ClipDrop {
                                data: data.clone(),
                                track: landing.track,
                                at: landing.start,
                            };
                            hear(&drop, window, cx);
                        }
                    })
                    .child(content),
            )
            .child(
                canvas(move |bounds, _, _| seen.set(bounds), |_, _, _, _| ())
                    .absolute()
                    .inset_0(),
            )
            .child(self.listener())
            .child(scrollbar((self.id.clone(), "down"), &self.scroll, t))
            .child(scrollbar_across((self.id.clone(), "across"), &self.scroll, t))
            .children(card)
    }

    /// The clips of a lane that are drawn: those in view and one more on either side of each, so Tab
    /// goes on to the next, and the one with the focus, which hears the keys.
    fn shown(
        &self,
        lane: usize,
        track: &TimelineTrack,
        in_hand: impl Fn(&TimelineClip) -> bool,
        cx: &App,
    ) -> Vec<&TimelineClip> {
        let at = -self.scroll.offset();
        let top = ROW * lane as f32;
        let lane_shows = top + ROW > at.y && top < at.y + self.room.height;
        let focused = &self.held.read(cx).focused;
        let own: Vec<_> = self.model.clips.iter().filter(|clip| clip.track == track.id).collect();
        let shows: Vec<_> = own
            .iter()
            .map(|clip| {
                let (from, to) = (
                    self.x(clip.start),
                    self.x(clip.end()).max(self.x(clip.start) + CLIP_MIN),
                );
                let in_view = lane_shows && to >= at.x && from <= at.x + self.room.width;
                in_view || in_hand(clip) || focused.as_ref() == Some(&clip.id)
            })
            .collect();
        let near = |nth: usize| shows[nth.saturating_sub(1)..(nth + 2).min(shows.len())].contains(&true);
        own.into_iter()
            .enumerate()
            .filter(|(nth, _)| near(*nth))
            .map(|(_, clip)| clip)
            .collect()
    }

    /// The box of a stretch on a lane; a stretch of no known length is a line 4 wide.
    fn place(&self, lane: usize, start: f64, duration: Option<f64>) -> gpui::Div {
        let ruled = px(if lane + 1 < self.model.tracks.len() { 1.0 } else { 0.0 });
        let (left, width) = match duration {
            Some(length) => (self.x(start), self.x(length).max(CLIP_MIN)),
            None => (self.x(start) - px(2.0), px(4.0)),
        };
        div()
            .absolute()
            .left(left)
            .top(ROW * lane as f32 + INSET)
            .w(width)
            .h(ROW - INSET * 2.0 - ruled)
    }

    fn landing(&self, landing: &Landing, state: &str, t: &Tokens) -> Option<impl IntoElement + use<>> {
        let lane = self.model.tracks.iter().position(|track| track.id == landing.track)?;
        let state = if landing.fits { state } else { "blocked" };
        let mark = self.place(lane, landing.start, landing.duration);
        Some(
            mark.rounded(t.radius("control"))
                .border_2()
                .border_dashed()
                .paint(paint(t, state, "landing")),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn clip(
        &self,
        clip: &TimelineClip,
        track: &TimelineTrack,
        lane: usize,
        in_hand: bool,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        let color = clip.color.unwrap_or(track.kind.default_color());
        let look = t.paint(&format!("clip-timeline.{}.rest.container", color.key()));
        let ink = look.ink.unwrap_or_else(|| t.color("foreground"));
        let id = (self.id.clone(), SharedString::from(format!("clip-{}", clip.id)));
        let own = focus(id.clone(), window, cx);
        if own.handle.is_focused(window) {
            self.held.update(cx, |held, _| held.focused = Some(clip.id.clone()));
        }
        let radius = t.radius("control");
        let chosen = self.model.selected.contains(&clip.id);
        let changes = self.model.hears_clips.is_some() && !track.locked;
        let faded = in_hand || track.hidden || track.muted;
        let title = track.kind == ClipTrackKind::Title;
        let name = phrase(
            cx,
            "clipTimeline.clip",
            &[
                ("label", clip.label.to_string().into()),
                ("start", self.timecode(clip.start).into()),
                ("end", self.timecode(clip.end()).into()),
            ],
        );
        let wave = (track.kind == ClipTrackKind::Audio && clip.peaks().len() > 1).then(|| {
            let strength = t.paint(&format!("clip-timeline.{}.rest.waveform", color.key())).opacity;
            waveform(clip.peaks().to_vec(), ink.opacity(strength.unwrap_or(1.0)))
        });
        let label = row()
            .absolute()
            .top(px(4.0))
            .left(px(8.0))
            .right(px(8.0))
            .h(px(16.0))
            .gap(px(4.0))
            .overflow_hidden()
            .text_role(t, TextRole::Badge)
            .children(title.then(|| icons::TYPE.size(px(12.0))))
            .child(div().min_w_0().truncate().child(clip.label.clone()));
        let grips = changes.then(|| {
            [Grip::Start, Grip::End].map(|grip| {
                div()
                    .id(if grip == Grip::Start { "start" } else { "end" })
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .w(GRIP)
                    .max_w_full()
                    .map(|end| {
                        if grip == Grip::Start {
                            end.left_0()
                        } else {
                            end.right_0()
                        }
                    })
                    .cursor(CursorStyle::ResizeLeftRight)
                    .hover(|end| end.bg(ink.opacity(0.25)))
            })
        });
        let (press, keys, grabbed) = (self.clone(), self.clone(), self.clone());
        let (clicked, keyed, held) = (clip.id.clone(), clip.id.clone(), clip.clone());
        let outline = paint(t, "focus", "clip").outline;
        self.place(lane, clip.start, Some(clip.duration))
            .id(id)
            .role(Role::Button)
            .aria_label(name.clone())
            .aria_toggled(chosen.into())
            .track_focus(&own.handle.clone().tab_stop(true))
            .cursor(if changes {
                CursorStyle::OpenHand
            } else {
                CursorStyle::PointingHand
            })
            .on_click(move |event: &ClickEvent, window, cx| {
                cx.stop_propagation();
                let dragged = press.held.update(cx, |held, _| std::mem::take(&mut held.dragged));
                let with = event.modifiers();
                if !dragged {
                    press.choose(&clicked, with.shift || with.platform || with.control, window, cx);
                }
            })
            // with a modifier held these are no click
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let with = event.keystroke.modifiers;
                let adding = with.shift || with.platform || with.control;
                if adding && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                    keys.choose(&keyed, true, window, cx);
                }
            })
            .when(changes, |clip| {
                clip.on_mouse_down(MouseButton::Left, move |event, _, cx| {
                    grabbed.grab(&held, event.position, cx);
                })
            })
            .child(
                div()
                    .relative()
                    .size_full()
                    .overflow_hidden()
                    .rounded(radius)
                    .border_1()
                    .when(title, |body| body.border_dashed())
                    .paint(look)
                    .when(faded, |body| {
                        body.opacity(paint(t, "faded", "clip").opacity.unwrap_or(1.0))
                    })
                    .children(wave)
                    .child(label)
                    .children(grips.into_iter().flatten()),
            )
            .when(own.visible, |clip| {
                clip.children(outline.map(|line| ring(line, radius, px(0.0))))
            })
            .child(probe(name))
    }
}

/// Loudness mirrored about the middle and stretched over the clip's foot.
fn waveform(peaks: Vec<f32>, ink: gpui::Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let step = bounds.size.width / (peaks.len() - 1) as f32;
            let half = bounds.size.height / 2.0;
            let at = |nth: usize, way: f32| {
                let x = bounds.left() + step * nth as f32;
                // a hair of a line where it is silent
                let tall = (half * peaks[nth].clamp(0.0, 1.0)).max(px(0.25));
                point(x, bounds.center().y + tall * way)
            };
            let mut shape = PathBuilder::fill();
            shape.move_to(at(0, -1.0));
            for nth in 1..peaks.len() {
                shape.line_to(at(nth, -1.0));
            }
            for nth in (0..peaks.len()).rev() {
                shape.line_to(at(nth, 1.0));
            }
            shape.close();
            if let Ok(shape) = shape.build() {
                window.paint_path(shape, ink);
            }
        },
    )
    .absolute()
    .top(px(20.0))
    .bottom(px(4.0))
    .left_0()
    .right_0()
}
