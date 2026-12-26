//! The state of a canvas between frames, and the functions that move its view from outside.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext as _, Bounds, ElementId, Entity, FocusHandle, Pixels, Point, SharedString, Size, point, px,
};
use sokkel_gpui::MenuItem;

use crate::edge::{GraphRouting, distance_to, port_of};
use crate::editing::{GraphEdgeRef, GraphPointer};
use crate::layout::{GraphDirection, GraphSpacing, PlacedGraph, Ranked, Wrap};
use crate::node::Widths;
use crate::view::GraphView;

/// How long a zoom button's step takes.
const GLIDE: Duration = Duration::from_millis(120);
/// A port's side, the least room a press has for one, and how near an edge a press takes it.
pub(crate) const PORT: f32 = 10.0;
const PORT_REACH: f32 = 12.0;
const EDGE_REACH: f32 = 6.0;
/// The side of an edge's add button.
pub(crate) const INSERT: f32 = 16.0;
/// How many layouts are kept: one shape measured both ways, and the shape before it.
const KEPT: usize = 4;

/// What decides where a graph's nodes and edges go.
#[derive(Clone, PartialEq)]
struct Shape {
    sizes: Rc<[Size<f32>]>,
    edges: Rc<[(usize, usize)]>,
    direction: GraphDirection,
    spacing: GraphSpacing,
    wrap: Wrap,
}

/// How a graph is laid out by choice: another choice fits the view again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Way {
    pub direction: GraphDirection,
    pub spacing: GraphSpacing,
    pub routing: GraphRouting,
    pub wrap_width: Option<f32>,
    pub wrap_to_canvas: bool,
}

/// The layouts kept, and the ranks of the graph last laid out, which its boxes' sizes leave alone.
#[derive(Default)]
struct Layouts {
    ranked: Option<(usize, Rc<[(usize, usize)]>, Rc<Ranked>)>,
    placed: Vec<(Shape, Rc<PlacedGraph>)>,
}

impl Layouts {
    fn ranked(&mut self, nodes: usize, edges: &Rc<[(usize, usize)]>) -> Rc<Ranked> {
        let kept = self.ranked.as_ref();
        if let Some((_, _, ranked)) = kept.filter(|(n, known, _)| (*n, known) == (nodes, edges)) {
            return ranked.clone();
        }
        let ranked = Rc::new(Ranked::new(nodes, edges, None));
        self.ranked = Some((nodes, edges.clone(), ranked.clone()));
        ranked
    }
}

/// What a press on the canvas took hold of.
#[derive(Clone)]
pub(crate) enum Grip {
    Ground,
    /// A box drawn round the nodes to choose.
    Band,
    /// Nodes, each with the corner it had.
    Nodes(Vec<(SharedString, Point<f32>)>),
    /// A node's output, or its input.
    Port {
        node: SharedString,
        outward: bool,
    },
}

/// A press on the canvas: where, and what it looked at then.
#[derive(Clone)]
pub(crate) struct Press {
    pub at: Point<Pixels>,
    pub view: GraphView,
    pub grip: Grip,
}

/// An edge as it was last drawn.
pub(crate) struct DrawnEdge {
    pub edge: GraphEdgeRef,
    pub line: Vec<Point<f32>>,
    pub middle: Point<f32>,
    /// Bare at its middle, where an add button may stand.
    pub bare: bool,
}

pub(crate) struct CanvasState {
    pub view: GraphView,
    /// The reader has panned or zoomed, so the view no longer follows the drawing.
    pub moved: bool,
    glide: Option<(GraphView, Instant)>,
    pub press: Option<Press>,
    /// The last press moved, so its release chooses nothing.
    pub dragged: bool,
    /// What the last press took hold of, once it is let go as well.
    pub last: Option<Grip>,
    /// Where the pointer was last heard of during a press.
    pub pointer: Point<Pixels>,
    pub wheeled: Option<Instant>,
    /// How the graph was last laid out.
    pub way: Option<Way>,
    /// The canvas's own corner in the window, and its size.
    pub origin: Point<Pixels>,
    pub canvas: Size<f32>,
    pub direction: GraphDirection,
    pub nodes: Vec<(SharedString, Bounds<f32>)>,
    /// The edges of an editor.
    pub edges: Vec<DrawnEdge>,
    /// The edge chosen, the one pointed at, and the node pointed at, on an editor.
    pub edge: Option<GraphEdgeRef>,
    pub edge_under: Option<GraphEdgeRef>,
    pub node_under: Option<SharedString>,
    /// The canvas's own focus, which an editor's keys are heard through.
    pub focus: FocusHandle,
    /// The node a connection is drawn from with the keys, to the one that has the focus.
    pub linking: Option<SharedString>,
    /// The node or edge the keyboard last came to.
    pub focused: Option<ElementId>,
    /// The one that has the focus, by whatever way it came, and its handle.
    pub head: Option<(ElementId, FocusHandle)>,
    pub menu: Option<(Point<Pixels>, Vec<MenuItem>)>,
    /// When the canvas first stood, which its flowing edges count from.
    pub began: Instant,
    layouts: RefCell<Layouts>,
    pub widths: RefCell<Widths>,
}

