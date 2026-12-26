//! The canvas for a graph. It does the layout of the boxes and the edges, and the fit, the pan and
//! the zoom. The user chooses a node with a press or with the keyboard.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, Div, ElementId, Entity, FocusHandle, KeyDownEvent, Pixels, Point, Role, SharedString,
    Size, Stateful, Window, anchored, container_query, div, point, prelude::*, px,
};
use sokkel_gpui::parts::{nearest_toward, own_width, pressable};
use sokkel_gpui::{
    Menu, MenuItem, PaintExt, PopoverHandle, TextExt, TextRole, Tokens, col, fitted, focus, focus_outline, one_line,
    popover_state, ring, status_look, tokens, word,
};

use crate::controls::{CanvasState, DrawnEdge, GraphControls, Grip, Way};
use crate::edge::{EdgeMotion, GraphLink, GraphRouting, Stroke, line_of, loop_of, midpoint, rough_route};
use crate::editing::{GraphEdgeRef, GraphEditing, GraphEvent};
use crate::ground::{Ground, adds};
use crate::handles::{band, connecting, drop_target, handles, node_id};
use crate::layout::{GraphDirection, GraphSpacing, Wrap, around};
use crate::node::{Face, GraphNode, MAX_WIDTH, MIN_WIDTH, NodeLook};
use crate::toolbar::TOOLBAR_HEIGHT;
use crate::view::{FITTED_MIN_HEIGHT, Fit, GraphView, fit_direction};
use crate::view_buttons::{
    CORNER_MARGIN, GraphControlButton, GraphViewButtons, GraphViewHints, VIEW_BUTTONS, corner_room,
};

/// The tallest a filled frame insists on for its drawing when not told.
const FILL_FLOOR: f32 = 360.0;
/// How long flowing dashes take to reach the next one's place.
const FLOW: Duration = Duration::from_millis(700);
/// How far a toolbar stands from the canvas's corner, and the room a fit keeps clear for one.
const TOOLBAR_MARGIN: f32 = 8.0;
const TOOLBAR_ROOM: f32 = TOOLBAR_MARGIN + TOOLBAR_HEIGHT;
/// How far an arrow key moves the chosen boxes, and with Shift held.
const NUDGE: f32 = 5.0;
const NUDGE_FAR: f32 = 20.0;
/// The room a label's chip takes around its words, and its height.
const LABEL_PAD: f32 = 10.0;
const LABEL_HEIGHT: f32 = 17.0;
/// How far a node may be put, and how far past the canvas what stands there is still drawn.
const FARTHEST: f32 = 1e7;
const SEEN_PAST: f32 = 48.0;
/// The side of what the keyboard comes to an edge by.
const EDGE_STOP: f32 = 12.0;

/// How a canvas fits in its place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GraphFrame {
    /// Fills its box, on a background with dots. The wheel zooms.
    #[default]
    Stage,
    /// Is as tall as its drawing at the available width. The wheel scrolls the page past it, and
    /// zooms with the Control or Command key.
    Fitted,
    /// Fills its box on the background of the panel. It is at least as tall as its drawing, up to a
    /// limit. Each notch of the wheel zooms one step.
    Filled,
}

type Select = Rc<dyn Fn(&Option<SharedString>, &mut Window, &mut App)>;
type SelectSeveral = Rc<dyn Fn(&[SharedString], &mut Window, &mut App)>;
type Over = Rc<dyn Fn(&GraphControls, &mut Window, &mut App) -> AnyElement>;
type AllOver = Rc<dyn Fn(&GraphControls, &mut Window, &mut App) -> Vec<AnyElement>>;
type Buttons = Rc<dyn Fn(&GraphControls, &mut Window, &mut App) -> Vec<GraphControlButton>>;
type NodeMenu = Rc<dyn Fn(&SharedString, Point<f32>, &mut Window, &mut App) -> Vec<MenuItem>>;
type PaneMenu = Rc<dyn Fn(Point<f32>, &mut Window, &mut App) -> Vec<MenuItem>>;

/// The options of every graph other than its data. Set them through [`GraphOptioned`].
#[derive(Clone)]
pub struct GraphOptions {
    label: Option<SharedString>,
    empty: Option<SharedString>,
    pub(crate) frame: GraphFrame,
    direction: Option<GraphDirection>,
    spacing: GraphSpacing,
    routing: GraphRouting,
    widths: (f32, f32),
    wrap_width: Option<f32>,
    wrap_to_canvas: bool,
    fit: Fit,
    fill_floor: f32,
    pub(crate) view_buttons: bool,
    view_hints: GraphViewHints,
    extra_buttons: Option<Buttons>,
    controls: Option<GraphControls>,
    pub(crate) double_click: bool,
    pub(crate) select: Option<Select>,
    pub(crate) select_several: Option<SelectSeveral>,
    pub(crate) node_menu: Option<NodeMenu>,
    pub(crate) pane_menu: Option<PaneMenu>,
    pub(crate) editing: Option<GraphEditing>,
    toolbar: Option<Over>,
    over: Option<AllOver>,
    empty_action: Option<Over>,
}

impl Default for GraphOptions {
    fn default() -> Self {
        Self {
            label: None,
            empty: None,
            frame: GraphFrame::default(),
            direction: None,
            spacing: GraphSpacing::default(),
            routing: GraphRouting::default(),
            widths: (MIN_WIDTH, MAX_WIDTH),
            wrap_width: None,
            wrap_to_canvas: false,
            fit: Fit::default(),
            fill_floor: FILL_FLOOR,
            view_buttons: true,
            view_hints: GraphViewHints::default(),
            extra_buttons: None,
            controls: None,
            double_click: false,
            select: None,
            node_menu: None,
            pane_menu: None,
            select_several: None,
            editing: None,
            toolbar: None,
            over: None,
            empty_action: None,
        }
    }
}

