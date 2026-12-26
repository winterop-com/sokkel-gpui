//! A network of things and the links between them, without a direction. Each thing is a dot. The
//! layout is done one time by stress, or live by forces.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, Div, ElementId, Entity, Point, Role, SharedString, Size, Stateful, Task, Window,
    container_query, div, point, prelude::*, px, size,
};
use sokkel_gpui::parts::pressable;
use sokkel_gpui::{
    KindColor, Outline, PaintExt, TextExt, TextRole, Tokens, focus_outline, kind_of, mix_oklab, one_line,
    popover_state, ring, tokens, word,
};

use crate::canvas::{GraphOptioned, GraphOptions, label};
use crate::controls::{CanvasState, GraphControls};
use crate::edge::Stroke;
use crate::force::{CHANGED_HEAT, DRAG_HEAT, FORCE_MOST_TICKS, FORCE_WARM_TICKS, ForceBody, ForceSimulation};
use crate::ground::Ground;
use crate::layout::around;
use crate::node::Face;
use crate::stress::{self, Room};
use crate::view::{Fit, GraphView};

/// The width a name may take under its dot, the height of its line, and the gap between.
const NAME_WIDTH: f32 = 120.0;
const NAME_LINE: f32 = 15.0;
const NAME_GAP: f32 = 4.0;
/// How far a fit zooms out, so a network is seen whole; its names are small marks anyway.
const FIT_LEAST: f32 = 0.35;
/// The room a dot keeps the others from its middle beyond its own, for the name under it.
const NAME_ROOM: f64 = 38.0;
const NAME_LETTER: f64 = 6.5;
/// The most nodes whose ticks run while a frame is drawn; the rest of a larger network's frame
/// cannot wait for them.
const AT_ONCE: usize = 60;
/// How far past the canvas a node is still drawn.
const SEEN_PAST: f32 = 48.0;
/// What is left of a node and of a link the pointer's node does not touch, and of a faint dot.
const DIM: f32 = 0.25;
const DIM_LINK: f32 = 0.15;
const FAINT: f32 = 0.5;
/// How far an arrow's tip stops from its dot, and the widest a link's words are written.
const ARROW_GAP: f32 = 2.0;
const LABEL_MOST: f32 = 128.0;

/// A dot's size by how many links it has: more links, a larger dot.
fn dot_size(links: usize) -> f32 {
    (8.0 + ((links as f32).sqrt() * 4.0).min(14.0)).round()
}

/// One thing in a network: a note, a person, a service.
#[derive(Clone, Debug, PartialEq)]
pub struct NetworkNode {
    id: SharedString,
    label: SharedString,
    group: Option<SharedString>,
    color: Option<KindColor>,
    faint: bool,
}

impl NetworkNode {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            group: None,
            color: None,
            faint: false,
        }
    }

    /// The group of the thing, such as its folder. It sets the color.
    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// The color of the thing, in place of the color of its group.
    pub fn color(mut self, color: KindColor) -> Self {
        self.color = Some(color);
        self
    }

    /// Makes the thing fainter, for example a linked note that does not exist yet.
    pub fn faint(mut self) -> Self {
        self.faint = true;
        self
    }

    fn fill(&self, t: &Tokens) -> gpui::Hsla {
        let kind = self.color.or_else(|| self.group.as_deref().map(kind_of));
        kind.map_or_else(|| t.color("muted-foreground"), |kind| kind.fill(t))
    }
}

/// A link between two nodes, by their ids. It has no direction unless it is directed. A pair of ids
/// is a plain link.
#[derive(Clone, Debug, PartialEq)]
pub struct NetworkLink {
    source: SharedString,
    target: SharedString,
    label: Option<SharedString>,
    directed: bool,
    dashed: bool,
}

impl NetworkLink {
    pub fn new(source: impl Into<SharedString>, target: impl Into<SharedString>) -> Self {
        Self {
            source: source.into(),
            target: target.into(),
            label: None,
            directed: false,
            dashed: false,
        }
    }

    /// The text at the middle of the link, such as the relation between the two nodes.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Adds an arrowhead at the target.
    pub fn directed(mut self) -> Self {
        self.directed = true;
        self
    }

    /// Makes the line dashed, for example for a link that is only a guess.
    pub fn dashed(mut self) -> Self {
        self.dashed = true;
        self
    }
}