impl CanvasState {
    pub(crate) fn new(cx: &App) -> Self {
        Self {
            view: GraphView::default(),
            moved: false,
            glide: None,
            press: None,
            dragged: false,
            last: None,
            pointer: Point::default(),
            wheeled: None,
            way: None,
            origin: Point::default(),
            canvas: Size::default(),
            direction: GraphDirection::default(),
            nodes: Vec::new(),
            edges: Vec::new(),
            edge: None,
            edge_under: None,
            node_under: None,
            focus: cx.focus_handle(),
            linking: None,
            focused: None,
            head: None,
            menu: None,
            began: cx.background_executor().now(),
            layouts: RefCell::default(),
            widths: RefCell::default(),
        }
    }

    /// The graph laid out, kept while its shape stays the same.
    pub(crate) fn placed(
        &self,
        sizes: &Rc<[Size<f32>]>,
        edges: &Rc<[(usize, usize)]>,
        direction: GraphDirection,
        spacing: GraphSpacing,
        wrap: Wrap,
    ) -> Rc<PlacedGraph> {
        let shape = Shape {
            sizes: sizes.clone(),
            edges: edges.clone(),
            direction,
            spacing,
            wrap,
        };
        let mut kept = self.layouts.borrow_mut();
        if let Some((_, placed)) = kept.placed.iter().find(|(known, _)| *known == shape) {
            return placed.clone();
        }
        let ranked = kept.ranked(sizes.len(), edges);
        let placed = Rc::new(wrap.placed(&ranked, sizes, edges, direction, spacing));
        kept.placed.insert(0, (shape, placed.clone()));
        kept.placed.truncate(KEPT);
        placed
    }

    /// Takes the nodes as they are drawn now. One that is gone is let go of, and a press that holds
    /// nothing any more ends.
    pub(crate) fn stand(&mut self, nodes: Vec<(SharedString, Bounds<f32>)>) {
        self.nodes = nodes;
        let Some(press) = &mut self.press else { return };
        let stands = |code: &SharedString| self.nodes.iter().any(|(known, _)| known == code);
        let holds = match &mut press.grip {
            Grip::Ground | Grip::Band => true,
            Grip::Port { node, .. } => stands(node),
            Grip::Nodes(held) => {
                held.retain(|(code, _)| stands(code));
                !held.is_empty()
            }
        };
        if !holds {
            self.press = None;
        }
    }

    /// Brings what the keyboard came to into view, once.
    pub(crate) fn reach(&mut self, id: &ElementId, at: &Bounds<f32>) -> bool {
        if self.focused.as_ref() == Some(id) {
            return false;
        }
        self.focused = Some(id.clone());
        let hidden = !self.view.shows(at, self.canvas);
        if hidden {
            self.go(self.view.centered(at, self.canvas));
        }
        hidden
    }

    /// The view the reader has moved to, at once.
    pub(crate) fn go(&mut self, view: GraphView) {
        self.glide = None;
        self.moved = true;
        self.view = view;
    }

    /// The view as it is drawn now, and whether it is still on its way.
    pub(crate) fn drawn(&mut self, now: Instant) -> (GraphView, bool) {
        let Some((from, started)) = self.glide else {
            return (self.view, false);
        };
        let share = now.duration_since(started).as_secs_f32() / GLIDE.as_secs_f32();
        if share >= 1.0 {
            self.glide = None;
            return (self.view, false);
        }
        (from.toward(&self.view, share), true)
    }