impl GraphOptions {
    /// The way it runs where the app names none.
    pub(crate) fn runs(mut self, direction: GraphDirection) -> Self {
        self.direction = Some(direction);
        self
    }

    pub(crate) fn controls_given(&self) -> Option<&GraphControls> {
        self.controls.as_ref()
    }

    /// The zoom buttons in the canvas's corner with the app's own after them, where there are any,
    /// and the room they take there. They stand in a column, or in a row where the canvas is not
    /// `tall` enough for one.
    pub(crate) fn corner(
        &self,
        controls: &GraphControls,
        empty: bool,
        row: bool,
        tall: f32,
        window: &mut Window,
        cx: &mut App,
    ) -> (Option<Div>, Size<f32>) {
        let draw = self.extra_buttons.as_ref().filter(|_| self.view_buttons);
        let extra = draw.map_or_else(Vec::new, |draw| draw(controls, window, cx));
        if !self.view_buttons || (empty && extra.is_empty()) {
            return (None, Size::default());
        }
        let count = extra.len() + if empty { 0 } else { VIEW_BUTTONS };
        let t = tokens(window, cx);
        let column = corner_room(count, true, &t);
        let row = row || column.height + CORNER_MARGIN > tall;
        let room = if row { corner_room(count, false, &t) } else { column };
        let buttons = GraphViewButtons::new("view", controls)
            .hints(self.view_hints.clone())
            .buttons(extra)
            .hide_when_empty();
        let buttons = if row { buttons } else { buttons.column() };
        let corner = div().absolute().right(px(CORNER_MARGIN)).bottom(px(CORNER_MARGIN));
        (Some(corner.child(buttons)), room)
    }

    /// Its accessible name.
    pub(crate) fn name(&self, cx: &App) -> SharedString {
        self.label.clone().unwrap_or_else(|| word(cx, "graph.label"))
    }

    /// What it says with nothing on it.
    pub(crate) fn empty_said(&self, cx: &App) -> SharedString {
        self.empty.clone().unwrap_or_else(|| word(cx, "graph.empty"))
    }
}

/// The radius edges bend with: a third more than the theme's own corner, so a square theme draws
/// square bends.
pub(crate) fn bend(t: &Tokens) -> f32 {
    f32::from(t.length("radius")) * 4.0 / 3.0
}

/// The layout, the frame and the presses of a graph. They are the same for every graph.
pub trait GraphOptioned: Sized {
    fn options_mut(&mut self) -> &mut GraphOptions;

