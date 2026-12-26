//! The layer of an editor above its boxes: their ports, the add buttons, the connection during a
//! drag, and the reason to refuse it. It also has the box around nodes, and the place where the
//! user can drop a block from a palette.

use gpui::{AnyElement, App, Div, ElementId, Entity, Point, SharedString, Window, canvas, div, prelude::*, px};
use sokkel_gpui::parts::pressable;
use sokkel_gpui::{
    DragData, PaintExt, Side, TextExt, TextRole, Tokens, Tooltip, focus, focus_outline, icons, mix_oklab, ring, row,
    word,
};

use crate::blocks::BLOCK_DRAG;
use crate::controls::{CanvasState, Grip, INSERT, PORT, Press};
use crate::edge::{Stroke, connection, port_of};
use crate::editing::{GraphEditing, GraphEvent, GraphPointer};
use crate::view::GraphView;

/// An output's side while it offers to add a step, and the plus in it.
const PORT_GROWN: f32 = 16.0;
const PLUS: f32 = 10.0;
/// How far from the pointer a refusal stands, and the widest it is.
const VERDICT_OFFSET: f32 = 14.0;
const VERDICT_WIDTH: f32 = 256.0;

pub(crate) fn node_id(code: &SharedString) -> ElementId {
    ElementId::from((ElementId::from("node"), code.clone()))
}

/// A square around a point of the canvas.
fn square(at: Point<f32>, side: f32) -> Div {
    div()
        .absolute()
        .left(px(at.x - side / 2.0))
        .top(px(at.y - side / 2.0))
        .size(px(side))
}

/// What an add button stands on: an edge's middle, or a node's output, which is square and is
/// dragged from as well.
#[derive(Clone, Copy, PartialEq)]
enum Spot {
    Edge,
    Output,
}

fn add_button(
    id: ElementId,
    spot: Spot,
    at: Point<f32>,
    zoom: f32,
    state: &Entity<CanvasState>,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
    act: impl Fn(GraphPointer, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let (key, side) = match spot {
        Spot::Edge => ("graph.insert", INSERT * zoom),
        Spot::Output => ("graph.append", PORT_GROWN * zoom),
    };
    let radius = match spot {
        Spot::Edge => px(side / 2.0),
        Spot::Output => t.radius("chip") * zoom,
    };
    let name = word(cx, key);
    let (el, focus) = pressable(id.clone(), name.clone(), window, cx);
    let (lit, ink) = (t.color("ring"), t.color("background"));
    let state = state.clone();
    let el = el
        .absolute()
        .left(px(at.x - side / 2.0))
        .top(px(at.y - side / 2.0))
        .size(px(side))
        .flex()
        .items_center()
        .justify_center()
        .rounded(radius)
        .border(px(zoom.max(0.5)))
        .border_color(t.color("border-strong"))
        .bg(t.color("card"))
        .text_color(t.color("muted-foreground"))
        .hover(move |el| el.bg(lit).border_color(lit).text_color(ink))
        // an output is dragged from too, which the ground under it hears
        .when(spot == Spot::Edge, |el| el.occlude())
        .on_click(move |event, window, cx| {
            let held = state.read(cx);
            if event.is_keyboard() || spot == Spot::Edge || !held.dragged {
                act(held.pointer_at(held.in_window(at)), window, cx);
            }
        })
        .child(icons::PLUS.size(px(PLUS * zoom)))
        .when(focus.visible, |el| {
            el.child(ring(focus_outline(t), radius, px(zoom.max(0.5))))
        });
    let tip = Tooltip::new(name).side(Side::Top);
    tip.on(id, focus.visible, el, window, cx).into_any_element()
}

/// The ports of every box and the add buttons.
pub(crate) fn handles(
    state: &Entity<CanvasState>,
    editing: &GraphEditing,
    chosen: &[SharedString],
    view: &GraphView,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let held = state.read(cx);
    let (direction, nodes, under) = (held.direction, held.nodes.clone(), held.node_under.clone());
    let connecting = held.dragged
        && matches!(
            &held.press,
            Some(Press {
                grip: Grip::Port { .. },
                ..
            })
        );
    let carrying = held.dragged && held.press.is_some();
    let edge = held.edge_under.as_ref().or(held.edge.as_ref());
    let edge = held.edges.iter().find(|drawn| Some(&drawn.edge) == edge && drawn.bare);
    let edge = edge.map(|drawn| (drawn.edge.clone(), drawn.middle));

    let mut all = Vec::new();
    for (code, node) in &nodes {
        for outward in [false, true] {
            let at = view.on_canvas(port_of(node, direction, outward));
            let id = ElementId::from((ElementId::from(if outward { "out" } else { "in" }), code.clone()));
            let mut reached = |id: ElementId| focus(id, window, cx).visible;
            let offers = outward
                && !carrying
                && editing.can_append(code)
                && (under.as_ref() == Some(code)
                    || chosen.contains(code)
                    || reached(node_id(code))
                    || reached(id.clone()));
            if offers {
                let (tell, node) = (editing.tell.clone(), code.clone());
                let act = move |at: GraphPointer, window: &mut Window, cx: &mut App| {
                    tell(&GraphEvent::Append { node: node.clone(), at }, window, cx);
                };
                all.push(add_button(id, Spot::Output, at, view.zoom, state, t, window, cx, act));
                continue;
            }
            let (lit, card) = (t.color("ring"), t.color("card"));
            let (fill, edge) = if connecting {
                (mix_oklab(lit, card, 0.45), lit)
            } else {
                (card, t.color("border-strong"))
            };
            let port = square(at, PORT * view.zoom)
                .id(id)
                .rounded(t.radius("chip") * view.zoom)
                .border(px(view.zoom.max(0.5)))
                .border_color(edge)
                .bg(fill)
                .cursor_crosshair()
                .hover(move |port| port.bg(lit).border_color(lit));
            all.push(port.into_any_element());
        }
    }
    if let Some((edge, middle)) = edge.filter(|_| editing.insert && !carrying) {
        let id = ElementId::from(("insert", edge.nth));
        let (at, tell) = (view.on_canvas(middle), editing.tell.clone());
        let act = move |at: GraphPointer, window: &mut Window, cx: &mut App| {
            tell(&GraphEvent::Insert { edge: edge.clone(), at }, window, cx);
        };
        all.push(add_button(id, Spot::Edge, at, view.zoom, state, t, window, cx, act));
    }
    all
}

/// The connection being drawn, dashed from its port to the pointer or to the node the keys are at,
/// `aimed`, and beside that end why the node there refuses it.
pub(crate) fn connecting(
    state: &Entity<CanvasState>,
    editing: &GraphEditing,
    aimed: Option<&SharedString>,
    view: &GraphView,
    t: &Tokens,
    cx: &App,
) -> Option<AnyElement> {
    let held = state.read(cx);
    let place = |code: &SharedString| held.nodes.iter().find(|(one, _)| one == code).map(|(_, at)| at);
    let (node, outward, pointer, over) = match (&held.press, &held.linking) {
        (
            Some(Press {
                grip: Grip::Port { node, outward },
                ..
            }),
            _,
        ) if held.dragged => (
            node,
            outward,
            held.on_canvas(held.pointer),
            held.node_near(held.pointer),
        ),
        (_, Some(from)) => {
            let over = aimed.filter(|over| *over != from)?;
            let end = view.on_canvas(port_of(place(over)?, held.direction, false));
            (from, &true, end, Some(over))
        }
        _ => return None,
    };
    let from = port_of(place(node)?, held.direction, *outward);
    let line = connection(from, view.in_graph(pointer), held.direction, *outward);
    let line = Stroke::pending(line, t.color("ring"));
    let view = *view;
    let line = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| line.paint(bounds, bounds.origin + view.at.map(px), view.zoom, 0.0, window),
    );

    let refused = match over.and_then(|over| editing.joined(node, *outward, over)) {
        Some(GraphEvent::Refuse { reason, .. }) => {
            Some(verdict(reason, pointer, held.canvas.width, held.canvas.height, t))
        }
        _ => None,
    };
    let all = div()
        .absolute()
        .inset_0()
        .child(line.absolute().inset_0())
        .children(refused);
    Some(all.into_any_element())
}

