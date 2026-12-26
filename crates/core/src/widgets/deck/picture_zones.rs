//! Picture zones (sokkel-design `parts/picture-zones`): the parts of a picture that a detector monitors. The user
//! selects a zone, changes its shape by its corners, and draws a new one point by point.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, ClickEvent, CursorStyle, ElementId, Entity, Hitbox, HitboxBehavior, KeyDownEvent, Keystroke,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, Point, Role, SharedString, Window,
    canvas, div, point, prelude::*, px, relative,
};

use crate::{
    DragAt, Outline, PaintExt, TextExt, TextRole, Tokens, Weight, drag_area, focus, focus_outline, phrase, probe, ring,
    row, spoken, tokens, word,
};

/// A point of a picture, as shares of its width and height from its top left corner.
pub type PicturePoint = [f32; 2];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ZoneKind {
    /// A closed shape with three points or more.
    #[default]
    Region,
    /// A line that detects a crossing, with two points or more.
    Line,
}

impl ZoneKind {
    fn enough(self) -> usize {
        match self {
            Self::Region => 3,
            Self::Line => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ZoneTone {
    #[default]
    Primary,
    Warning,
    Critical,
}

impl ZoneTone {
    fn key(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Warning => "warning",
            Self::Critical => "critical",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PictureZone {
    pub id: SharedString,
    pub name: SharedString,
    pub kind: ZoneKind,
    pub points: Vec<PicturePoint>,
    pub tone: ZoneTone,
}

impl PictureZone {
    pub fn new(
        id: impl Into<SharedString>,
        name: impl Into<SharedString>,
        kind: ZoneKind,
        points: impl IntoIterator<Item = PicturePoint>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind,
            points: points.into_iter().collect(),
            tone: ZoneTone::default(),
        }
    }

    pub fn tone(mut self, tone: ZoneTone) -> Self {
        self.tone = tone;
        self
    }

    /// Its corners that are a place, each with where it is among its points.
    fn corners(&self) -> impl Iterator<Item = (usize, PicturePoint)> + '_ {
        let points = self.points.iter().copied().enumerate();
        points.filter(|(_, [x, y])| x.is_finite() && y.is_finite())
    }

    /// Those corners in a picture drawn in `room`.
    fn placed(&self, room: Bounds<Pixels>) -> Vec<Point<Pixels>> {
        self.corners().map(|(_, share)| placed(room, share)).collect()
    }
}

/// How far an arrow key moves a point, as a share of the picture; Shift moves it five times as far.
const NUDGE: f32 = 0.01;
/// Points nearer than this are one, as a double press puts two.
const SAME: f32 = 0.005;
/// How near a line a press still picks it.
const REACH: f32 = 6.0;
const HANDLE: Pixels = px(12.0);

fn same(a: PicturePoint, b: PicturePoint) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) <= SAME
}

/// Where an arrow key moves a point, held to the picture.
fn nudged([x, y]: PicturePoint, key: &Keystroke) -> Option<PicturePoint> {
    let held = key.modifiers;
    if held.control || held.alt || held.platform {
        return None;
    }
    let step = if held.shift { NUDGE * 5.0 } else { NUDGE };
    let (dx, dy) = match key.key.as_str() {
        "left" => (-step, 0.0),
        "right" => (step, 0.0),
        "up" => (0.0, -step),
        "down" => (0.0, step),
        _ => return None,
    };
    Some([(x + dx).clamp(0.0, 1.0), (y + dy).clamp(0.0, 1.0)])
}

fn placed(room: Bounds<Pixels>, [x, y]: PicturePoint) -> Point<Pixels> {
    room.origin + point(room.size.width * x, room.size.height * y)
}

fn share_of(room: Bounds<Pixels>, at: Point<Pixels>) -> PicturePoint {
    let part = |at: Pixels, length: Pixels| (at / length.max(px(1.0))).clamp(0.0, 1.0);
    let at = at - room.origin;
    [part(at.x, room.size.width), part(at.y, room.size.height)]
}

/// Whether `at` is inside the closed shape through `points`.
fn inside(points: &[(f32, f32)], (x, y): (f32, f32)) -> bool {
    let ends = points.iter().cycle().skip(1);
    let crossed = points
        .iter()
        .zip(ends)
        .filter(|((ax, ay), (bx, by))| (*ay > y) != (*by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax);
    crossed.count() % 2 == 1
}

fn distance((x, y): (f32, f32), (ax, ay): (f32, f32), (bx, by): (f32, f32)) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let length = dx * dx + dy * dy;
    let share = if length == 0.0 {
        0.0
    } else {
        (((x - ax) * dx + (y - ay) * dy) / length).clamp(0.0, 1.0)
    };
    (x - ax - dx * share).hypot(y - ay - dy * share)
}

/// The zone under `at` in a picture drawn in `room`, the last drawn first.
fn zone_at(zones: &[PictureZone], room: Bounds<Pixels>, at: Point<Pixels>) -> Option<usize> {
    let pair = |at: Point<Pixels>| (f32::from(at.x), f32::from(at.y));
    let at = pair(at);
    zones.iter().rposition(|zone| {
        let points: Vec<_> = zone.placed(room).into_iter().map(pair).collect();
        match zone.kind {
            ZoneKind::Region => inside(&points, at),
            ZoneKind::Line => points.windows(2).any(|pair| distance(at, pair[0], pair[1]) <= REACH),
        }
    })
}

/// A zone being drawn.
struct Drawing {
    kind: ZoneKind,
    points: Vec<PicturePoint>,
    cursor: PicturePoint,
    /// What the keys did last, for a screen reader.
    said: SharedString,
}

impl Drawing {
    fn new(kind: ZoneKind) -> Self {
        Self {
            kind,
            points: Vec::new(),
            cursor: [0.5, 0.5],
            said: SharedString::default(),
        }
    }