    /// The accessible name. The default is "Graph".
    fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.options_mut().label = Some(label.into());
        self
    }

    /// The text of an empty canvas.
    fn empty_words(mut self, words: impl Into<SharedString>) -> Self {
        self.options_mut().empty = Some(words.into());
        self
    }

    fn frame(mut self, frame: GraphFrame) -> Self {
        self.options_mut().frame = frame;
        self
    }

    /// The direction of the graph at every width. Without it, the graph runs down on a narrow
    /// canvas and right on others.
    fn direction(mut self, direction: GraphDirection) -> Self {
        self.options_mut().direction = Some(direction);
        self
    }

    fn spacing(mut self, spacing: GraphSpacing) -> Self {
        self.options_mut().spacing = spacing;
        self
    }

    fn routing(mut self, routing: GraphRouting) -> Self {
        self.options_mut().routing = routing;
        self
    }

    /// The minimum and the maximum width of a box, which comes from its words. The defaults are 96
    /// and 280.
    fn node_widths(mut self, least: f32, most: f32) -> Self {
        self.options_mut().widths = (least, most);
        self
    }

    /// The maximum width of the drawing, in its own points. A longer graph that runs right is cut
    /// into rows, one below the other. In a graph that runs down, the wide ranks are cut.
    fn wrap_width(mut self, width: f32) -> Self {
        self.options_mut().wrap_width = Some(width);
        self
    }

    /// Cuts the graph for the room of the canvas, when it then shows larger than in one piece.
    fn wrap_to_canvas(mut self) -> Self {
        self.options_mut().wrap_to_canvas = true;
        self
    }

    /// The minimum zoom of a fit. The default is 0.75. A graph that is too large at this zoom
    /// continues past the far edges.
    fn fit_least(mut self, zoom: f32) -> Self {
        self.options_mut().fit.least = zoom;
        self
    }

    /// Keeps the fit of a narrow canvas at the minimum zoom. By default, it can go down to 0.6 so
    /// that the width fits.
    fn no_narrow_fit(mut self) -> Self {
        self.options_mut().fit.narrow = false;
        self
    }

    /// The minimum zoom for a drawing when only its height does not fit.
    fn tall_fit(mut self, zoom: f32) -> Self {
        self.options_mut().fit.tall = Some(zoom);
        self
    }

    /// The maximum height that a filled frame reserves for its drawing. The default is 360.
    fn fill_floor(mut self, height: f32) -> Self {
        self.options_mut().fill_floor = height;
        self
    }

    /// Controls from the app that zoom and fit the canvas from another place.
    fn controls(mut self, controls: &GraphControls) -> Self {
        self.options_mut().controls = Some(controls.clone());
        self
    }

    /// Hides the canvas's own zoom buttons.
    fn no_view_buttons(mut self) -> Self {
        self.options_mut().view_buttons = false;
        self
    }

    /// Longer words for the tooltips of the zoom buttons.
    fn view_hints(mut self, hints: GraphViewHints) -> Self {
        self.options_mut().view_hints = hints;
        self
    }

    /// The app's own buttons after the zoom buttons, in the same group. They stay while the canvas
    /// is empty.
    fn extra_buttons<I: IntoIterator<Item = GraphControlButton>>(
        mut self,
        draw: impl Fn(&GraphControls, &mut Window, &mut App) -> I + 'static,
    ) -> Self {
        let draw: Buttons = Rc::new(move |controls, window, cx| draw(controls, window, cx).into_iter().collect());
        self.options_mut().extra_buttons = Some(draw);
        self
    }

    /// Makes a double click zoom in one step at the pointer.
    fn zoom_on_double_click(mut self) -> Self {
        self.options_mut().double_click = true;
        self
    }

    /// Called with the node that the user presses, or with `None` for the background.
    fn on_select(mut self, select: impl Fn(&Option<SharedString>, &mut Window, &mut App) + 'static) -> Self {
        self.options_mut().select = Some(Rc::new(select));
        self
    }

    /// Called with all chosen nodes when the choice changes. With this handler, the user can choose
    /// more than one node. Shift with a drag on the background draws a box around them. A press
    /// with Shift, Command or Control adds one node or removes it.
    fn on_selected_change(mut self, select: impl Fn(&[SharedString], &mut Window, &mut App) + 'static) -> Self {
        self.options_mut().select_several = Some(Rc::new(select));
        self
    }

    /// Makes the canvas an editor: ports to connect, boxes to drag, and Delete to remove.
    fn editing(mut self, editing: GraphEditing) -> Self {
        self.options_mut().editing = Some(editing);
        self
    }

    /// A bar on top of the canvas at its top corner, such as a [`crate::GraphToolbar`]. A fit keeps
    /// its room free.
    fn toolbar<E: IntoElement>(mut self, draw: impl Fn(&GraphControls, &mut Window, &mut App) -> E + 'static) -> Self {
        self.options_mut().toolbar = Some(over(draw));
        self
    }

    /// The content on top of the drawing, such as a [`crate::GraphOverlay`] or a
    /// [`crate::GraphNotice`]. It gets its own keys, so Delete in it removes no node. Each element
    /// fills the canvas and sets its own position in it.
    fn over<I: IntoIterator<Item = AnyElement>>(
        mut self,
        draw: impl Fn(&GraphControls, &mut Window, &mut App) -> I + 'static,
    ) -> Self {
        let draw: AllOver = Rc::new(move |controls, window, cx| draw(controls, window, cx).into_iter().collect());
        self.options_mut().over = Some(draw);
        self
    }

    /// The content below the words of an empty canvas, such as a button that adds the first step.
    fn empty_action<E: IntoElement>(
        mut self,
        draw: impl Fn(&GraphControls, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.options_mut().empty_action = Some(over(draw));
        self
    }

    /// The menu of a node, for a press with the right button, or for Shift and F10 while it has the
    /// focus. The canvas asks for the rows when it opens the menu. Without rows, there is no menu.
    /// The point is in the graph's own points.
    fn node_menu(
        mut self,
        menu: impl Fn(&SharedString, Point<f32>, &mut Window, &mut App) -> Vec<MenuItem> + 'static,
    ) -> Self {
        self.options_mut().node_menu = Some(Rc::new(menu));
        self
    }

    /// The menu of the background, in the same way.
    fn pane_menu(mut self, menu: impl Fn(Point<f32>, &mut Window, &mut App) -> Vec<MenuItem> + 'static) -> Self {
        self.options_mut().pane_menu = Some(Rc::new(menu));
        self
    }
}

fn over<E: IntoElement>(draw: impl Fn(&GraphControls, &mut Window, &mut App) -> E + 'static) -> Over {
    Rc::new(move |controls, window, cx| draw(controls, window, cx).into_any_element())
}

/// Any nodes and edges on a canvas, for an app with its own kind of graph. For the usual kinds, use
/// [`crate::PipelineGraph`] and [`crate::RunGraph`].
#[derive(Clone, IntoElement)]
pub struct GraphCanvas {
    id: ElementId,
    nodes: Rc<[GraphNode]>,
    links: Rc<[GraphLink]>,
    selected: Rc<[SharedString]>,
    positions: HashMap<SharedString, Point<f32>>,
    pulse: f32,
    options: GraphOptions,
}

impl GraphOptioned for GraphCanvas {
    fn options_mut(&mut self) -> &mut GraphOptions {
        &mut self.options
    }
}

impl GraphCanvas {
    pub fn new(
        id: impl Into<ElementId>,
        nodes: impl IntoIterator<Item = GraphNode>,
        links: impl IntoIterator<Item = GraphLink>,
    ) -> Self {
        Self {
            id: id.into(),
            nodes: nodes.into_iter().collect(),
            links: links.into_iter().collect(),
            selected: Rc::default(),
            positions: HashMap::new(),
            pulse: 1.0,
            options: GraphOptions::default(),
        }
    }

    pub fn selected(mut self, codes: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.selected = codes.into_iter().map(Into::into).collect();
        self
    }