    /// A point of the window in the canvas's own pixels.
    pub(crate) fn on_canvas(&self, at: Point<Pixels>) -> Point<f32> {
        point(f32::from(at.x - self.origin.x), f32::from(at.y - self.origin.y))
    }

    /// A point of the canvas in the window.
    pub(crate) fn in_window(&self, at: Point<f32>) -> Point<Pixels> {
        self.origin + at.map(px)
    }

    /// The node under a point of the window.
    pub(crate) fn node_at(&self, at: Point<Pixels>) -> Option<&SharedString> {
        let at = self.view.in_graph(self.on_canvas(at));
        let under = self.nodes.iter().rev().find(|(_, node)| node.contains(&at));
        under.map(|(code, _)| code)
    }

    /// The node a connection let go at a point of the window ends at: its box, or a port at its
    /// edge.
    pub(crate) fn node_near(&self, at: Point<Pixels>) -> Option<&SharedString> {
        let at = self.view.in_graph(self.on_canvas(at));
        let near = |node: &Bounds<f32>| node.dilate(PORT / 2.0).contains(&at);
        let under = self.nodes.iter().rev().find(|(_, node)| near(node));
        under.map(|(code, _)| code)
    }

    /// The port at a point of the window, and whether it is its node's output.
    pub(crate) fn port_at(&self, at: Point<Pixels>) -> Option<(SharedString, bool)> {
        let at = self.on_canvas(at);
        let reach = (PORT * self.view.zoom).max(PORT_REACH) / 2.0;
        let near = |port: Point<f32>| (port.x - at.x).abs() <= reach && (port.y - at.y).abs() <= reach;
        self.nodes.iter().rev().find_map(|(code, node)| {
            let port = |outward| self.view.on_canvas(port_of(node, self.direction, outward));
            let outward = [true, false].into_iter().find(|outward| near(port(*outward)))?;
            Some((code.clone(), outward))
        })
    }

    /// The edge at a point of the window.
    pub(crate) fn edge_at(&self, at: Point<Pixels>) -> Option<GraphEdgeRef> {
        let at = self.view.in_graph(self.on_canvas(at));
        let reach = EDGE_REACH / self.view.zoom;
        let far = self.edges.iter().map(|drawn| (drawn, distance_to(&drawn.line, at)));
        let near = far.filter(|(_, far)| *far <= reach).min_by(|a, b| a.1.total_cmp(&b.1));
        near.map(|(drawn, _)| drawn.edge.clone())
    }

    /// Hears of the pointer at a point of the window, `over` the canvas or not; true where it came
    /// to another node or edge.
    pub(crate) fn point_at(&mut self, at: Point<Pixels>, over: bool) -> bool {
        let node = over.then(|| self.node_near(at)).flatten().cloned();
        // the add button on an edge covers the canvas, and keeps its edge pointed at
        let on_button = self.edge_under.as_ref().is_some_and(|edge| {
            let drawn = self.edges.iter().find(|drawn| drawn.edge == *edge);
            let middle = drawn.map(|drawn| self.view.on_canvas(drawn.middle));
            let at = self.on_canvas(at);
            middle.is_some_and(|m| (m.x - at.x).hypot(m.y - at.y) <= INSERT * self.view.zoom / 2.0)
        });
        let edge = match () {
            () if on_button => self.edge_under.clone(),
            () if over && node.is_none() => self.edge_at(at),
            () => None,
        };
        let changed = (&node, &edge) != (&self.node_under, &self.edge_under);
        (self.node_under, self.edge_under) = (node, edge);
        changed
    }

    pub(crate) fn pointer_at(&self, at: Point<Pixels>) -> GraphPointer {
        GraphPointer {
            window: at,
            graph: self.view.in_graph(self.on_canvas(at)),
        }
    }

    /// The nodes a drag holds, each where it has come to.
    pub(crate) fn carried(&self) -> Vec<(SharedString, Point<f32>)> {
        let Some(Press {
            at,
            grip: Grip::Nodes(nodes),
            ..
        }) = &self.press
        else {
            return Vec::new();
        };
        if !self.dragged {
            return Vec::new();
        }
        let far = (self.pointer - *at).map(|far| f32::from(far) / self.view.zoom);
        nodes.iter().map(|(code, was)| (code.clone(), *was + far)).collect()
    }