    fn add(&mut self, at: PicturePoint) {
        self.points.push(at);
        self.cursor = at;
    }

    /// Whether the last point stands at the cursor, where Enter finishes in place of adding.
    fn at_last(&self) -> bool {
        self.points.last().is_some_and(|last| same(*last, self.cursor))
    }

    /// The points drawn, each once, when there are enough of them; the drawing starts over.
    fn finish(&mut self) -> Option<Vec<PicturePoint>> {
        let mut kept = std::mem::take(&mut self.points);
        kept.dedup_by(|a, b| same(*a, *b));
        (kept.len() >= self.kind.enough()).then_some(kept)
    }
}

type Select = Rc<dyn Fn(&Option<SharedString>, &mut Window, &mut App)>;
type Change = Rc<dyn Fn(&[PictureZone], &mut Window, &mut App)>;
type Drawn = Rc<dyn Fn(&[PicturePoint], &mut Window, &mut App)>;
type Cancel = Rc<dyn Fn(&KeyDownEvent, &mut Window, &mut App)>;

/// The zones on top of the picture. The picture's box must be `relative()`, and still gets its own presses.
#[derive(IntoElement)]
pub struct PictureZones {
    id: ElementId,
    zones: Rc<[PictureZone]>,
    selected: Option<SharedString>,
    draw: Option<ZoneKind>,
    select: Option<Select>,
    change: Option<Change>,
    drawn: Option<Drawn>,
    cancel: Option<Cancel>,
}

impl PictureZones {
    pub fn new(id: impl Into<ElementId>, zones: impl IntoIterator<Item = PictureZone>) -> Self {
        Self {
            id: id.into(),
            zones: zones.into_iter().collect(),
            selected: None,
            draw: None,
            select: None,
            change: None,
            drawn: None,
            cancel: None,
        }
    }

    /// The selected zone, by its id.
    pub fn selected(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.selected = id.into();
        self
    }