    /// The new positions of moved nodes, by code, in place of those from the layout. A position
    /// that is not a number, or is ten million points away, is ignored.
    pub fn positions(mut self, positions: impl IntoIterator<Item = (impl Into<SharedString>, Point<f32>)>) -> Self {
        let near = |at: &Point<f32>| at.x.abs() <= FARTHEST && at.y.abs() <= FARTHEST;
        let positions = positions.into_iter().filter(|(_, at)| near(at));
        self.positions = positions.map(|(code, at)| (code.into(), at)).collect();
        self
    }

    /// How far a handover's pulse has settled, from 0 to 1.
    pub(crate) fn pulse(mut self, share: f32) -> Self {
        self.pulse = share;
        self
    }

    pub(crate) fn options(mut self, options: GraphOptions) -> Self {
        self.options = options;
        self
    }
}

/// The nodes and edges as they stand, in the graph's own points.
struct Laid {
    nodes: Vec<Bounds<f32>>,
    /// Each link with its ends, its line and where its label stands.
    links: Vec<(usize, Vec<Point<f32>>, Point<f32>)>,
    bounds: Bounds<f32>,
}

/// A canvas and what its drawing needs that is the same at every size.
struct Drawing {
    graph: GraphCanvas,
    state: Entity<CanvasState>,
    sizes: Rc<[Size<f32>]>,
    /// The links whose two ends are both on the canvas, by index, and those ends.
    ends: Rc<[(usize, usize)]>,
    known: Vec<usize>,
    /// The largest label on an edge, which the ranks make room for between them.
    labels: Size<f32>,
    bend: f32,
}

impl Drawing {
    fn direction(&self, width: f32) -> GraphDirection {
        self.graph.options.direction.unwrap_or(fit_direction(width))
    }

    /// Laid out for a canvas of this size, of no height where it is as tall as its drawing.
    fn laid(&self, canvas: Size<f32>, cx: &App) -> Laid {
        let direction = self.direction(canvas.width);
        let options = &self.graph.options;
        let wrap = Wrap {
            width: options.wrap_width,
            room: options
                .wrap_to_canvas
                .then(|| options.fit.room(canvas, options.frame == GraphFrame::Fitted)),
        };
        let mut spacing = options.spacing;
        spacing.rank += match direction {
            GraphDirection::Right => self.labels.width,
            GraphDirection::Down => self.labels.height,
        };
        let state = self.state.read(cx);
        let placed = state.placed(&self.sizes, &self.ends, direction, spacing, wrap);
        let carried: HashMap<_, _> = self.state.read(cx).carried().into_iter().collect();
        let moved = |nth: usize| {
            let code = &self.graph.nodes[nth].code;
            carried.get(code).or_else(|| self.graph.positions.get(code))
        };
        let nodes: Vec<_> = placed
            .nodes
            .iter()
            .enumerate()
            .map(|(nth, node)| moved(nth).map_or(*node, |at| Bounds::new(*at, node.size)))
            .collect();
        let links: Vec<_> = self
            .ends
            .iter()
            .zip(&placed.edges)
            .zip(&self.known)
            .map(|((&(from, to), route), &link)| {
                if from == to {
                    let (line, label) = loop_of(&nodes[from], direction);
                    return (link, line, label);
                }
                let line = if moved(from).is_some() || moved(to).is_some() {
                    let route = rough_route(&nodes[from], &nodes[to], direction);
                    line_of(&route, options.routing, direction, self.bend)
                } else {
                    line_of(route, options.routing, direction, self.bend)
                };
                let label = midpoint(&line);
                (link, line, label)
            })
            .collect();
        let bounds = around(&nodes, links.iter().flat_map(|(_, line, _)| line));
        Laid { nodes, links, bounds }
    }

    /// How tall a frame its drawing asks for at a width.
    fn height(&self, width: f32, cx: &App) -> f32 {
        if self.graph.nodes.is_empty() {
            return FITTED_MIN_HEIGHT;
        }
        let laid = self.laid(Size { width, height: 0.0 }, cx);
        self.graph.options.fit.height(laid.bounds.size, width)
    }

