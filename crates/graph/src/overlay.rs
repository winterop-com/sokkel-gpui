//! The things on top of a canvas. An overlay, such as a block picker, is beside a place in the
//! graph or in the window. A short message is along the bottom of the canvas.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, ClickEvent, ElementId, IntoElement, Pixels, Point, SharedString, Size,
    Window, canvas, div, point, prelude::*, px, size,
};
use sokkel_gpui::parts::pressable;
use sokkel_gpui::{
    DialogClose, Outline, PaintExt, TextExt, TextRole, focus_outline, icons, ring, row, spoken, tokens, word,
};

use crate::canvas::bend;
use crate::controls::{CanvasState, GraphControls};
use crate::edge::{GraphRouting, Stroke, line_of, midpoint, port_of, rough_route};
use crate::editing::GraphEdgeRef;

/// How far an overlay keeps from the canvas's edges and from its anchor.
const MARGIN: f32 = 8.0;
/// The least height an overlay's content is let have, however little room there is.
const LEAST_ROOM: f32 = 120.0;
/// The dot a link line ends in.
const LINK_DOT: f32 = 8.0;

/// The place of an overlay.
///
/// - In the graph, it follows the view during a pan and a zoom. It is a point in the graph's own
///   points, or the middle of an edge. It can also be a point beside the output of a node (`dx` and
///   `dy` from its port).
/// - In the window, it does not move. It is a point such as that of the pointer, a box such as the
///   button that opened it, or the middle of the canvas. Use the middle for an overlay that the
///   keyboard opened.
#[derive(Clone, Debug, PartialEq)]
pub enum GraphAnchor {
    Point(Point<f32>),
    Node { code: SharedString, dx: f32, dy: f32 },
    Edge(GraphEdgeRef),
    Window(Point<Pixels>),
    Box(Bounds<Pixels>),
    Center,
}

/// What an overlay is placed beside, in the canvas's own pixels: a `Point` it opens below and to
/// the right of, a `Box` it opens below or above without covering, or the `Center`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Point(Point<f32>),
    Box(Bounds<f32>),
    Center,
}

impl Target {
    fn of(at: &GraphAnchor, state: &CanvasState) -> Option<Self> {
        let in_graph = |at: Point<f32>| Self::Point(state.view.on_canvas(at));
        Some(match at {
            GraphAnchor::Point(at) => in_graph(*at),
            GraphAnchor::Node { code, dx, dy } => {
                let (_, node) = state.nodes.iter().find(|(known, _)| known == code)?;
                in_graph(port_of(node, state.direction, true) + point(*dx, *dy))
            }
            GraphAnchor::Edge(edge) => {
                let drawn = state.edges.iter().find(|drawn| drawn.edge == *edge)?;
                in_graph(midpoint(&drawn.line))
            }
            GraphAnchor::Window(at) => Self::Point(state.on_canvas(*at)),
            GraphAnchor::Box(at) => Self::Box(Bounds::new(state.on_canvas(at.origin), at.size.map(f32::from))),
            GraphAnchor::Center => Self::Center,
        })
    }

    /// The point a link line ends at.
    fn end(&self, canvas: Size<f32>) -> Point<f32> {
        match self {
            Self::Point(at) => *at,
            Self::Box(at) => at.center(),
            Self::Center => point(canvas.width / 2.0, canvas.height / 2.0),
        }
    }

    /// The room below and above a box.
    fn beside(at: &Bounds<f32>, canvas: Size<f32>) -> (f32, f32) {
        let below = canvas.height - MARGIN - MARGIN.max(at.bottom() + MARGIN);
        let above = (canvas.height - MARGIN).min(at.top() - MARGIN) - MARGIN;
        (below, above)
    }

    /// The most height what stands there may have.
    fn room(&self, canvas: Size<f32>) -> f32 {
        let room = match self {
            Self::Box(at) => {
                let (below, above) = Self::beside(at, canvas);
                below.max(above)
            }
            _ => canvas.height - MARGIN * 2.0,
        };
        room.max(LEAST_ROOM)
    }