/// Why a connection is refused, below and right of the pointer, or on its other side near an edge.
fn verdict(reason: SharedString, at: Point<f32>, width: f32, height: f32, t: &Tokens) -> impl IntoElement {
    let foot = 64.0;
    row()
        .absolute()
        .map(|el| match at.x + VERDICT_OFFSET + VERDICT_WIDTH > width {
            true => el.right(px(width - at.x + VERDICT_OFFSET)),
            false => el.left(px(at.x + VERDICT_OFFSET)),
        })
        .map(|el| match at.y + VERDICT_OFFSET + foot > height {
            true => el.bottom(px(height - at.y + VERDICT_OFFSET)),
            false => el.top(px(at.y + VERDICT_OFFSET)),
        })
        .max_w(px(VERDICT_WIDTH))
        .items_start()
        .gap(px(6.0))
        .px(px(8.0))
        .py(px(6.0))
        .border_1()
        .border_color(t.color_at("critical", 0.6))
        .corner(t, "control")
        .elevation(t, "pop")
        .bg(t.color("popover"))
        .text_color(t.color("popover-foreground"))
        .text_role(t, TextRole::Help)
        .child(
            div()
                .flex_none()
                .mt(px(1.0))
                .child(icons::CIRCLE_ALERT.size(px(14.0)).ink(t.color("critical-ink"))),
        )
        .child(div().min_w_0().child(reason))
}

/// The box drawn round the nodes to choose.
pub(crate) fn band(state: &Entity<CanvasState>, t: &Tokens, cx: &App) -> Option<Div> {
    let band = state.read(cx).band()?;
    Some(
        div()
            .absolute()
            .left(px(band.origin.x))
            .top(px(band.origin.y))
            .w(px(band.size.width))
            .h(px(band.size.height))
            .border_1()
            .border_dashed()
            .border_color(t.color("foreground"))
            .bg(t.color_at("foreground", 0.08)),
    )
}

/// Takes a palette's block let go over the canvas, whose edge is dashed while one is held there.
pub(crate) fn drop_target(state: &Entity<CanvasState>, editing: &GraphEditing, t: &Tokens) -> impl IntoElement {
    let (state, tell, lit) = (state.clone(), editing.tell.clone(), t.color("ring"));
    div()
        .absolute()
        .inset_0()
        .border_2()
        .border_dashed()
        .border_color(gpui::transparent_black())
        .corner(t, "surface")
        .can_drop(|carried, _, _| {
            carried
                .downcast_ref::<DragData>()
                .is_some_and(|data| data.kind == BLOCK_DRAG)
        })
        .drag_over::<DragData>(move |style, _, _, _| style.border_color(lit))
        .on_drop::<DragData>(move |item, window, cx| {
            let at = state.read(cx).pointer_at(window.mouse_position());
            tell(
                &GraphEvent::DropItem {
                    item: item.id.clone(),
                    at,
                },
                window,
                cx,
            );
        })
}
