//! A tool to draw an area on a map and to adjust it by hand (sokkel-design `parts/map-area`).

use std::rc::Rc;

use gpui::{
    App, Context, CursorStyle, ElementId, Entity, KeyDownEvent, Pixels, Point, Role, SharedString, Window, div, point,
    prelude::*, px,
};
use sokkel_gpui::{DragPhase, PaintExt, drag_area, focus, focus_outline, icons, probe, ring, tokens, word};

use crate::control::Heard;
use crate::geodesy::{joined_bounds, run_on, shape_bounds, wrap_longitude};
use crate::paint::{Stroke, lines, shape};
use crate::{
    Drawn, MapBounds, MapButton, MapCorner, MapFrame, MapPart, Position, PressPhase, Projection, arc, destination,
    distance,
};

/// The shape of a new area.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MapAreaShape {
    /// A box. A drag draws it from corner to corner.
    #[default]
    Box,
    /// A circle. A drag draws it from its center.
    Circle,
}

/// An area drawn on the map, with the positions of its outline and its bounding box.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnArea {
    pub shape: MapAreaShape,
    pub bounds: MapBounds,
    /// The closed outline: the four corners of a box, from the southwest, or the ring of a circle.
    pub positions: Vec<Position>,
    /// The center of the box or the circle.
    pub center: Position,
    /// The radius of a circle along the ground, in meters.
    pub radius: Option<f64>,
}

/// A handle that adjusts a drawn area: the corners and the center of a box, or the center and the
/// edge of a circle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AreaHandle {
    Northwest,
    Northeast,
    Southeast,
    Southwest,
    /// The center, which moves the full area.
    Move,
    /// The edge of a circle, exactly east of its center, which sets the radius.
    Radius,
}

/// How many steps a circle's outline takes.
const CIRCLE_STEPS: usize = 64;

/// A longitude as it is told, from -180 to 180.
fn wrapped(lon: f64) -> f64 {
    if lon.abs() <= 180.0 { lon } else { wrap_longitude(lon) }
}

impl DrawnArea {
    /// The box with two opposite corners, in any order. It is on the side of the earth where the
    /// corners are nearer to each other. Across the date line, its east is more than 180.
    pub fn boxed(one: Position, other: Position) -> Self {
        let from = wrapped(one.1);
        let to = run_on(from, other.1);
        let (west, east) = (from.min(to), from.max(to));
        let turn = match west {
            west if west < -180.0 => 360.0,
            west if west >= 180.0 => -360.0,
            _ => 0.0,
        };
        let (west, east) = (west + turn, east + turn);
        let (south, north) = (one.0.min(other.0), one.0.max(other.0));
        Self {
            shape: MapAreaShape::Box,
            bounds: [west, south, east, north],
            positions: vec![
                (south, west),
                (south, east),
                (north, east),
                (north, west),
                (south, west),
            ],
            center: ((south + north) / 2.0, wrapped((west + east) / 2.0)),
            radius: None,
        }
    }

    /// The circle around a center, with a radius of `radius` meters along the ground. Its outline
    /// is closed.
    pub fn circle(center: Position, radius: f64) -> Self {
        let positions = arc(center, radius, 0.0, 360.0, CIRCLE_STEPS);
        let bounds = joined_bounds(shape_bounds(positions.iter().copied()));
        let bounds = bounds.unwrap_or([center.1, center.0, center.1, center.0]);
        Self {
            shape: MapAreaShape::Circle,
            bounds,
            positions,
            center,
            radius: Some(radius),
        }
    }

    /// An area of a shape, from the start of a drag to its current position. A box goes from corner
    /// to corner, and a circle starts from its center.
    pub fn drawn(shape: MapAreaShape, from: Position, to: Position) -> Self {
        match shape {
            MapAreaShape::Box => Self::boxed(from, to),
            MapAreaShape::Circle => Self::circle(from, distance(from, to)),
        }
    }