    /// Where an overlay of `size` stands on the canvas. Beside a point it opens below and to the
    /// right, turning to the side with room. Beside a box it opens below it, lined up with its
    /// start, or above it when there is no room below, and on the side with more room when neither
    /// holds it.
    fn place(&self, size: Size<f32>, canvas: Size<f32>) -> Point<f32> {
        let most = point(canvas.width - MARGIN - size.width, canvas.height - MARGIN - size.height);
        let within = |at: f32, most: f32| at.min(most).max(MARGIN);
        match self {
            Self::Center => point(
                within((canvas.width - size.width) / 2.0, most.x),
                within((canvas.height - size.height) / 2.0, most.y),
            ),
            Self::Point(at) => {
                let turned = |at: f32, length: f32, most: f32| {
                    if at + MARGIN > most {
                        within(at - MARGIN - length, most)
                    } else {
                        at + MARGIN
                    }
                };
                point(turned(at.x, size.width, most.x), turned(at.y, size.height, most.y))
            }
            Self::Box(at) => {
                let (below, above) = Self::beside(at, canvas);
                let left = if at.left() > most.x {
                    at.right() - size.width
                } else {
                    at.left()
                };
                let under = size.height <= below || (size.height > above && below >= above);
                let top = if under {
                    MARGIN.max(at.bottom() + MARGIN)
                } else {
                    MARGIN.max((canvas.height - MARGIN).min(at.top() - MARGIN) - size.height)
                };
                point(within(left, most.x), top)
            }
        }
    }
}

type Close<E> = Rc<dyn Fn(&E, &mut Window, &mut App)>;
type Content = Box<dyn FnOnce(Size<f32>, &mut Window, &mut App) -> AnyElement>;

/// An element on top of a canvas, such as a [`crate::BlockPicker`]. It opens on the side with room,
/// never covers its button, and stays inside the canvas. Give it to the `over` of the canvas.
///
/// With `link`, a dashed line goes from the output of that node to the place, for a step that the
/// user adds there. It has the path of the edges. Escape and a press outside close it. A press on
/// the box beside it does not, so the button that opened it can close it.
#[derive(IntoElement)]
pub struct GraphOverlay {
    id: ElementId,
    controls: GraphControls,
    at: GraphAnchor,
    link: Option<SharedString>,
    close: Option<Close<DialogClose>>,
    content: Content,
}

impl GraphOverlay {
    /// An overlay. `content` is drawn with the maximum room that is available.
    pub fn new<E: IntoElement>(
        id: impl Into<ElementId>,
        controls: &GraphControls,
        at: GraphAnchor,
        content: impl FnOnce(Size<f32>, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            controls: controls.clone(),
            at,
            link: None,
            close: None,
            content: Box::new(move |room, window, cx| content(room, window, cx).into_any_element()),
        }
    }

    /// The node before the new step.
    pub fn link(mut self, node: impl Into<Option<SharedString>>) -> Self {
        self.link = node.into();
        self
    }

    /// Called with the reason for the close, [`DialogClose::Escape`] or [`DialogClose::Outside`].
    pub fn on_close(mut self, close: impl Fn(&DialogClose, &mut Window, &mut App) + 'static) -> Self {
        self.close = Some(Rc::new(close));
        self
    }
}

impl RenderOnce for GraphOverlay {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let state = self.controls.0.read(cx);
        let all = div().absolute().inset_0();
        let Some(target) = Target::of(&self.at, state) else {
            // what it stood beside is gone
            return all;
        };
        let (view, room, direction) = (state.view, state.canvas, state.direction);
        let end = target.end(room);
        let from = self
            .link
            .and_then(|link| state.nodes.iter().find(|(code, _)| *code == link));
        let link = from.map(|(_, node)| {
            let spot = |at: Point<f32>| Bounds::new(at, Size::default());
            let start = port_of(node, direction, true);
            let route = rough_route(&spot(start), &spot(view.in_graph(end)), direction);
            Stroke::pending(
                line_of(&route, GraphRouting::Orthogonal, direction, bend(&t)),
                t.color("ring"),
            )
        });
        let link = link.map(|line| {
            let line = canvas(
                |_, _, _| {},
                move |bounds, _, window, _| line.paint(bounds, bounds.origin + view.at.map(px), view.zoom, 0.0, window),
            );
            let dot = div()
                .absolute()
                .left(px(end.x - LINK_DOT / 2.0))
                .top(px(end.y - LINK_DOT / 2.0))
                .size(px(LINK_DOT))
                .rounded_full()
                .bg(t.color("ring"));
            div().absolute().inset_0().child(line.absolute().inset_0()).child(dot)
        });