    /// The box being drawn round nodes, in the canvas's own pixels.
    pub(crate) fn band(&self) -> Option<Bounds<f32>> {
        let Some(Press {
            at, grip: Grip::Band, ..
        }) = &self.press
        else {
            return None;
        };
        let (a, b) = (self.on_canvas(*at), self.on_canvas(self.pointer));
        self.dragged.then(|| Bounds::from_corners(a.min(&b), a.max(&b)))
    }

    /// The nodes wholly inside that box.
    pub(crate) fn banded(&self) -> Vec<SharedString> {
        let Some(band) = self.band() else { return Vec::new() };
        let inside = |node: &Bounds<f32>| {
            let (start, end) = (
                self.view.on_canvas(node.origin),
                self.view.on_canvas(node.bottom_right()),
            );
            band.contains(&start) && band.contains(&end)
        };
        let inside = self.nodes.iter().filter(|(_, node)| inside(node));
        inside.map(|(code, _)| code.clone()).collect()
    }
}

/// The controls that zoom and fit a canvas from another place, such as the head of a panel. The app
/// makes them. It gives them to a graph with `controls`, and to [`crate::GraphViewButtons`] or its
/// own buttons.
#[derive(Clone)]
pub struct GraphControls(pub(crate) Entity<CanvasState>);

impl GraphControls {
    pub fn new(cx: &mut App) -> Self {
        Self(cx.new(|cx| CanvasState::new(cx)))
    }

    pub fn zoom_in(&self, cx: &mut App) {
        self.step(true, cx);
    }

    pub fn zoom_out(&self, cx: &mut App) {
        self.step(false, cx);
    }

    /// Fits the full graph again. The view then keeps the fit, as before the user moved it.
    pub fn fit(&self, cx: &mut App) {
        self.0.update(cx, |state, cx| {
            state.moved = false;
            state.glide = None;
            cx.notify();
        });
    }

    /// Whether the canvas is empty.
    pub fn is_empty(&self, cx: &App) -> bool {
        self.0.read(cx).nodes.is_empty()
    }

    /// The direction of the graph: right, or down in a narrow canvas.
    pub fn direction(&self, cx: &App) -> GraphDirection {
        self.0.read(cx).direction
    }

    /// The box of a node, in the graph's own points.
    pub fn node_box(&self, code: &str, cx: &App) -> Option<Bounds<f32>> {
        let nodes = &self.0.read(cx).nodes;
        nodes.iter().find(|(known, _)| known == code).map(|(_, node)| *node)
    }

    /// Changes a point of the window into the graph's own points.
    pub fn to_graph(&self, at: Point<Pixels>, cx: &App) -> Point<f32> {
        let state = self.0.read(cx);
        state.view.in_graph(state.on_canvas(at))
    }

    fn step(&self, closer: bool, cx: &mut App) {
        let still = cx.reduce_motion();
        let now = cx.background_executor().now();
        self.0.update(cx, |state, cx| {
            let from = state.drawn(now).0;
            let middle = point(state.canvas.width / 2.0, state.canvas.height / 2.0);
            let to = state.view.stepped(closer, middle);
            state.go(to);
            state.glide = (!still).then_some((from, now));
            cx.notify();
        });
    }
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, size};

    use super::*;

    #[gpui::test]
    fn a_press_lets_go_of_the_nodes_that_go(cx: &mut TestAppContext) {
        let mut state = cx.update(|cx| CanvasState::new(cx));
        let at = |x: f32| Bounds::new(point(x, 0.0), size(100.0, 40.0));
        let nodes = |codes: &[&'static str]| codes.iter().map(|code| (SharedString::from(*code), at(0.0))).collect();
        let press = |grip| {
            Some(Press {
                view: GraphView::default(),
                at: Point::default(),
                grip,
            })
        };
        state.stand(nodes(&["fetch", "check"]));
        let held = [("fetch".into(), Point::default()), ("check".into(), Point::default())];
        state.press = press(Grip::Nodes(held.to_vec()));
        state.dragged = true;
        state.stand(nodes(&["check"]));
        let codes: Vec<_> = state.carried().into_iter().map(|(code, _)| code).collect();
        assert_eq!(codes, ["check"]);
        state.stand(nodes(&["load"]));
        assert!(state.press.is_none(), "a press that holds nothing ends");
        state.press = press(Grip::Band);
        state.stand(Vec::new());
        assert!(state.press.is_some());
    }
}