    /// The handles that adjust the area, with their positions.
    pub fn handles(&self) -> Vec<(AreaHandle, Position)> {
        if self.shape == MapAreaShape::Circle {
            return vec![
                (AreaHandle::Move, self.center),
                (
                    AreaHandle::Radius,
                    destination(self.center, 90.0, self.radius.unwrap_or(0.0)),
                ),
            ];
        }
        let [west, south, east, north] = self.bounds;
        vec![
            (AreaHandle::Northwest, (north, west)),
            (AreaHandle::Northeast, (north, east)),
            (AreaHandle::Southeast, (south, east)),
            (AreaHandle::Southwest, (south, west)),
            (AreaHandle::Move, self.center),
        ]
    }

    /// The area after a handle moves to a position. A corner moves its two edges, and the box turns
    /// over when the corner goes past the opposite corner. The center moves the full area. The edge
    /// of a circle sets its radius.
    pub fn moved(&self, handle: AreaHandle, to: Position) -> Self {
        let [west, south, east, north] = self.bounds;
        match (handle, self.shape) {
            (AreaHandle::Move, MapAreaShape::Circle) => Self::circle(to, self.radius.unwrap_or(0.0)),
            (AreaHandle::Move, MapAreaShape::Box) => {
                let (dy, dx) = (to.0 - self.center.0, to.1 - self.center.1);
                Self::boxed((south + dy, west + dx), (north + dy, east + dx))
            }
            (_, MapAreaShape::Circle) => Self::circle(self.center, distance(self.center, to)),
            (AreaHandle::Northwest, _) => Self::boxed((south, east), to),
            (AreaHandle::Northeast, _) => Self::boxed((south, west), to),
            (AreaHandle::Southeast, _) => Self::boxed((north, west), to),
            (AreaHandle::Southwest | AreaHandle::Radius, _) => Self::boxed((north, east), to),
        }
    }
}

/// A handle held by the pointer: which, the area as it was taken, and where the pointer took it.
#[derive(Clone, Debug)]
struct Held {
    handle: AreaHandle,
    area: DrawnArea,
    from: Position,
}

impl Held {
    /// The area with the handle followed to `to`; the middle moves it by how far the pointer moved,
    /// wherever on the handle it was taken.
    fn adjusted(&self, to: Position) -> DrawnArea {
        let to = if self.handle == AreaHandle::Move {
            (
                self.area.center.0 + to.0 - self.from.0,
                self.area.center.1 + to.1 - self.from.1,
            )
        } else {
            to
        };
        self.area.moved(self.handle, to)
    }
}

/// How far an arrow key moves a handle, and with Shift.
const NUDGE: f32 = 4.0;
const NUDGE_FAR: f32 = 24.0;
/// A handle's side.
const HANDLE: f32 = 14.0;

impl AreaHandle {
    fn name(self, cx: &App) -> SharedString {
        word(
            cx,
            match self {
                Self::Northwest => "mapArea.northwest",
                Self::Northeast => "mapArea.northeast",
                Self::Southeast => "mapArea.southeast",
                Self::Southwest => "mapArea.southwest",
                Self::Move => "mapArea.move",
                Self::Radius => "mapArea.radius",
            },
        )
    }

    fn cursor(self) -> CursorStyle {
        match self {
            Self::Move => CursorStyle::ClosedHand,
            Self::Radius => CursorStyle::ResizeLeftRight,
            Self::Northwest | Self::Southeast => CursorStyle::ResizeUpLeftDownRight,
            Self::Northeast | Self::Southwest => CursorStyle::ResizeUpRightDownLeft,
        }
    }

    fn is_round(self) -> bool {
        matches!(self, Self::Move | Self::Radius)
    }
}

/// Draws an area in the selection color.
///
/// While the tool draws, a drag draws a box from corner to corner, or a circle from its center.
/// Enter draws an area in the middle of the view, and Escape stops. After that, handles adjust the
/// area with the pointer or the arrow keys. Delete on a handle clears the area.
#[derive(Clone)]
pub struct MapArea {
    area: Option<Option<DrawnArea>>,
    default_area: Option<DrawnArea>,
    shape: MapAreaShape,
    active: Option<bool>,
    default_active: bool,
    corner: MapCorner,
    button: bool,
    change: Option<Heard<Option<DrawnArea>>>,
    turn: Option<Heard<bool>>,
}

impl Default for MapArea {
    fn default() -> Self {
        Self::new()
    }
}