    fn draw(&self, size: Size<Pixels>, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        let t = tokens(window, cx);
        let size = size.map(f32::from);
        let Self { graph, state, .. } = self;
        let options = &graph.options;
        let (stage, fitted) = (options.frame == GraphFrame::Stage, options.frame == GraphFrame::Fitted);
        let laid = self.laid(size, cx);
        let now = cx.background_executor().now();
        let still = cx.reduce_motion();

        let chosen = |code: &SharedString| graph.selected.contains(code);
        let editable = options.editing.is_some();
        let top = if options.toolbar.is_some() { TOOLBAR_ROOM } else { 0.0 };
        let (empty, controls) = (graph.nodes.is_empty(), GraphControls(state.clone()));
        let (corner, held) = options.corner(&controls, empty, fitted, size.height, window, cx);
        // a marker is no node to press, choose or move
        let boxes = graph.nodes.iter().zip(&laid.nodes).filter(|(node, _)| !node.marks());
        let boxes: Vec<_> = boxes.map(|(node, at)| (node.code.clone(), *at)).collect();
        let way = Way {
            direction: self.direction(size.width),
            spacing: options.spacing,
            routing: options.routing,
            wrap_width: options.wrap_width,
            wrap_to_canvas: options.wrap_to_canvas,
        };
        let (view, gliding, flow) = state.update(cx, |state, _| {
            // a layout chosen anew fits again, even one the reader had moved
            if state.way != Some(way) {
                (state.way, state.moved) = (Some(way), false);
            }
            if !state.moved {
                state.view = options
                    .fit
                    .view_clear(size, laid.bounds, top, fitted, &laid.nodes, held);
            } else if state.canvas != size
                && let Some((_, node)) = boxes.iter().find(|(code, _)| chosen(code))
                && !state.view.shows(node, size)
            {
                state.view = state.view.centered(node, size);
            }
            state.canvas = size;
            state.stand(boxes);
            state.direction = way.direction;
            state.edges = if editable { self.drawn(&laid) } else { Vec::new() };
            // an edge or a node taken away is no longer chosen or pointed at
            let CanvasState {
                edges,
                edge,
                edge_under,
                ..
            } = state;
            for held in [edge, edge_under] {
                held.take_if(|held| !edges.iter().any(|drawn| drawn.edge == *held));
            }
            let since = now.duration_since(state.began).as_millis() % FLOW.as_millis();
            let (view, gliding) = state.drawn(now);
            (view, gliding, since as f32 / FLOW.as_millis() as f32)
        });

        // what lies off the canvas is not drawn
        let shown = Bounds::from_corners(
            view.in_graph(point(0.0, 0.0)),
            view.in_graph(point(size.width, size.height)),
        );
        let shown = shown.dilate(SEEN_PAST / view.zoom);
        let edge = state.read(cx).edge.as_ref().map(|edge| edge.nth);
        let mut moves = gliding;
        let strokes: Vec<Stroke> = laid
            .links
            .iter()
            .filter(|(_, line, _)| around(&[], line.iter()).intersects(&shown))
            .map(|(nth, line, _)| {
                let mut link = graph.links[*nth].clone();
                link.motion = match link.motion {
                    Some(EdgeMotion::Flowing) if still => Some(EdgeMotion::Lit),
                    Some(EdgeMotion::Pulse) if still => None,
                    motion => motion,
                };
                moves |= link.motion == Some(EdgeMotion::Flowing)
                    || (link.motion == Some(EdgeMotion::Pulse) && graph.pulse < 1.0);
                let tint = link.tint.as_ref().map(|status| status_look(status, cx).color.color(&t));
                Stroke::of(&link, line.clone(), tint, edge == Some(*nth), graph.pulse, &t)
            })
            .collect();
        if moves {
            window.request_animation_frame();
        }

        // an editor's edges come after the step they leave, for the keyboard
        let mut leaving: HashMap<&SharedString, Vec<(GraphEdgeRef, Point<f32>)>> = HashMap::new();
        for (edge, (nth, _, middle)) in self.edges(&laid).zip(&laid.links).filter(|_| editable) {
            leaving
                .entry(&graph.links[*nth].source)
                .or_default()
                .push((edge, *middle));
        }
        let mut stops = Vec::new();
        let mut nodes = Vec::new();
        for (node, at) in graph.nodes.iter().zip(&laid.nodes) {
            nodes.push(self.node(node, at, at.intersects(&shown), &view, &t, window, cx));
            let mut joined = HashSet::new();
            for (edge, middle) in leaving.remove(&node.code).into_iter().flatten() {
                // of two edges between the same steps the first takes the focus
                if joined.insert(edge.target.clone()) {
                    let (el, stop) = self.edge_stop(edge, middle, &view, &t, window, cx);
                    nodes.push(el);
                    stops.push(stop);
                }
            }
        }
        let labels: Vec<_> = laid
            .links
            .iter()
            .filter(|(_, _, at)| shown.contains(at))
            .filter_map(|(nth, _, at)| Some((graph.links[*nth].label.clone()?, view.on_canvas(*at))))
            .map(|(words, at)| label(words, at, view.zoom, f32::INFINITY, &t, window))
            .collect();
        let heads: Vec<_> = graph
            .nodes
            .iter()
            .filter(|node| !node.marks() && (editable || options.node_menu.is_some()))
            .map(|node| (node.code.clone(), focus(node_id(&node.code), window, cx).handle))
            .collect();
        let aimed = heads.iter().find(|(_, head)| head.is_focused(window));
        let aimed = aimed.map(|(code, _)| code.clone());
        let mut above = Vec::new();
        if let Some(editing) = &options.editing {
            above.extend(handles(state, editing, &graph.selected, &view, &t, window, cx));
            above.extend(connecting(state, editing, aimed.as_ref(), &view, &t, cx));
            above.extend(
                editing
                    .items
                    .then(|| drop_target(state, editing, &t).into_any_element()),
            );
        }
        above.extend(band(state, &t, cx).map(IntoElement::into_any_element));
        let name = options.name(cx);
        let menu = self.menu(window, cx);
        let over = options.over.as_ref().map(|draw| draw(&controls, window, cx));
        let mut held = |draw: &Option<Over>| draw.as_ref().map(|draw| draw(&controls, window, cx));
        let toolbar = held(&options.toolbar);
        let action = held(&options.empty_action).filter(|_| empty);
        let ground = Ground {
            state: state.clone(),
            view,
            strokes,
            flow,
            dots: stage.then(|| t.color("panel-dot")),
            options: options.clone(),
            menu: popover_state((graph.id.clone(), "menu"), window, cx),
            chosen: graph.selected.clone(),
            drags: options.editing.as_ref().is_some_and(|editing| editing.moves),
            lights: false,
        };
        let ground_focus = state.read(cx).focus.clone();
        stops.extend(heads.iter().map(|(code, head)| (node_id(code), head.clone())));
        // one that goes while it has the focus leaves it to the canvas, whose keys still answer
        let had = state.read(cx).head.clone();
        let gone = had.filter(|(id, _)| !stops.iter().any(|(known, _)| known == id));
        if editable && gone.is_some_and(|(_, head)| head.is_focused(window)) {
            window.focus(&ground_focus, cx);
        }
        let head = stops.into_iter().find(|(_, head)| head.is_focused(window));
        state.update(cx, |state, _| state.head = head);
        let keys = Rc::new(Keys {
            state: state.clone(),
            options: options.clone(),
            menu: ground.menu.clone(),
            nodes: heads,
            chosen: graph.selected.clone(),
        });
        let linking = keys.clone();
        let stage_keys = div()
            .size_full()
            .when(editable, |el| el.track_focus(&ground_focus))
            // while a connection is drawn its keys go before the node's own
            .capture_key_down(move |event, window, cx| linking.link(event, window, cx))
            .on_key_down(move |event, window, cx| keys.press(event, window, cx))
            .child(ground.paint())
            .children(nodes)
            .children(labels)
            .children(above);
        div()
            .id(graph.id.clone())
            .role(Role::Group)
            .aria_label(name)
            .relative()
            .size_full()
            .overflow_hidden()
            .when(stage, |el| el.corner(&t, "surface").bg(t.color("canvas")))
            .child(stage_keys)
            .when(empty, |el| {
                let words = options.empty_said(cx);
                let words = div()
                    .text_role(&t, TextRole::Sm)
                    .text_color(t.color("muted-foreground"))
                    .child(words);
                let middle = col().absolute().inset_0().items_center().justify_center().gap(px(12.0));
                el.child(middle.px(px(24.0)).child(words).children(action))
            })
            .children(corner)
            .children(over.into_iter().flatten())
            .when_some(toolbar, |el, toolbar| {
                let corner = div().absolute().left(px(TOOLBAR_MARGIN)).top(px(TOOLBAR_MARGIN));
                el.child(corner.max_w_full().occlude().child(toolbar))
            })
            .children(menu)
    }