    /// Makes the zones and their names buttons. Called with the selected zone, or with `None` when the user clears the
    /// selection.
    pub fn on_select(mut self, select: impl Fn(&Option<SharedString>, &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }

    /// Makes the corners of the selected zone handles. Called with every zone, with the change in one of them.
    pub fn on_zones_change(mut self, change: impl Fn(&[PictureZone], &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// Lets the user draw a new zone of this kind, point by point.
    pub fn draw(mut self, kind: impl Into<Option<ZoneKind>>) -> Self {
        self.draw = kind.into();
        self
    }

    /// Called with the points of a complete new zone: at least three for a region, and two for a line.
    pub fn on_drawn(mut self, drawn: impl Fn(&[PicturePoint], &mut Window, &mut App) + 'static) -> Self {
        self.drawn = Some(Rc::new(drawn));
        self
    }

    /// Called with the Escape key event that cancels the new zone.
    pub fn on_draw_cancel(mut self, cancel: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static) -> Self {
        self.cancel = Some(Rc::new(cancel));
        self
    }

    fn picked(&self, zone: &PictureZone) -> bool {
        self.selected.as_ref() == Some(&zone.id)
    }
}

/// Presses on the zones themselves, read from the pointer over the picture.
#[derive(Clone)]
struct Presses {
    zones: Rc<[PictureZone]>,
    selected: Option<SharedString>,
    select: Select,
    /// Where the button went down, and the zone the pointer is over.
    state: Entity<(Option<Point<Pixels>>, Option<usize>)>,
}

impl Presses {
    fn pick(&self, zone: usize, window: &mut Window, cx: &mut App) {
        let id = &self.zones[zone].id;
        let to = (self.selected.as_ref() != Some(id)).then(|| id.clone());
        (self.select)(&to, window, cx);
    }

    fn listen(self, room: Bounds<Pixels>, hitbox: Hitbox, window: &mut Window, cx: &mut App) {
        if self.state.read(cx).1.is_some() {
            window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
        }
        let (down, moved, up) = (self.clone(), self.clone(), self);
        let (over, under) = (hitbox.clone(), hitbox);
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase.bubble() && event.button == MouseButton::Left && over.is_hovered(window) {
                down.state.update(cx, |state, _| state.0 = Some(event.position));
            }
        });
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if !phase.bubble() {
                return;
            }
            let zone = under
                .is_hovered(window)
                .then(|| zone_at(&moved.zones, room, event.position));
            moved.state.update(cx, |state, cx| {
                if state.1 != zone.flatten() {
                    state.1 = zone.flatten();
                    cx.notify();
                }
            });
        });
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if !phase.bubble() || event.button != MouseButton::Left {
                return;
            }
            let Some(from) = up.state.update(cx, |state, _| state.0.take()) else {
                return;
            };
            let gone = event.position - from;
            if gone.x.abs().max(gone.y.abs()) < px(4.0)
                && let Some(zone) = zone_at(&up.zones, room, event.position)
            {
                up.pick(zone, window, cx);
            }
        });
    }
}

/// The zones' shapes, painted in `room`.
fn paint_zones(
    zones: &[PictureZone],
    selected: Option<&SharedString>,
    room: Bounds<Pixels>,
    t: &Tokens,
    window: &mut Window,
) {
    for zone in zones {
        let picked = selected == Some(&zone.id);
        let state = if picked { "selected" } else { "rest" };
        let paint = t.paint(&format!("picture-zones.{}.{state}.container", zone.tone.key()));
        let points = zone.placed(room);
        let closed = zone.kind == ZoneKind::Region;
        if points.len() < 2 {
            continue;
        }
        if let Some(ground) = paint.ground.filter(|_| closed) {
            let mut path = PathBuilder::fill();
            path.add_polygon(&points, true);
            if let Ok(path) = path.build() {
                window.paint_path(path, ground);
            }
        }
        let mut path = PathBuilder::stroke(px(if picked { 3.0 } else { 2.0 }));
        if !closed && !picked {
            path = path.dash_array(&[px(6.0), px(4.0)]);
        }
        path.add_polygon(&points, closed);
        if let (Ok(path), Some(edge)) = (path.build(), paint.edge) {
            window.paint_path(path, edge);
        }
    }
}

impl RenderOnce for PictureZones {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let id = self.id.clone();
        let whole = window.use_keyed_state((id.clone(), "room"), cx, |_, _| Rc::new(Cell::new(Bounds::default())));
        let whole = whole.read(cx).clone();
        let state = window.use_keyed_state((id.clone(), "presses"), cx, |_, _| (None, None));
        let presses = self
            .select
            .clone()
            .filter(|_| self.draw.is_none())
            .map(|select| Presses {
                zones: self.zones.clone(),
                selected: self.selected.clone(),
                select,
                state,
            });

        let (zones, selected, look, seen) = (self.zones.clone(), self.selected.clone(), t.clone(), whole.clone());
        let hears = presses.clone();
        let shapes = canvas(
            move |room, window, _| {
                seen.set(room);
                window.insert_hitbox(room, HitboxBehavior::Normal)
            },
            move |room, hitbox, window, cx| {
                paint_zones(&zones, selected.as_ref(), room, &look, window);
                if let Some(presses) = hears {
                    presses.listen(room, hitbox, window, cx);
                }
            },
        );
        let name = word(cx, "pictureZones.zones");
        let layer = div()
            .id(id)
            .absolute()
            .inset_0()
            .role(if presses.is_some() { Role::ListBox } else { Role::Group })
            .aria_label(name)
            .child(shapes.absolute().inset_0());
        let layer = layer.children(self.names(presses, &t, window, cx));
        match self.draw {
            Some(kind) => layer.child(self.drawing(kind, &t, window, cx)),
            None => layer.children(self.handles(&whole, &t, window, cx)),
        }
    }
}