impl<A: Into<SharedString>, B: Into<SharedString>> From<(A, B)> for NetworkLink {
    fn from((source, target): (A, B)) -> Self {
        Self::new(source, target)
    }
}

/// The layout of a network.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NetworkLayout {
    /// One time, by stress. Linked things are near each other, and the others are farther away.
    /// Each separate part has its own layout, and the nodes without a link are in a row below them.
    #[default]
    Stress,
    /// Live, by forces. The network moves until it is stable. The user can drag a dot, and the
    /// others make room.
    Force,
}

/// The nodes and links that decide where things go.
struct Net {
    layout: NetworkLayout,
    nodes: Vec<NetworkNode>,
    /// The links between two nodes drawn, never a node to itself, and what is drawn of each.
    links: Vec<(usize, usize)>,
    drawn: Vec<NetworkLink>,
    dots: Vec<f32>,
}

impl Net {
    fn new(layout: NetworkLayout, nodes: Vec<NetworkNode>, links: Vec<NetworkLink>) -> Self {
        let mut index: HashMap<&SharedString, usize> = HashMap::with_capacity(nodes.len());
        for (nth, node) in nodes.iter().enumerate() {
            index.entry(&node.id).or_insert(nth);
        }
        let ends = links.into_iter().filter_map(|link| {
            let ends = (*index.get(&link.source)?, *index.get(&link.target)?);
            (ends.0 != ends.1).then_some((ends, link))
        });
        let (links, drawn): (Vec<_>, Vec<_>) = ends.unzip();
        let mut count = vec![0; nodes.len()];
        for (a, b) in &links {
            count[*a] += 1;
            count[*b] += 1;
        }
        let dots = count.into_iter().map(dot_size).collect();
        Self {
            layout,
            nodes,
            links,
            drawn,
            dots,
        }
    }

    /// What the placement is a function of.
    fn signature(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.nodes.iter().for_each(|node| node.id.hash(&mut hasher));
        self.links.hash(&mut hasher);
        (self.layout, self.labeled()).hash(&mut hasher);
        hasher.finish()
    }

    /// Whether a link has words, which the links are longer for.
    fn labeled(&self) -> bool {
        self.drawn.iter().any(|link| link.label.is_some())
    }

    /// The places by stress, worked out where it is called.
    fn stressed(&self) -> impl FnOnce() -> Vec<Spot> + Send + 'static {
        let rooms: Vec<Room> = self
            .dots
            .iter()
            .map(|dot| Room {
                half: f64::from(NAME_WIDTH) / 2.0,
                above: f64::from(*dot) / 2.0,
                below: f64::from(dot / 2.0 + NAME_GAP + NAME_LINE),
            })
            .collect();
        let (links, labeled) = (self.links.clone(), self.labeled());
        move || {
            let length = if labeled { stress::LABELED_LINK } else { stress::LINK };
            stress::place(&rooms, &links, length)
        }
    }

    /// A simulation for the network as it is now, from where the nodes it had stood, and the ticks
    /// to run at once: a network that changed starts there, cooler, and moves only where it must; a
    /// new one starts warm.
    fn simulation(&self, before: &[(SharedString, Spot)], still: bool) -> (ForceSimulation, usize) {
        let before: HashMap<&SharedString, Spot> = before.iter().map(|(id, at)| (id, *at)).collect();
        let bodies = self.nodes.iter().zip(&self.dots).map(|(node, dot)| {
            let radius = f64::from(*dot) / 2.0;
            // as wide as its letters are on the whole: a frame's text is not at hand here
            let name = (node.label.chars().count() as f64 * NAME_LETTER).min(NAME_WIDTH.into());
            let body = ForceBody::new(node.id.to_string(), radius + NAME_ROOM).room(
                name.max(radius * 2.0) / 2.0,
                radius,
                radius + f64::from(NAME_GAP + NAME_LINE),
            );
            match before.get(&node.id) {
                Some((x, y)) => body.at(*x, *y),
                None => body,
            }
        });
        let bodies: Vec<_> = bodies.collect();
        let had = bodies.iter().any(|body| !body.x.is_nan());
        let name = |nth: usize| self.nodes[nth].id.as_ref();
        let links: Vec<(&str, &str)> = self.links.iter().map(|(a, b)| (name(*a), name(*b))).collect();
        let mut simulation = ForceSimulation::new(bodies, &links);
        if had {
            simulation.set_alpha(CHANGED_HEAT);
        }
        let ticks = match () {
            () if still => FORCE_MOST_TICKS,
            () if had => 0,
            () => FORCE_WARM_TICKS,
        };
        (simulation, ticks)
    }

    fn ids(&self) -> Vec<SharedString> {
        self.nodes.iter().map(|node| node.id.clone()).collect()
    }

    /// Each node's box: its dot with the middle at its place, and its name under that.
    fn boxes(&self, places: &[(SharedString, Spot)]) -> Vec<Bounds<f32>> {
        let places = places.iter().zip(&self.dots);
        let boxes = places.map(|((_, (x, y)), dot)| {
            let corner = point(*x as f32 - NAME_WIDTH / 2.0, *y as f32 - dot / 2.0);
            Bounds::new(corner, size(NAME_WIDTH, dot + NAME_GAP + NAME_LINE))
        });
        boxes.collect()
    }

    /// The middle of a node's dot when its box stands at `at`.
    fn middle(&self, nth: usize, at: Point<f32>) -> Spot {
        let dot = self.dots[nth];
        (f64::from(at.x + NAME_WIDTH / 2.0), f64::from(at.y + dot / 2.0))
    }

    /// A node and those it is linked to.
    fn beside(&self, nth: usize) -> HashSet<usize> {
        let other = |(a, b): &(usize, usize)| match nth {
            _ if *a == nth => Some(*b),
            _ if *b == nth => Some(*a),
            _ => None,
        };
        self.links.iter().filter_map(other).chain([nth]).collect()
    }
}