        let most = size(room.width - MARGIN * 2.0, target.room(room));
        let content = (self.content)(most, window, cx);
        let (escape, beside) = (self.close.clone(), self.at);
        let content = div()
            .id(self.id)
            .occlude()
            .when_some(escape, |el, close| {
                el.on_key_down(move |event, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        close(&DialogClose::Escape, window, cx);
                    }
                })
            })
            .when_some(self.close, |el, close| {
                el.on_mouse_down_out(move |event, window, cx| {
                    if !matches!(&beside, GraphAnchor::Box(at) if at.contains(&event.position)) {
                        close(&DialogClose::Outside, window, cx);
                    }
                })
            })
            .child(content);
        // it is as large as its content asks, and stands by that
        let held = canvas(
            move |bounds, window, cx| {
                let mut content = content.into_any_element();
                let free = size(AvailableSpace::MinContent, AvailableSpace::MinContent);
                let size = content.layout_as_root(free, window, cx).map(f32::from);
                let at = target.place(size, bounds.size.map(f32::from));
                content.prepaint_at(bounds.origin + at.map(px), window, cx);
                content
            },
            |_, mut content, window, cx| content.paint(window, cx),
        );
        all.children(link).child(held.absolute().inset_0())
    }
}

/// A short message along the bottom of a canvas: the reason for a refused connection, or the result
/// of a gesture. Give it to the `over` of the canvas.
#[derive(IntoElement)]
pub struct GraphNotice {
    id: ElementId,
    words: SharedString,
    critical: bool,
    close: Option<Close<ClickEvent>>,
}

impl GraphNotice {
    pub fn new(id: impl Into<ElementId>, words: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            words: words.into(),
            critical: false,
            close: None,
        }
    }

    /// Gives the message the look of a refusal.
    pub fn critical(mut self) -> Self {
        self.critical = true;
        self
    }

    /// Adds a button that closes the message.
    pub fn on_close(mut self, close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.close = Some(Rc::new(close));
        self
    }
}

impl RenderOnce for GraphNotice {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (icon, ink, edge) = match self.critical {
            true => (icons::CIRCLE_ALERT, "critical-ink", t.color_at("critical", 0.6)),
            false => (icons::INFO, "muted-foreground", t.color("border")),
        };
        let close = self.close.map(|close| {
            let (el, focus) = pressable("close", word(cx, "graphNotice.close"), window, cx);
            let (ink, wash) = (t.color("foreground"), t.color("hover"));
            let radius = t.length("radius-sm");
            let outline = focus_outline(&t);
            let inside = Outline {
                offset: -outline.width,
                ..outline
            };
            el.relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(24.0))
                .rounded(radius)
                .text_color(t.color("muted-foreground"))
                .hover(move |el| el.text_color(ink).bg(wash))
                .on_click(move |event, window, cx| close(event, window, cx))
                .child(icons::X.size(px(14.0)))
                .when(focus.visible, |el| el.child(ring(inside, radius, px(0.0))))
        });
        let said = row()
            .id(self.id)
            .occlude()
            .max_w_full()
            .items_start()
            .gap(px(8.0))
            .py(px(6.0))
            .pl(px(10.0))
            .pr(px(if close.is_some() { 6.0 } else { 10.0 }))
            .border_1()
            .border_color(edge)
            .corner(&t, "control")
            .elevation(&t, "pop")
            .bg(t.color("popover"))
            .text_color(t.color("popover-foreground"))
            .text_role(&t, TextRole::Sm)
            .child(
                div()
                    .flex_none()
                    .mt(px(3.0))
                    .child(icon.size(px(16.0)).ink(t.color(ink))),
            )
            .child(
                div().min_w_0().py(px(1.0)).child(
                    spoken("said", self.words.clone())
                        .urgent(self.critical)
                        .around(self.words),
                ),
            )
            .children(close);
        div()
            .absolute()
            .left(px(12.0))
            .right(px(12.0))
            .bottom(px(12.0))
            .flex()
            .justify_center()
            .child(said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CANVAS: Size<f32> = Size {
        width: 500.0,
        height: 400.0,
    };

    #[test]
    fn beside_a_point_it_opens_below_right_and_turns_where_there_is_no_room() {
        let place = |x, y| Target::Point(point(x, y)).place(size(200.0, 150.0), CANVAS);
        assert_eq!(place(100.0, 100.0), point(108.0, 108.0));
        assert_eq!(place(450.0, 380.0), point(242.0, 222.0));
    }

    #[test]
    fn beside_a_box_it_opens_above_when_below_has_no_room() {
        let button = Target::Box(Bounds::new(point(460.0, 360.0), size(28.0, 28.0)));
        let at = button.place(size(256.0, 200.0), CANVAS);
        assert_eq!(at, point(488.0 - 256.0, 360.0 - 8.0 - 200.0));
        assert_eq!(button.room(CANVAS), 344.0);
    }
}