impl MapArea {
    pub fn new() -> Self {
        Self {
            area: None,
            default_area: None,
            shape: MapAreaShape::Box,
            active: None,
            default_active: false,
            corner: MapCorner::TopRight,
            button: true,
            change: None,
            turn: None,
        }
    }

    /// Sets the drawn area, or `None`, when the app controls it.
    pub fn area(mut self, area: Option<DrawnArea>) -> Self {
        self.area = Some(area);
        self
    }

    /// Sets the area at the start, when the tool controls it.
    pub fn default_area(mut self, area: DrawnArea) -> Self {
        self.default_area = Some(area);
        self
    }

    /// Sets the shape of a new area.
    pub fn shape(mut self, shape: MapAreaShape) -> Self {
        self.shape = shape;
        self
    }

    /// Whether the tool draws a new area, when the app controls it.
    pub fn active(mut self, active: bool) -> Self {
        self.active = Some(active);
        self
    }

    /// Whether the tool draws a new area at the start.
    pub fn default_active(mut self, active: bool) -> Self {
        self.default_active = active;
        self
    }

    pub fn corner(mut self, corner: MapCorner) -> Self {
        self.corner = corner;
        self
    }

    /// Whether the button shows. Set it to false for an app that starts the tool from its own
    /// toolbar.
    pub fn button(mut self, button: bool) -> Self {
        self.button = button;
        self
    }