/// The line between two dots' middles without what is in the dots; none where they touch.
fn between_dots(from: Point<f32>, to: Point<f32>, first: f32, last: f32) -> Option<[Point<f32>; 2]> {
    let run = to - from;
    let length = run.x.hypot(run.y);
    let along = |far: f32| from + run * (far / length);
    (length > first + last).then(|| [along(first), along(length - last)])
}

/// A dot's middle.
type Spot = (f64, f64);

/// The live layout, kept from frame to frame.
#[derive(Default)]
struct Live {
    signature: Option<u64>,
    /// None while its ticks run on another thread.
    simulation: Option<ForceSimulation>,
    /// Where each node last stood; none until the first ticks have run.
    places: Vec<(SharedString, Spot)>,
    /// The node held by a drag.
    held: Option<usize>,
    running: Option<Task<()>>,
}

impl Live {
    /// Takes the network as it is now, one tick further while it settles or a node is held, and says
    /// whether there is more to come. A large one runs its ticks on another thread, standing where it
    /// last stood until each is done; its ticks draw it again themselves.
    fn step(&mut self, net: &Net, carried: Option<(usize, Point<f32>)>, still: bool, cx: &mut Context<Self>) -> bool {
        if net.layout == NetworkLayout::Stress {
            self.stress(net, cx);
            return false;
        }
        let signature = net.signature();
        let mut ticks = 0;
        if self.signature != Some(signature) {
            let (simulation, first) = net.simulation(&self.places, still);
            if !self.places.is_empty() {
                self.note(net, &simulation);
            }
            (self.held, self.running) = (None, None);
            (self.signature, self.simulation, ticks) = (Some(signature), Some(simulation), first);
        }
        let Some(mut simulation) = self.simulation.take() else {
            self.carry(net, carried);
            return false;
        };
        let let_go = self.held.is_some() && carried.is_none();
        if let Some(held) = self.held.take_if(|_| let_go) {
            let body = &mut simulation.bodies_mut()[held];
            (body.fx, body.fy) = (None, None);
            simulation.set_alpha_target(0.0);
            if still {
                ticks = FORCE_MOST_TICKS;
            }
        }
        if let Some((nth, at)) = carried {
            if self.held.is_none() {
                simulation.set_alpha_target(DRAG_HEAT);
            }
            self.held = Some(nth);
            let (x, y) = net.middle(nth, at);
            let body = &mut simulation.bodies_mut()[nth];
            (body.fx, body.fy) = (Some(x), Some(y));
            (body.x, body.y) = (x, y);
        }
        let held = self.held.is_some();
        if ticks == 0 && !held && simulation.settled() {
            self.simulation = Some(simulation);
            return false;
        }
        let run = move |mut simulation: ForceSimulation| {
            simulation.settle(ticks);
            if held || !simulation.settled() {
                simulation.tick();
            }
            simulation
        };
        if net.nodes.len() <= AT_ONCE {
            let simulation = run(simulation);
            self.note(net, &simulation);
            let more = held || !simulation.settled();
            self.simulation = Some(simulation);
            return more;
        }
        let ids = net.ids();
        let done = cx.background_executor().spawn(async move { run(simulation) });
        self.running = Some(cx.spawn(async move |this, cx| {
            let simulation = done.await;
            this.update(cx, |this, cx| {
                this.places = ids.into_iter().zip(spots(&simulation)).collect();
                this.simulation = Some(simulation);
                cx.notify();
            })
            .ok();
        }));
        self.carry(net, carried);
        false
    }