    /// What an editor's events call each edge laid out.
    fn edges(&self, laid: &Laid) -> impl Iterator<Item = GraphEdgeRef> {
        laid.links.iter().map(|(nth, ..)| {
            let link = &self.graph.links[*nth];
            GraphEdgeRef {
                nth: *nth,
                source: link.source.clone(),
                target: link.target.clone(),
            }
        })
    }

    /// The edges for an editor's pointer.
    fn drawn(&self, laid: &Laid) -> Vec<DrawnEdge> {
        let edges = self.edges(laid).zip(&laid.links).map(|(edge, (nth, line, middle))| {
            let link = &self.graph.links[*nth];
            DrawnEdge {
                edge,
                line: line.clone(),
                middle: *middle,
                bare: link.label.is_none() && link.source != link.target,
            }
        });
        edges.collect()
    }

    /// What the keyboard comes to an editor's edge by, at its middle: Enter chooses the edge, and
    /// Delete then removes it.
    fn edge_stop(
        &self,
        edge: GraphEdgeRef,
        middle: Point<f32>,
        view: &GraphView,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> (AnyElement, (ElementId, FocusHandle)) {
        let name = SharedString::from(format!("{} \u{2192} {}", edge.source, edge.target));
        let id = ElementId::from((ElementId::from("edge"), name.clone()));
        let (el, focus) = pressable(id.clone(), name, window, cx);
        if focus.visible {
            let at = Bounds::new(middle, Size::default());
            self.state.update(cx, |state, cx| {
                if state.reach(&id, &at) {
                    cx.notify();
                }
            });
        }
        let at = view.on_canvas(middle);
        let state = self.state.clone();
        let el = el
            .aria_description(word(cx, "graph.select"))
            .aria_selected(state.read(cx).edge.as_ref() == Some(&edge))
            .absolute()
            .left(px(at.x - EDGE_STOP / 2.0))
            .top(px(at.y - EDGE_STOP / 2.0))
            .size(px(EDGE_STOP))
            .on_click(move |event, _, cx| {
                // the ground hears the pointer
                if event.is_keyboard() {
                    state.update(cx, |state, cx| {
                        state.edge = Some(edge.clone());
                        cx.notify();
                    });
                }
            })
            .when(focus.visible, |el| {
                el.child(ring(focus_outline(t), px(EDGE_STOP / 2.0), px(0.0)))
            });
        (el.into_any_element(), (id, focus.handle))
    }

    /// A node's box; one off the canvas is only a place for the keyboard to come to.
    #[allow(clippy::too_many_arguments)]
    fn node(
        &self,
        node: &GraphNode,
        at: &Bounds<f32>,
        seen: bool,
        view: &GraphView,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        if node.marks() {
            let at = Bounds::new(view.on_canvas(at.origin), at.size * view.zoom);
            return node.draw_mark(at, view.zoom, t).into_any_element();
        }
        let code = node.code.clone();
        let id = node_id(&code);
        let (el, focus) = pressable(id.clone(), node.spoken(cx), window, cx);
        if focus.visible {
            // the keyboard's own way to a node off the canvas
            self.state.update(cx, |state, cx| {
                if state.reach(&id, at) {
                    cx.notify();
                }
            });
        }
        let look = NodeLook {
            size: at.size,
            zoom: view.zoom,
            chosen: self.graph.selected.contains(&code),
            focused: focus.visible,
            cut: at.size.width >= self.graph.options.widths.1,
        };
        let corner = view.on_canvas(at.origin);
        let (state, options, chosen) = (
            self.state.clone(),
            self.graph.options.clone(),
            self.graph.selected.clone(),
        );
        let takes = options.selects();
        let el = el
            .map(|el| match takes {
                true => el.aria_description(word(cx, "graph.select")).aria_selected(look.chosen),
                false => el.role(Role::Group).cursor_default(),
            })
            .absolute()
            .left(px(corner.x))
            .top(px(corner.y))
            .w(px(at.size.width * view.zoom))
            .h(px(at.size.height * view.zoom))
            .when(takes, |el| {
                el.on_click(move |event, window, cx| {
                    let held = state.read(cx);
                    let on_port = matches!(&held.last, Some(Grip::Port { .. }));
                    if !event.is_keyboard() && (held.dragged || on_port) {
                        return;
                    }
                    state.update(cx, |state, _| state.edge = None);
                    options.choose(Some(&code), adds(&event.modifiers()), &chosen, window, cx);
                })
            });
        if !seen {
            return el.into_any_element();
        }
        node.draw(id, el, &look, t, window, cx)
    }

    /// The menu open at a right press, where one is.
    fn menu(&self, window: &mut Window, cx: &mut App) -> Option<impl IntoElement + use<>> {
        let id = ElementId::from((self.graph.id.clone(), "menu"));
        let handle = popover_state(id.clone(), window, cx);
        let (at, items) = self.state.read(cx).menu.clone().filter(|_| handle.is_open(cx))?;
        let menu = Menu::new(id, items).min_width(px(192.0)).held_by(&handle);
        Some(anchored().position(at).child(menu))
    }
}

/// What the keys do on a canvas, while it or a node on it has the focus.
struct Keys {
    state: Entity<CanvasState>,
    options: GraphOptions,
    menu: PopoverHandle,
    /// What each node has the focus by.
    nodes: Vec<(SharedString, FocusHandle)>,
    chosen: Rc<[SharedString]>,
}

impl Keys {
    fn press(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        let held = event.keystroke.modifiers;
        let heard = match event.keystroke.key.as_str() {
            "f10" if held.shift => self.open_menu(window, cx),
            "c" if !held.modified() => self.start_link(window, cx),
            "delete" | "backspace" if !held.modified() => self.remove(window, cx),
            "escape" => self.let_go(cx),
            key if !(held.platform || held.control || held.alt) => {
                let far = if held.shift { NUDGE_FAR } else { NUDGE };
                match key {
                    "left" => self.nudge(point(-far, 0.0), window, cx),
                    "right" => self.nudge(point(far, 0.0), window, cx),
                    "up" => self.nudge(point(0.0, -far), window, cx),
                    "down" => self.nudge(point(0.0, far), window, cx),
                    _ => false,
                }
            }
            _ => false,
        };
        if heard {
            cx.stop_propagation();
        }
    }