impl PictureZones {
    /// Each zone's name over its first point; a list of one tab stop where they are pressed.
    fn names(
        &self,
        presses: Option<Presses>,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<impl IntoElement + use<>> {
        let paint = t.paint("picture-zones.base.rest.name");
        let key = |zone: &PictureZone| ElementId::from((self.id.clone(), format!("name-{}", zone.id)));
        // a zone with no place yet has no name to come to
        let shown = self.zones.iter().enumerate();
        let shown: Vec<_> = shown
            .filter_map(|(at, zone)| Some((at, zone, zone.corners().next()?.1)))
            .collect();
        let stands: Vec<_> = shown.iter().map(|(_, zone, _)| focus(key(zone), window, cx)).collect();
        let last = window.use_keyed_state((self.id.clone(), "last"), cx, |_, _| None::<SharedString>);
        let place = |id: Option<&SharedString>| shown.iter().position(|(_, zone, _)| Some(&zone.id) == id);
        if let Some(at) = stands.iter().position(|focus| focus.handle.is_focused(window)) {
            last.update(cx, |last, _| *last = Some(shown[at].1.id.clone()));
        }
        let stop = place(last.read(cx).as_ref()).or_else(|| place(self.selected.as_ref()));
        let stop = stop.unwrap_or(0);
        let handles: Rc<[_]> = stands.iter().map(|focus| focus.handle.clone()).collect();
        let named = shown.iter().enumerate().map(|(at, &(nth, zone, [x, y]))| {
            let chip = div()
                .id(key(zone))
                .absolute()
                .left(relative(x))
                .bottom(relative(1.0 - y))
                .mb(px(4.0))
                .px(px(4.0))
                .corner(t, "mini")
                .text_role(t, TextRole::TwoXs)
                .weight(t, Weight::Medium)
                .whitespace_nowrap()
                .paint(paint)
                .child(zone.name.clone())
                .child(probe(zone.name.clone()));
            let Some(presses) = presses.clone() else { return chip };
            let (picks, handles) = (presses.clone(), handles.clone());
            chip.role(Role::ListBoxOption)
                .aria_label(zone.name.clone())
                .aria_selected(self.picked(zone))
                .cursor_pointer()
                .track_focus(&handles[at].clone().tab_stop(at == stop))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, window, cx| picks.pick(nth, window, cx))
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    let to = match event.keystroke.key.as_str() {
                        _ if event.keystroke.modifiers.modified() => return,
                        "down" | "right" => (at + 1).min(handles.len() - 1),
                        "up" | "left" => at.saturating_sub(1),
                        "home" => 0,
                        "end" => handles.len() - 1,
                        _ => return,
                    };
                    cx.stop_propagation();
                    window.focus(&handles[to], cx);
                })
                .when(stands[at].visible, |chip| {
                    chip.child(ring(focus_outline(t), t.radius("mini"), px(0.0)))
                })
        });
        named.collect()
    }

    /// The picked zone's corners.
    fn handles(
        &self,
        whole: &Rc<Cell<Bounds<Pixels>>>,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<impl IntoElement + use<>> {
        let Some(change) = self.change.clone() else {
            return Vec::new();
        };
        let Some(at) = self.zones.iter().position(|zone| self.picked(zone)) else {
            return Vec::new();
        };
        let paint = t.paint("picture-zones.base.rest.handle");
        let outline = t.paint("picture-zones.base.focus.handle").outline;
        let reach = (t.target(HANDLE) - HANDLE) / 2.0;
        let zone = &self.zones[at];
        let mut out = Vec::with_capacity(zone.points.len());
        for (nth, corner) in zone.corners() {
            let id = ElementId::from((self.id.clone(), format!("corner-{}-{nth}", zone.id)));
            let args = [("place", (nth + 1).into()), ("zone", zone.name.clone().into())];
            let name = phrase(cx, "pictureZones.point", &args);
            let own = focus(id.clone(), window, cx);
            let (zones, change) = (self.zones.clone(), change.clone());
            let put: Rc<dyn Fn(PicturePoint, &mut Window, &mut App)> = Rc::new(move |to, window, cx| {
                let mut zones = zones.to_vec();
                zones[at].points[nth] = to;
                change(&zones, window, cx);
            });
            let (room, dragged, head) = (whole.clone(), put.clone(), own.handle.clone());
            let drag = drag_area(
                (id.clone(), "drag"),
                window,
                cx,
                move |drag: &DragAt, window, cx| match drag.phase {
                    crate::DragPhase::Start => {
                        window.focus(&head, cx);
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                    _ => dragged(share_of(room.get(), drag.position), window, cx),
                },
            );
            let [x, y] = corner;
            let dot = div()
                .absolute()
                .top(reach)
                .left(reach)
                .size(HANDLE)
                .rounded_full()
                .border_2()
                .paint(paint)
                .when(own.visible, |dot| {
                    dot.child(ring(outline.unwrap_or_else(|| focus_outline(t)), HANDLE / 2.0, px(2.0)))
                });
            out.push(
                div()
                    .id(id)
                    .role(Role::Button)
                    .aria_label(name.clone())
                    .absolute()
                    .left(relative(x))
                    .top(relative(y))
                    .size(HANDLE + reach * 2.0)
                    .ml(-(HANDLE / 2.0 + reach))
                    .mt(-(HANDLE / 2.0 + reach))
                    .cursor_move()
                    .track_focus(&own.handle.clone().tab_stop(true))
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        if let Some(to) = nudged(corner, &event.keystroke) {
                            cx.stop_propagation();
                            put(to, window, cx);
                        }
                    })
                    .child(dot)
                    .child(drag)
                    .child(probe(name)),
            );
        }
        out
    }

    /// The layer a new zone is drawn on.
    fn drawing(&self, kind: ZoneKind, t: &Tokens, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let id = ElementId::from((self.id.clone(), "draw"));
        let state = window.use_keyed_state((id.clone(), format!("{kind:?}")), cx, |_, _| Drawing::new(kind));
        let own = focus(id.clone(), window, cx);
        let hint = word(cx, "pictureZones.drawing");
        let (drawn, cancel) = (self.drawn.clone(), self.cancel.clone());
        let done = move |state: &Entity<Drawing>, window: &mut Window, cx: &mut App| {
            let points = state.update(cx, |drawing, cx| {
                cx.notify();
                drawing.finish()
            });
            if let (Some(points), Some(drawn)) = (points, &drawn) {
                drawn(&points, window, cx);
            }
        };
        let primary = t.color("primary");
        let drawing = state.read(cx);
        let (path, cursor, said) = (drawing.points.clone(), drawing.cursor, drawing.said.clone());
        let at = |[x, y]: PicturePoint, side: f32| {
            let half = px(-side / 2.0);
            div()
                .absolute()
                .left(relative(x))
                .top(relative(y))
                .ml(half)
                .mt(half)
                .size(px(side))
                .rounded_full()
        };
        let dots: Vec<_> = path.iter().map(|share| at(*share, 8.0).bg(primary)).collect();
        let edge = t.paint("picture-zones.base.rest.cursor").edge.unwrap_or(primary);
        let mark = at(cursor, 20.0)
            .border_2()
            .border_color(t.color("terminal"))
            .child(div().size_full().rounded_full().border_2().border_color(edge));
        let room = Rc::new(Cell::new(Bounds::default()));
        let seen = room.clone();
        let line = canvas(
            move |bounds, _, _| seen.set(bounds),
            move |bounds, _, window, _| {
                if path.len() < 2 {
                    return;
                }
                let points: Vec<_> = path.iter().map(|share| placed(bounds, *share)).collect();
                let mut path = PathBuilder::stroke(px(2.0)).dash_array(&[px(4.0), px(3.0)]);
                path.add_polygon(&points, false);
                if let Ok(path) = path.build() {
                    window.paint_path(path, primary);
                }
            },
        );
        let (pressed, keyed, finish) = (state.clone(), state, done.clone());
        let inset = Outline {
            offset: -t.length("focus-ring-width"),
            ..focus_outline(t)
        };
        div()
            .id(id)
            .role(Role::Application)
            .aria_label(hint.clone())
            .absolute()
            .inset_0()
            .cursor_crosshair()
            .track_focus(&own.handle.clone().tab_stop(true))
            .on_click(move |event: &ClickEvent, window, cx| {
                if event.is_keyboard() {
                    return;
                }
                pressed.update(cx, |drawing, cx| {
                    drawing.add(share_of(room.get(), event.position()));
                    cx.notify();
                });
                if event.click_count() > 1 {
                    finish(&pressed, window, cx);
                }
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if let Some(to) = nudged(keyed.read(cx).cursor, key) {
                    let percent = |share: f32| ((share * 100.0).round() as usize).into();
                    let args = [("across", percent(to[0])), ("down", percent(to[1]))];
                    let said = phrase(cx, "pictureZones.cursor", &args);
                    keyed.update(cx, |drawing, cx| {
                        (drawing.cursor, drawing.said) = (to, said);
                        cx.notify();
                    });
                } else if key.key == "enter" && keyed.read(cx).at_last() {
                    done(&keyed, window, cx);
                } else if key.key == "enter" {
                    let place = keyed.read(cx).points.len() + 1;
                    let said = phrase(cx, "pictureZones.placed", &[("place", place.into())]);
                    keyed.update(cx, |drawing, cx| {
                        drawing.add(drawing.cursor);
                        drawing.said = said;
                        cx.notify();
                    });
                } else if key.key == "escape" {
                    keyed.update(cx, |drawing, cx| {
                        drawing.points.clear();
                        cx.notify();
                    });
                    if let Some(cancel) = &cancel {
                        cancel(event, window, cx);
                    }
                } else {
                    return;
                }
                cx.stop_propagation();
            })
            .child(probe(hint.clone()))
            .child(line.absolute().inset_0())
            .children(dots)
            .child(mark)
            .child(
                row()
                    .absolute()
                    .left(px(8.0))
                    .bottom(px(8.0))
                    .max_w_full()
                    .px(px(6.0))
                    .py(px(2.0))
                    .corner(t, "mini")
                    .text_role(t, TextRole::TwoXs)
                    .paint(t.paint("picture-zones.base.rest.name"))
                    .child(hint),
            )
            .child(spoken("said", said).changes())
            .when(own.visible, |layer| layer.child(ring(inset, px(0.0), px(0.0))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_finds_the_zone_under_it_the_last_drawn_first() {
        let zones = [
            PictureZone::new("gate", "Gate", ZoneKind::Region, [[0.1, 0.1], [0.9, 0.1], [0.5, 0.9]]),
            PictureZone::new("wire", "Wire", ZoneKind::Line, [[0.0, 0.2], [1.0, 0.2]]),
        ];
        let room = Bounds::new(point(px(10.0), px(0.0)), gpui::size(px(100.0), px(100.0)));
        let at = |x: f32, y: f32| zone_at(&zones, room, point(px(x), px(y)));
        assert_eq!(at(60.0, 50.0), Some(0));
        assert_eq!(at(60.0, 23.0), Some(1));
        assert_eq!(at(12.0, 80.0), None);
    }

    #[test]
    fn a_corner_that_is_no_place_is_left_out() {
        let points = [
            [f32::NAN, 0.1],
            [0.1, 0.1],
            [0.9, 0.1],
            [0.5, f32::INFINITY],
            [0.5, 0.9],
        ];
        let zone = PictureZone::new("gate", "Gate", ZoneKind::Region, points);
        // each corner keeps its place among the points, which a drag changes
        assert_eq!(zone.corners().map(|(nth, _)| nth).collect::<Vec<_>>(), [1, 2, 4]);
        let room = Bounds::new(Point::default(), gpui::size(px(100.0), px(100.0)));
        assert_eq!(zone_at(&[zone], room, point(px(50.0), px(50.0))), Some(0));
    }

    #[test]
    fn a_bent_shape_leaves_its_notch_out() {
        let notched = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (5.0, 2.0), (0.0, 10.0)];
        assert!(inside(&notched, (1.0, 5.0)));
        assert!(!inside(&notched, (5.0, 8.0)));
    }

    #[test]
    fn keys_move_a_point_within_the_picture() {
        let to = |key: &'static str| nudged([0.5, 0.02], &Keystroke::parse(key).unwrap());
        assert_eq!(to("right"), Some([0.51, 0.02]));
        assert_eq!(to("shift-up"), Some([0.5, 0.0]));
        assert_eq!(to("enter"), None);
    }

    #[test]
    fn a_zone_is_done_once_it_has_enough_points() {
        let mut drawing = Drawing::new(ZoneKind::Region);
        for at in [[0.1, 0.1], [0.5, 0.1], [0.5, 0.1]] {
            drawing.add(at);
        }
        assert!(drawing.at_last());
        assert_eq!(drawing.finish(), None);
        for at in [[0.1, 0.1], [0.5, 0.1], [0.5, 0.5], [0.5, 0.501]] {
            drawing.add(at);
        }
        assert_eq!(drawing.finish(), Some(vec![[0.1, 0.1], [0.5, 0.1], [0.5, 0.5]]));
        assert!(drawing.points.is_empty());
    }
}