    /// Takes a network laid out by stress, once for each it is given; a large one on another thread.
    fn stress(&mut self, net: &Net, cx: &mut Context<Self>) {
        let signature = net.signature();
        if self.signature == Some(signature) {
            return;
        }
        (self.signature, self.simulation, self.held, self.running) = (Some(signature), None, None, None);
        let place = net.stressed();
        let ids = net.ids();
        if ids.len() <= AT_ONCE {
            self.places = ids.into_iter().zip(place()).collect();
            return;
        }
        if !self.places.is_empty() {
            // meanwhile each stands where it stood
            let (simulation, _) = net.simulation(&self.places, true);
            self.note(net, &simulation);
        }
        let done = cx.background_executor().spawn(async move { place() });
        self.running = Some(cx.spawn(async move |this, cx| {
            let spots = done.await;
            this.update(cx, |this, cx| {
                this.places = ids.into_iter().zip(spots).collect();
                cx.notify();
            })
            .ok();
        }));
    }

    fn note(&mut self, net: &Net, simulation: &ForceSimulation) {
        self.places = net.ids().into_iter().zip(spots(simulation)).collect();
    }

    /// Keeps the node held under the pointer while the ticks run.
    fn carry(&mut self, net: &Net, carried: Option<(usize, Point<f32>)>) {
        if let Some((nth, at)) = carried
            && let Some((_, spot)) = self.places.get_mut(nth)
        {
            *spot = net.middle(nth, at);
        }
    }
}

fn spots(simulation: &ForceSimulation) -> impl Iterator<Item = Spot> {
    simulation.bodies().iter().map(|body| (body.x, body.y))
}

/// Things and the links between them, such as notes that link to each other, with the layout of
/// [`NetworkLayout`]. The view fits the full network until the user moves it. When the pointer or
/// the keyboard focus is on a dot, its links and its neighbors are highlighted, and the others
/// fade.
///
/// From [`GraphOptioned`], it uses the name, the words of an empty canvas, the zoom buttons and the
/// choice. The options for ranks, frames and editing have no effect.
#[derive(IntoElement)]
pub struct NetworkGraph {
    id: ElementId,
    nodes: Vec<NetworkNode>,
    links: Vec<NetworkLink>,
    layout: NetworkLayout,
    current: Option<SharedString>,
    selected: Option<SharedString>,
    options: GraphOptions,
}

impl GraphOptioned for NetworkGraph {
    fn options_mut(&mut self) -> &mut GraphOptions {
        &mut self.options
    }
}

impl NetworkGraph {
    /// A network. Each of `links` connects two nodes: a [`NetworkLink`], or a pair of ids.
    pub fn new(
        id: impl Into<ElementId>,
        nodes: impl IntoIterator<Item = NetworkNode>,
        links: impl IntoIterator<Item = impl Into<NetworkLink>>,
    ) -> Self {
        Self {
            id: id.into(),
            nodes: nodes.into_iter().collect(),
            links: links.into_iter().map(Into::into).collect(),
            layout: NetworkLayout::default(),
            current: None,
            selected: None,
            options: GraphOptions::default(),
        }
    }

    pub fn layout(mut self, layout: NetworkLayout) -> Self {
        self.layout = layout;
        self
    }

    /// The current node of the user, such as the open note. It has a ring and a strong name.
    pub fn current(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.current = id.into();
        self
    }

    /// The chosen node. It has a ring, as the current one.
    pub fn selected(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.selected = id.into();
        self
    }
}