    /// Called with the area each time the user draws or adjusts one, and with `None` when the user
    /// clears it.
    pub fn on_area_change(mut self, change: impl Fn(&Option<DrawnArea>, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    pub fn on_active_change(mut self, turn: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.turn = Some(Rc::new(turn));
        self
    }
}

/// What the tool holds between frames.
#[derive(Default)]
struct Tool {
    active: bool,
    area: Option<DrawnArea>,
    /// The area while a drag draws or adjusts it.
    draft: Option<DrawnArea>,
    /// Where a drag that draws a new one began.
    from: Option<Position>,
    held: Option<Held>,
}

/// The tool, and who hears of it.
#[derive(Clone)]
struct Hand {
    tool: Entity<Tool>,
    change: Option<Heard<Option<DrawnArea>>>,
    turn: Option<Heard<bool>>,
}

impl Hand {
    fn edit(&self, cx: &mut App, edit: impl FnOnce(&mut Tool)) {
        self.tool.update(cx, |tool, cx: &mut Context<Tool>| {
            edit(tool);
            cx.notify();
        });
    }

    fn turn(&self, on: bool, window: &mut Window, cx: &mut App) {
        self.edit(cx, |tool| {
            tool.active = on;
            (tool.draft, tool.from) = (None, None);
        });
        if let Some(turn) = &self.turn {
            turn(&on, window, cx);
        }
    }

    fn set(&self, area: Option<DrawnArea>, window: &mut Window, cx: &mut App) {
        self.edit(cx, |tool| {
            tool.area = area.clone();
            (tool.draft, tool.held) = (None, None);
        });
        if let Some(change) = &self.change {
            change(&area, window, cx);
        }
    }

    /// Follows a handle; `area` is as it stands on this frame.
    fn drag(
        &self,
        handle: AreaHandle,
        area: &DrawnArea,
        (phase, at): (DragPhase, Position),
        window: &mut Window,
        cx: &mut App,
    ) {
        match phase {
            DragPhase::Start => self.edit(cx, |tool| {
                tool.held = Some(Held {
                    handle,
                    area: area.clone(),
                    from: at,
                })
            }),
            DragPhase::Move => self.edit(cx, |tool| {
                tool.draft = tool.held.as_ref().map(|held| held.adjusted(at));
            }),
            DragPhase::End => match self.tool.update(cx, |tool, _| {
                tool.held = None;
                tool.draft.take()
            }) {
                Some(next) => self.set(Some(next), window, cx),
                None => self.edit(cx, |_| {}),
            },
        }
    }
}

/// An area in the middle of the view, half its shorter side across.
fn in_the_middle(shape: MapAreaShape, map: &Projection) -> DrawnArea {
    let size = map.bounds.size;
    let reach = size.width.min(size.height) / 4.0;
    let middle = map.bounds.center();
    match shape {
        MapAreaShape::Box => {
            let reach = point(reach, reach);
            DrawnArea::boxed(map.position(middle - reach), map.position(middle + reach))
        }
        MapAreaShape::Circle => {
            let edge = map.position(middle + point(reach, px(0.0)));
            DrawnArea::drawn(shape, map.position(middle), edge)
        }
    }
}

impl MapPart for MapArea {
    fn draw(self: Box<Self>, frame: &mut MapFrame, window: &mut Window, cx: &mut App) -> Drawn {
        let tool = window.use_keyed_state("area", cx, |_, _| Tool {
            active: self.default_active,
            area: self.default_area.clone(),
            ..Tool::default()
        });
        let active = self.active.unwrap_or(tool.read(cx).active);
        let hand = Hand {
            tool: tool.clone(),
            change: self.change,
            turn: self.turn,
        };
        let mut drawn = Drawn::new();
        if self.button {
            let icon = match self.shape {
                MapAreaShape::Box => icons::SQUARE_DASHED,
                MapAreaShape::Circle => icons::CIRCLE_DASHED,
            };
            let hand = hand.clone();
            let button = MapButton::new("draw-area", word(cx, "mapArea.draw"), icon)
                .pressed(active)
                .corner(self.corner)
                .on_click(move |_, window, cx| hand.turn(!active, window, cx));
            drawn = drawn.corner(self.corner, button);
        }
        let map = frame.map;
        let new = self.shape;
        if active {
            let drawing = hand.clone();
            drawn = drawn.takes(move |press, window, cx| match press.phase {
                PressPhase::Start => drawing.edit(cx, |tool| tool.from = Some(press.position)),
                PressPhase::Move if press.dragged => drawing.edit(cx, |tool| {
                    tool.draft = tool.from.map(|from| DrawnArea::drawn(new, from, press.position));
                }),
                PressPhase::Move => {}
                PressPhase::End => {
                    if let Some(area) = drawing.tool.update(cx, |tool, _| tool.draft.take()) {
                        drawing.set(Some(area), window, cx);
                        drawing.turn(false, window, cx);
                    }
                }
            });
            let keys = hand.clone();
            drawn = drawn.keys(move |key, window, cx| {
                match key {
                    "escape" => {}
                    "enter" => keys.set(Some(in_the_middle(new, &map)), window, cx),
                    _ => return false,
                }
                keys.turn(false, window, cx);
                true
            });
        }

        let now = tool.read(cx);
        let area = self.area.unwrap_or_else(|| now.area.clone());
        let shown = now.draft.clone().or_else(|| area.clone());
        let Some(shown) = shown.filter(|area| area.positions.iter().all(|at| at.0.is_finite() && at.1.is_finite()))
        else {
            return drawn;
        };
        let near = shown.center.1;
        let (ring, edges) = (map.ring(&shown.positions, near), map.line(&shown.positions, near));
        let t = frame.t.clone();
        let look = t.paint("map-area.base.rest.area");
        let casing = t.color_at("card", 0.8);
        drawn = drawn.ink(move |brush| {
            let view = map.bounds;
            let edge = |width: f32| lines(edges.iter().map(Vec::as_slice), Stroke::new(width).round(), view);
            for (path, color) in [
                (shape([ring.as_slice()], view), look.ground),
                (edge(4.0), Some(casing)),
                (edge(2.0), look.edge),
            ] {
                if let (Some(path), Some(color)) = (path, color) {
                    brush.sketch(path, color);
                }
            }
        });
        let (Some(area), false) = (area, active) else {
            return drawn;
        };
        for (handle, at) in shown.handles() {
            let place = map.at_near(at, near);
            if map.sees(at) && map.bounds.dilate(px(HANDLE)).contains(&place) {
                drawn = drawn.child(HandleDot {
                    handle,
                    at,
                    place: place - map.bounds.origin,
                    map,
                    area: area.clone(),
                    hand: hand.clone(),
                });
            }
        }
        drawn
    }
}

/// One handle over the map, a small button.
#[derive(IntoElement)]
struct HandleDot {
    handle: AreaHandle,
    at: Position,
    /// Its middle, from the map's corner.
    place: Point<Pixels>,
    map: Projection,
    area: DrawnArea,
    hand: Hand,
}

impl RenderOnce for HandleDot {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            handle,
            at,
            place,
            map,
            area,
            hand,
        } = self;
        let t = tokens(window, cx);
        let name = handle.name(cx);
        let id = ElementId::from(name.clone());
        let focus = focus(id.clone(), window, cx);
        let radius = if handle.is_round() {
            px(HANDLE / 2.0)
        } else {
            t.radius("mini")
        };
        let own = focus.handle.clone();
        let (dragged, held) = (hand.clone(), area.clone());
        let drag = drag_area((id.clone(), "drag"), window, cx, move |drag, window, cx| {
            if drag.phase == DragPhase::Start {
                window.focus(&own, cx);
            }
            dragged.drag(handle, &held, (drag.phase, map.position(drag.position)), window, cx);
        });
        let keys = move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
            let step = px(if event.keystroke.modifiers.shift {
                NUDGE_FAR
            } else {
                NUDGE
            });
            let none = px(0.0);
            let by = match event.keystroke.key.as_str() {
                "left" => point(-step, none),
                "right" => point(step, none),
                "up" => point(none, -step),
                "down" => point(none, step),
                "delete" | "backspace" => {
                    cx.stop_propagation();
                    hand.set(None, window, cx);
                    return;
                }
                _ => return,
            };
            cx.stop_propagation();
            let to = map.position(map.at(at) + by);
            hand.set(Some(area.moved(handle, to)), window, cx);
        };
        let half = px(HANDLE / 2.0);
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(name.clone())
            .absolute()
            .left(place.x - half)
            .top(place.y - half)
            .square(px(HANDLE))
            .rounded(radius)
            .border_2()
            .paint(t.paint("map-area.base.rest.handle"))
            .elevation(&t, "surface")
            .occlude()
            .cursor(handle.cursor())
            .track_focus(&focus.handle.clone().tab_stop(true))
            .on_key_down(keys)
            .when(focus.visible, |dot| dot.child(ring(focus_outline(&t), radius, px(2.0))))
            .child(drag)
            .child(probe(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_turns_over_past_its_opposite_corner() {
        let area = DrawnArea::boxed((60.0, 5.0), (61.0, 6.0));
        assert_eq!(area.bounds, [5.0, 60.0, 6.0, 61.0]);
        assert_eq!(area.positions.len(), 5);
        assert_eq!(area.positions.first(), area.positions.last());
        // the northwest corner dragged past the southeast one
        let turned = area.moved(AreaHandle::Northwest, (59.0, 7.0));
        assert_eq!(turned.bounds, [6.0, 59.0, 7.0, 60.0]);
        let moved = area.moved(AreaHandle::Move, (61.5, 6.5));
        assert_eq!(moved.bounds, [6.0, 61.0, 7.0, 62.0]);
    }

    #[test]
    fn a_box_across_the_date_line_stays_there() {
        let area = DrawnArea::boxed((10.0, 175.0), (12.0, -175.0));
        assert_eq!(area.bounds, [175.0, 10.0, 185.0, 12.0]);
        assert_eq!(area.center, (11.0, 180.0));
        assert_eq!(DrawnArea::boxed((12.0, -175.0), (10.0, 175.0)), area);
        let wider = area.moved(AreaHandle::Northeast, (13.0, -170.0));
        assert_eq!(wider.bounds, [175.0, 10.0, 190.0, 13.0]);
        let east = area.moved(AreaHandle::Move, (11.0, -174.0));
        assert_eq!(east.bounds, [-179.0, 10.0, -169.0, 12.0]);
        let round = DrawnArea::circle((0.0, -179.5), 200_000.0);
        assert!(round.bounds[0] > 178.0 && round.bounds[2] < 183.0);
    }

    #[test]
    fn a_circle_reaches_its_edge_handle() {
        let area = DrawnArea::circle((60.0, 5.0), 1000.0);
        assert_eq!(area.positions.len(), CIRCLE_STEPS + 1);
        let handles = area.handles();
        assert_eq!(handles[0], (AreaHandle::Move, (60.0, 5.0)));
        assert!((distance((60.0, 5.0), handles[1].1) - 1000.0).abs() < 1e-6);
        let wider = area.moved(AreaHandle::Radius, destination((60.0, 5.0), 90.0, 2000.0));
        assert!((wider.radius.unwrap() - 2000.0).abs() < 1e-6);
    }
}