    /// The node the keyboard is on.
    fn on(&self, window: &Window) -> Option<&SharedString> {
        let on = self.nodes.iter().find(|(_, focus)| focus.is_focused(window));
        on.map(|(code, _)| code)
    }

    fn start_link(&self, window: &mut Window, cx: &mut App) -> bool {
        let Some(from) = self.on(window).filter(|_| self.options.editing.is_some()).cloned() else {
            return false;
        };
        self.state.update(cx, |state, cx| {
            state.linking = Some(from);
            cx.notify();
        });
        true
    }

    /// The keys of a connection being drawn: the arrows go to the next node that way, as Tab goes to
    /// the next in order, Enter connects to it and Escape goes back to where it began.
    fn link(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        let state = self.state.read(cx);
        let Some((from, editing)) = state.linking.clone().zip(self.options.editing.as_ref()) else {
            return;
        };
        let on = self.on(window).cloned();
        let key = event.keystroke.key.as_str();
        let way = match key {
            "left" => point(-1.0, 0.0),
            "right" => point(1.0, 0.0),
            "up" => point(0.0, -1.0),
            "down" => point(0.0, 1.0),
            "enter" | "space" | "escape" => point(0.0, 0.0),
            _ => return,
        };
        // off the nodes, as on a button of the canvas, the keys are what has the focus's own
        let Some(on) = on else { return };
        let go = |to: &SharedString, window: &mut Window, cx: &mut App| {
            if let Some((_, focus)) = self.nodes.iter().find(|(code, _)| code == to) {
                window.focus(focus, cx);
            }
        };
        if way != point(0.0, 0.0) {
            let here = state.nodes.iter().find(|(code, _)| *code == on);
            let others = state.nodes.iter().filter(|(code, _)| *code != on);
            let places = others.map(|(code, node)| (code.clone(), node.center()));
            let to = here.and_then(|(_, here)| nearest_toward(here.center(), way, places));
            cx.stop_propagation();
            if let Some(to) = to {
                go(&to, window, cx);
            }
            return;
        }
        let asked = editing.joined(&from, true, &on).filter(|_| key != "escape");
        cx.stop_propagation();
        if key != "escape" && asked.is_none() {
            return;
        }
        self.state.update(cx, |state, cx| {
            state.linking = None;
            cx.notify();
        });
        match asked {
            Some(asked) => (editing.tell)(&asked, window, cx),
            None => go(&from, window, cx),
        }
    }

    /// The menu of the node the keyboard is on.
    fn open_menu(&self, window: &mut Window, cx: &mut App) -> bool {
        let on = self.on(window);
        let state = self.state.read(cx);
        let Some((code, node)) = state.nodes.iter().find(|(code, _)| on == Some(code)) else {
            return false;
        };
        let (code, at) = (code.clone(), state.in_window(state.view.on_canvas(node.center())));
        self.options
            .open_menu(&self.state, &self.menu, Some(&code), at, window, cx)
    }