impl RenderOnce for NetworkGraph {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = match self.options.controls_given() {
            Some(controls) => controls.0.clone(),
            None => window.use_keyed_state((self.id.clone(), "canvas"), cx, |_, cx| CanvasState::new(cx)),
        };
        let drawing = Rc::new(Drawing {
            live: window.use_keyed_state((self.id.clone(), "live"), cx, |_, _| Live::default()),
            net: Net::new(self.layout, self.nodes, self.links),
            id: self.id,
            state,
            current: self.current,
            selected: self.selected,
            options: self.options,
        });
        container_query(move |room, window, cx| drawing.draw(room.map(f32::from), window, cx))
    }
}

struct Drawing {
    id: ElementId,
    net: Net,
    live: Entity<Live>,
    state: Entity<CanvasState>,
    current: Option<SharedString>,
    selected: Option<SharedString>,
    options: GraphOptions,
}

impl Drawing {
    fn draw(&self, room: Size<f32>, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        let t = tokens(window, cx);
        let (net, state) = (&self.net, &self.state);
        let carried = state.read(cx).carried().into_iter().next();
        let carried = carried.and_then(|(id, at)| Some((net.nodes.iter().position(|node| node.id == id)?, at)));
        let still = cx.reduce_motion();
        let more = self.live.update(cx, |live, cx| live.step(net, carried, still, cx));
        let boxes = net.boxes(&self.live.read(cx).places);
        let empty = net.nodes.is_empty();
        let controls = GraphControls(state.clone());
        let (corner, held) = self.options.corner(&controls, empty, false, room.height, window, cx);
        let fit = Fit {
            least: FIT_LEAST,
            narrow: false,
            tall: None,
        };
        let now = cx.background_executor().now();
        let (view, gliding) = state.update(cx, |state, _| {
            if !state.moved {
                state.view = fit.view_clear(room, around(&boxes, [].iter()), 0.0, false, &boxes, held);
            }
            state.canvas = room;
            let ids = net.nodes.iter().map(|node| node.id.clone());
            state.stand(ids.zip(boxes.iter().copied()).collect());
            state.drawn(now)
        });
        if more || gliding {
            window.request_animation_frame();
        }

        let under = state.read(cx).node_under.clone();
        let lit = net.nodes.iter().position(|node| {
            let id = crate::handles::node_id(&node.id);
            under.as_ref() == Some(&node.id) || sokkel_gpui::focus(id, window, cx).visible
        });
        let edge = mix_oklab(t.color("graph-edge"), t.color("muted-foreground"), 0.7);
        let middle = |nth: usize| boxes[nth].origin + point(NAME_WIDTH / 2.0, net.dots[nth] / 2.0);
        // nothing is linked before the first ticks have placed it
        let links = net.links.iter().zip(&net.drawn).filter(|_| !boxes.is_empty());
        let touched = |a: usize, b: usize| lit.map(|lit| a == lit || b == lit);
        let strokes = links.clone().filter_map(|(&(a, b), link)| {
            let (color, width) = match touched(a, b) {
                Some(true) => (t.color("foreground"), 1.5),
                Some(false) => (edge.opacity(DIM_LINK), 1.25),
                None => (edge, 1.25),
            };
            // from the edge of one dot to the edge of the other, short of it where an arrow points
            let (from, to) = (middle(a), middle(b));
            let gap = if link.directed { ARROW_GAP } else { 0.0 };
            let line = between_dots(from, to, net.dots[a] / 2.0, net.dots[b] / 2.0 + gap)?;
            let stroke = Stroke::plain(line.to_vec(), color, width);
            Some(stroke.dashed(link.dashed).arrow(link.directed))
        });
        let strokes = strokes.collect();
        let shown = Bounds::from_corners(
            view.in_graph(point(0.0, 0.0)),
            view.in_graph(point(room.width, room.height)),
        );
        let shown = shown.dilate(SEEN_PAST / view.zoom);
        let words = links.filter_map(|(&(a, b), link)| {
            let (words, near) = (link.label.clone()?, touched(a, b));
            let at = (middle(a) + middle(b)) / 2.0;
            let chip = shown
                .contains(&at)
                .then(|| label(words, view.on_canvas(at), view.zoom, LABEL_MOST, &t, window))?;
            Some(match near {
                Some(true) => chip.text_color(t.color("foreground")),
                Some(false) => chip.opacity(DIM_LINK),
                None => chip,
            })
        });
        let words: Vec<_> = words.collect();
        let ground = Ground {
            state: state.clone(),
            view,
            strokes,
            flow: 0.0,
            dots: Some(t.color("panel-dot")),
            options: self.options.clone(),
            menu: popover_state((self.id.clone(), "menu"), window, cx),
            chosen: self.selected.iter().cloned().collect(),
            drags: net.layout == NetworkLayout::Force,
            lights: true,
        };
        let beside = lit.map(|lit| net.beside(lit));
        let nodes: Vec<_> = boxes
            .iter()
            .enumerate()
            .map(|(nth, at)| {
                let near = beside.as_ref().is_none_or(|beside| beside.contains(&nth));
                self.node(nth, at, at.intersects(&shown), &view, near, &t, window, cx)
            })
            .collect();
        let name = self.options.name(cx);
        div()
            .id(self.id.clone())
            .role(Role::Group)
            .aria_label(name)
            .relative()
            .size_full()
            .overflow_hidden()
            .corner(&t, "surface")
            .bg(t.color("canvas"))
            .child(ground.paint())
            .children(nodes)
            .children(words)
            .when(empty, |el| {
                let words = div()
                    .text_role(&t, TextRole::Sm)
                    .text_color(t.color("muted-foreground"));
                let words = words.child(self.options.empty_said(cx));
                el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(words),
                )
            })
            .children(corner)
    }

    #[allow(clippy::too_many_arguments)]
    fn node(
        &self,
        nth: usize,
        at: &Bounds<f32>,
        seen: bool,
        view: &GraphView,
        near: bool,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let node = &self.net.nodes[nth];
        let p = |length: f32| px(length * view.zoom);
        let dot = self.net.dots[nth];
        let current = self.current.as_ref() == Some(&node.id);
        let chosen = self.selected.as_ref() == Some(&node.id);
        let (el, focus) = pressable(crate::handles::node_id(&node.id), node.label.clone(), window, cx);
        let radius = p(dot / 2.0);
        let marked = Outline {
            color: t.color("ring"),
            width: p(2.0),
            offset: p(2.0),
        };
        let face = if current { Face::Title } else { Face::Label };
        let corner = view.on_canvas(at.origin);
        let (state, options, code) = (self.state.clone(), self.options.clone(), node.id.clone());
        let el = el
            .map(|el| match options.selects() {
                true => el
                    .aria_description(word(cx, "graph.select"))
                    .aria_selected(current || chosen),
                false => el.role(Role::Group),
            })
            .absolute()
            .left(px(corner.x))
            .top(px(corner.y))
            .w(p(at.size.width))
            .h(p(at.size.height))
            .map(|el| match self.net.layout {
                NetworkLayout::Force => el.cursor_grab(),
                NetworkLayout::Stress if options.selects() => el,
                NetworkLayout::Stress => el.cursor_default(),
            })
            .on_click(move |event, window, cx| {
                if event.is_keyboard() || !state.read(cx).dragged {
                    options.choose(Some(&code), false, &[], window, cx);
                }
            });
        if !seen {
            return el.into_any_element();
        }
        el.flex()
            .flex_col()
            .items_center()
            .gap(p(NAME_GAP))
            .when(!near, |el| el.opacity(DIM))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .size(p(dot))
                    .rounded_full()
                    .bg(node.fill(t).opacity(if node.faint { FAINT } else { 1.0 }))
                    .when(current || chosen, |el| el.child(ring(marked, radius, px(0.0))))
                    .when(focus.visible, |el| {
                        let outline = focus_outline(t);
                        let offset = if current || chosen { p(5.0) } else { outline.offset };
                        el.child(ring(Outline { offset, ..outline }, radius, px(0.0)))
                    }),
            )
            .child(
                face.on(div(), t, view.zoom)
                    .max_w_full()
                    .truncate()
                    .text_color(t.color(if node.faint { "muted-foreground" } else { "foreground" }))
                    .child(one_line(&node.label)),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;

    fn net(layout: NetworkLayout) -> Net {
        let nodes = ["export", "retry", "ada"].map(|id| NetworkNode::new(id, id));
        let links = [
            ("export", "retry"),
            ("retry", "export"),
            ("ada", "ada"),
            ("ada", "gone"),
        ];
        Net::new(layout, nodes.to_vec(), links.map(Into::into).to_vec())
    }

    #[test]
    fn a_dot_grows_with_the_links_that_join_two_nodes() {
        let net = net(NetworkLayout::Stress);
        assert_eq!(net.links, [(0, 1), (1, 0)]);
        assert_eq!(net.dots, [dot_size(2), dot_size(2), dot_size(0)]);
        assert_eq!(net.beside(1), HashSet::from([0, 1]));
        assert_eq!(net.beside(2), HashSet::from([2]));
    }

    #[gpui::test]
    fn a_held_node_stays_under_the_pointer_and_settles_once_let_go(cx: &mut TestAppContext) {
        let (net, live) = (net(NetworkLayout::Force), cx.new(|_| Live::default()));
        let mut step = |carried| {
            live.update(cx, |live, cx| {
                let more = live.step(&net, carried, true, cx);
                (net.boxes(&live.places), more)
            })
        };
        assert!(!step(None).1, "it settles at once without motion");
        let (boxes, more) = step(Some((2, point(300.0, 200.0))));
        assert!(more);
        assert_eq!(boxes[2].origin, point(300.0, 200.0));
        let (boxes, more) = step(None);
        assert!(!more);
        assert_ne!(boxes[2].origin, point(300.0, 200.0));
    }

    #[gpui::test]
    fn a_large_network_warms_up_off_the_frame(cx: &mut TestAppContext) {
        let nodes: Vec<_> = (0..200).map(|n| NetworkNode::new(n.to_string(), "")).collect();
        let links: Vec<_> = (1..200)
            .map(|n: usize| NetworkLink::new(n.to_string(), (n / 3).to_string()))
            .collect();
        let net = Net::new(NetworkLayout::Force, nodes, links.clone());
        let live = cx.new(|_| Live::default());
        let step = |carried, cx: &mut TestAppContext| {
            live.update(cx, |live, cx| {
                live.step(&net, carried, false, cx);
                net.boxes(&live.places)
            })
        };
        assert!(step(None, cx).is_empty(), "the first frame waits for nothing");
        cx.run_until_parked();
        assert_eq!(step(None, cx).len(), 200);
        // held while a tick runs, and after it
        assert_eq!(step(Some((7, point(300.0, 200.0))), cx)[7].origin, point(300.0, 200.0));
        cx.run_until_parked();
        assert_eq!(step(Some((7, point(320.0, 200.0))), cx)[7].origin, point(320.0, 200.0));
        cx.run_until_parked();
        // one node fewer: the rest stay where they stood, at once
        let fewer = Net::new(NetworkLayout::Force, net.nodes[..199].to_vec(), links);
        let before = step(None, cx);
        let now = live.update(cx, |live, cx| {
            live.step(&fewer, None, false, cx);
            fewer.boxes(&live.places)
        });
        assert_eq!((now.len(), now[..5] == before[..5]), (199, true));
    }

    #[gpui::test]
    fn a_large_network_is_placed_by_stress_off_the_frame(cx: &mut TestAppContext) {
        let nodes: Vec<_> = (0..100).map(|n| NetworkNode::new(n.to_string(), "")).collect();
        let links = (1..99).map(|n: usize| NetworkLink::new(n.to_string(), (n / 3).to_string()));
        let net = Net::new(NetworkLayout::Stress, nodes, links.collect());
        let live = cx.new(|_| Live::default());
        let boxes = |cx: &mut TestAppContext| {
            live.update(cx, |live, cx| {
                live.step(&net, None, false, cx);
                net.boxes(&live.places)
            })
        };
        assert!(boxes(cx).is_empty());
        cx.run_until_parked();
        let placed = boxes(cx);
        let lowest = placed[..99].iter().map(|at| at.bottom()).fold(f32::MIN, f32::max);
        assert!(placed[99].top() > lowest, "the one with no link stands under the rest");
    }

    #[test]
    fn a_link_runs_between_the_edges_of_its_dots() {
        let (from, to) = (point(0.0, 0.0), point(100.0, 0.0));
        assert_eq!(
            between_dots(from, to, 5.0, 12.0),
            Some([point(5.0, 0.0), point(88.0, 0.0)])
        );
        assert_eq!(between_dots(from, point(10.0, 0.0), 5.0, 5.0), None);
        assert_eq!(between_dots(from, from, 0.0, 0.0), None);
    }
}