    fn remove(&self, window: &mut Window, cx: &mut App) -> bool {
        let Some(editing) = &self.options.editing else {
            return false;
        };
        let edge = self.state.update(cx, |state, _| state.edge.take());
        let nodes = self.chosen.to_vec();
        // an edge goes with the node at either end
        let edge = edge.filter(|edge| !nodes.contains(&edge.source) && !nodes.contains(&edge.target));
        let asked = (!nodes.is_empty()).then_some(GraphEvent::Remove(nodes));
        let asked: Vec<_> = asked.into_iter().chain(edge.map(GraphEvent::Disconnect)).collect();
        for event in &asked {
            (editing.tell)(event, window, cx);
        }
        !asked.is_empty()
    }

    fn let_go(&self, cx: &mut App) -> bool {
        self.state.update(cx, |state, cx| {
            let held = state.press.take().is_some() | state.edge.take().is_some();
            if held {
                cx.notify();
            }
            held
        })
    }

    fn nudge(&self, by: Point<f32>, window: &mut Window, cx: &mut App) -> bool {
        let Some(editing) = self.options.editing.as_ref().filter(|editing| editing.moves) else {
            return false;
        };
        let state = self.state.read(cx);
        let chosen = state.nodes.iter().filter(|(code, _)| self.chosen.contains(code));
        let moved: Vec<_> = chosen.map(|(code, node)| (code.clone(), node.origin + by)).collect();
        if moved.is_empty() {
            return false;
        }
        // the drawing keeps its place, or a fit would take the move back
        self.state.update(cx, |state, _| state.moved = true);
        (editing.tell)(&GraphEvent::Move(moved), window, cx);
        true
    }
}

/// An edge's words on a chip, centered at a point of the canvas.
pub(crate) fn label(words: SharedString, at: Point<f32>, zoom: f32, most: f32, t: &Tokens, window: &Window) -> Div {
    let words = one_line(&words);
    let whole = Face::SmallMono.width(&words, t, window) + LABEL_PAD;
    let width = whole.min(most) * zoom;
    let height = LABEL_HEIGHT * zoom;
    let chip = div()
        .absolute()
        .left(px(at.x - width / 2.0))
        .top(px(at.y - height / 2.0))
        .w(px(width))
        .h(px(height))
        .flex()
        .items_center()
        .justify_center()
        .whitespace_nowrap()
        .border(px(zoom))
        .border_color(t.color("border"))
        .rounded(t.radius("chip") * zoom)
        .bg(t.color("card"))
        .text_color(t.color("muted-foreground"));
    let words = div().when(whole > most, |el| el.min_w_0().truncate()).child(words);
    let pad = if whole > most { LABEL_PAD / 2.0 * zoom } else { 0.0 };
    Face::SmallMono.on(chip, t, zoom).px(px(pad)).child(words)
}

impl RenderOnce for GraphCanvas {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let state = match &self.options.controls {
            Some(controls) => controls.0.clone(),
            None => window.use_keyed_state((self.id.clone(), "canvas"), cx, |_, cx| CanvasState::new(cx)),
        };
        state.read(cx).widths.borrow_mut().look(&t);
        let measure = |words: &SharedString, face: Face| state.read(cx).widths.borrow_mut().of(words, face, &t, window);
        let sizes = self.nodes.iter().map(|node| node.size(self.options.widths, &measure));
        let sizes: Rc<[_]> = sizes.collect();
        let index: HashMap<_, _> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(nth, node)| (&node.code, nth))
            .collect();
        let ends = |link: &GraphLink| Some((*index.get(&link.source)?, *index.get(&link.target)?));
        let known = self.links.iter().enumerate();
        let (known, ends): (Vec<_>, Vec<_>) = known.filter_map(|(nth, link)| Some((nth, ends(link)?))).unzip();
        let wide = self.links.iter().filter_map(|link| link.label.as_ref());
        let wide = wide
            .map(|words| measure(words, Face::SmallMono) + LABEL_PAD)
            .fold(0.0, f32::max);
        let labels = gpui::size(wide, if wide > 0.0 { LABEL_HEIGHT } else { 0.0 });
        let (frame, buttons) = (self.options.frame, self.options.view_buttons && !self.nodes.is_empty());
        let floor = self.options.fill_floor;
        let id = self.id.clone();
        let drawing = Rc::new(Drawing {
            graph: self,
            state,
            sizes,
            ends: ends.into(),
            known,
            labels,
            bend: bend(&t),
        });
        let drawn = drawing.clone();
        let draw = move |size, window: &mut Window, cx: &mut App| drawn.draw(size, window, cx);
        match frame {
            GraphFrame::Stage => container_query(draw).into_any_element(),
            GraphFrame::Fitted => {
                let row = if buttons { corner_room(1, false, &t).height } else { 0.0 };
                let height = move |width: Pixels, cx: &App| px(drawing.height(f32::from(width), cx) + row);
                fitted(height, draw).into_any_element()
            }
            GraphFrame::Filled => {
                let (width, ruler) = own_width((id, "width"), window, cx);
                let least = width.map_or(0.0, |width| drawing.height(f32::from(width), cx).min(floor));
                let frame = div().relative().size_full().min_h(px(least));
                frame.child(ruler).child(container_query(draw)).into_any_element()
            }
        }
    }
}
