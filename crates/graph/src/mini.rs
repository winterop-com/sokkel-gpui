//! A small drawing of a pipeline, for a list row, a card or a preview.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    App, Bounds, Div, ElementId, Length, Pixels, Point, Role, SharedString, Size, Stateful, Window, canvas,
    container_query, div, point, prelude::*, px, size,
};
use sokkel_gpui::{Tokens, Tooltip, mix_oklab, probe, status_look, tokens};

use crate::cycles::StepNeeds;
use crate::edge::{GraphRouting, Stroke, line_of, loop_of};
use crate::layout::{GraphDirection, GraphSpacing, PlacedGraph, around, layout};
use crate::pipeline::PipelineStep;
use crate::run::RunStep;

/// The size every step is laid out at, in the drawing's own units.
const NODE: Size<f32> = Size {
    width: 24.0,
    height: 12.0,
};
/// How many pixels a unit takes at the natural scale.
const NATURAL: f32 = 0.6;
/// How far the box behind a step that fans out stands from the step's own.
const FAN: f32 = 3.0;
/// The ground kept around the drawing, so the strokes at its edges show whole.
const PAD: f32 = 2.0;
/// The radius its edges bend with.
const BEND: f32 = 6.0;
const HEIGHT: Pixels = px(32.0);

/// The states a run has not reached or did not go on with, outlined in their color, not filled.
fn ahead(status: &str) -> bool {
    matches!(status, "queued" | "pending" | "waiting" | "skipped" | "cancelled")
}

/// One step of a mini graph. A [`PipelineStep`] and a [`RunStep`] can become one.
#[derive(Clone, Debug, PartialEq)]
pub struct MiniGraphStep {
    code: SharedString,
    name: Option<SharedString>,
    needs: Vec<SharedString>,
    status: Option<SharedString>,
    fan_out: bool,
    source: bool,
    hint: Option<SharedString>,
}

impl MiniGraphStep {
    pub fn new(code: impl Into<SharedString>) -> Self {
        Self {
            code: code.into(),
            name: None,
            needs: Vec::new(),
            status: None,
            fan_out: false,
            source: false,
            hint: None,
        }
    }

    pub fn name(mut self, name: impl Into<Option<SharedString>>) -> Self {
        self.name = name.into();
        self
    }

    /// The codes of the steps before this one.
    pub fn needs(mut self, needs: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.needs = needs.into_iter().map(Into::into).collect();
        self
    }

    /// A run state, or a state that the app added with `set_statuses`. Its color fills the box.
    pub fn status(mut self, status: impl Into<SharedString>) -> Self {
        self.status = Some(status.into());
        self
    }

    /// Marks a step that becomes many runs. A second box shows behind its own.
    pub fn fan_out(mut self) -> Self {
        self.fan_out = true;
        self
    }

    /// Marks the step as a source of the data. Its box is dashed and has no fill.
    pub fn source(mut self) -> Self {
        self.source = true;
        self
    }

    /// The text on hover, in place of the name.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    fn of(node: &crate::GraphNode, needs: &[SharedString]) -> Self {
        Self {
            code: node.code.clone(),
            name: node.name.clone().filter(|name| !name.is_empty()),
            needs: needs.to_vec(),
            status: node.status.clone(),
            fan_out: node.fans_out(),
            source: node.source,
            hint: None,
        }
    }

    fn said(&self, cx: &App) -> SharedString {
        let name = self.hint.as_ref().or(self.name.as_ref()).unwrap_or(&self.code);
        match &self.status {
            Some(status) => format!("{name}: {}", status_look(status, cx).label).into(),
            None => name.clone(),
        }
    }
}

impl From<&PipelineStep> for MiniGraphStep {
    fn from(step: &PipelineStep) -> Self {
        Self::of(step.node(), step.needs())
    }
}

impl From<&RunStep> for MiniGraphStep {
    fn from(step: &RunStep) -> Self {
        Self::of(step.node(), step.needs())
    }
}

/// The size of the drawing of a [`MiniGraph`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MiniScale {
    /// Fills its box, so a small pipeline is drawn large.
    #[default]
    Fill,
    /// Draws every pipeline at one scale, so a longer strip is a longer pipeline. Only a pipeline
    /// that is too large for its box is made smaller.
    Natural,
}

/// The position of a [`MiniGraph`] in its box, along its direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MiniAlign {
    #[default]
    Center,
    Start,
}

/// A small drawing of a pipeline: a box for each step in the color of its state, and the edges
/// between them. It has no pan, zoom or press, but a step shows its name on hover. It is as wide as
/// its box, and its height is 32.
#[derive(IntoElement)]
pub struct MiniGraph {
    id: ElementId,
    steps: Rc<[MiniGraphStep]>,
    direction: GraphDirection,
    routing: GraphRouting,
    scale: MiniScale,
    least: f32,
    align: MiniAlign,
    reduce: bool,
    label: Option<SharedString>,
    height: Length,
}

impl MiniGraph {
    pub fn new(id: impl Into<ElementId>, steps: impl IntoIterator<Item = impl Into<MiniGraphStep>>) -> Self {
        Self {
            id: id.into(),
            steps: steps.into_iter().map(Into::into).collect(),
            direction: GraphDirection::Right,
            routing: GraphRouting::default(),
            scale: MiniScale::default(),
            least: 0.5,
            align: MiniAlign::default(),
            reduce: false,
            label: None,
            height: HEIGHT.into(),
        }
    }

    pub fn direction(mut self, direction: GraphDirection) -> Self {
        self.direction = direction;
        self
    }

    pub fn routing(mut self, routing: GraphRouting) -> Self {
        self.routing = routing;
        self
    }

    pub fn scale(mut self, scale: MiniScale) -> Self {
        self.scale = scale;
        self
    }

    /// The minimum scale of a pipeline at the natural scale along its direction, as a share of its
    /// natural size. The default is 0.5. The end of a longer pipeline is cut.
    pub fn least_scale(mut self, share: f32) -> Self {
        self.least = share;
        self
    }

    pub fn align(mut self, align: MiniAlign) -> Self {
        self.align = align;
        self
    }

    /// Removes an edge when another path already shows the same order. Thus a step that waits for
    /// all steps before it has one line, and not one from each step.
    pub fn reduce(mut self) -> Self {
        self.reduce = true;
        self
    }

    /// The accessible name, such as the name of the pipeline.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The height. The default is 32. Use `relative(1.0)` for the full height of its box.
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }
}

/// The edges between steps that are there, each once, by their indices.
fn edges(steps: &[MiniGraphStep], reduce: bool) -> Vec<(usize, usize)> {
    let mut index = HashMap::with_capacity(steps.len());
    for (nth, step) in steps.iter().enumerate() {
        index.entry(&step.code).or_insert(nth);
    }
    let mut seen = HashSet::new();
    let mut edges = Vec::new();
    for (to, step) in steps.iter().enumerate() {
        let needs = step.needs.iter().filter_map(|need| index.get(need));
        edges.extend(
            needs
                .filter(|from| **from != to && seen.insert((**from, to)))
                .map(|from| (*from, to)),
        );
    }
    if !reduce {
        return edges;
    }
    let mut after = vec![Vec::new(); steps.len()];
    for (from, to) in &edges {
        after[*from].push(*to);
    }
    let implied = |&(from, to): &(usize, usize)| {
        let mut seen = vec![false; steps.len()];
        let mut next: Vec<usize> = after[from].iter().copied().filter(|step| *step != to).collect();
        while let Some(step) = next.pop() {
            if step == to {
                return true;
            }
            if !std::mem::replace(&mut seen[step], true) {
                next.extend(&after[step]);
            }
        }
        false
    };
    edges.iter().copied().filter(|edge| !implied(edge)).collect()
}

/// A mini graph placed, kept while its steps and their needs stay the same.
struct Placed {
    of: (Vec<(SharedString, Vec<SharedString>)>, GraphDirection, bool),
    edges: Rc<[(usize, usize)]>,
    placed: Rc<PlacedGraph>,
}

/// How large a drawing of `whole` is drawn in `room`, and where it starts there.
fn fit(
    whole: Size<f32>,
    room: Size<f32>,
    scale: MiniScale,
    least: f32,
    align: MiniAlign,
    down: bool,
) -> (f32, Point<f32>) {
    let (across, tall) = (room.width / whole.width, room.height / whole.height);
    let zoom = match scale {
        MiniScale::Fill => across.min(tall),
        MiniScale::Natural => {
            let (along, beside) = if down { (tall, across) } else { (across, tall) };
            along.max(NATURAL * least).min(beside).min(NATURAL)
        }
    };
    let left = size(room.width - whole.width * zoom, room.height - whole.height * zoom);
    // one too long is cut at its end alone
    let start = |left: f32, along: bool| match align {
        MiniAlign::Start if along => 0.0,
        _ => (left / 2.0).max(0.0),
    };
    (zoom, point(start(left.width, !down), start(left.height, down)))
}

impl RenderOnce for MiniGraph {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let shape = self.steps.iter().map(|step| (step.code.clone(), step.needs.clone()));
        let of = (shape.collect::<Vec<_>>(), self.direction, self.reduce);
        let kept = window.use_keyed_state((self.id.clone(), "placed"), cx, |_, _| None::<Placed>);
        let (edges, placed) = kept.update(cx, |kept, _| {
            let known = kept.take().filter(|known| known.of == of);
            let known = known.unwrap_or_else(|| {
                let edges = edges(&self.steps, self.reduce);
                let sizes = vec![NODE; self.steps.len()];
                let placed = layout(&sizes, &edges, self.direction, GraphSpacing::COMPACT);
                Placed {
                    of,
                    edges: edges.into(),
                    placed: Rc::new(placed),
                }
            });
            let out = (known.edges.clone(), known.placed.clone());
            *kept = Some(known);
            out
        });
        let (id, label, height) = (self.id.clone(), self.label.clone(), self.height);
        let drawn =
            container_query(move |room, window, cx| self.drawn(&edges, &placed, room.map(f32::from), window, cx));
        div()
            .id(id)
            .role(Role::Image)
            .when_some(label, |el, label| el.aria_label(label.clone()).child(probe(label)))
            .relative()
            .w_full()
            .min_w_0()
            .h(height)
            .overflow_hidden()
            .child(drawn)
    }
}

impl MiniGraph {
    fn drawn(
        &self,
        edges: &[(usize, usize)],
        placed: &PlacedGraph,
        room: Size<f32>,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let stage = div().relative().size_full();
        if self.steps.is_empty() || room.width <= 0.0 || room.height <= 0.0 {
            return stage;
        }
        let t = tokens(window, cx);
        let fan = if self.steps.iter().any(|step| step.fan_out) {
            FAN
        } else {
            0.0
        };
        let lines: Vec<Vec<Point<f32>>> = edges
            .iter()
            .zip(&placed.edges)
            .map(|(&(from, to), route)| {
                if from == to {
                    return loop_of(&placed.nodes[from], self.direction).0;
                }
                let line = line_of(route, self.routing, self.direction, BEND);
                // no end shows through a dashed outline
                if self.steps[from].source {
                    leaving(line, PAD)
                } else {
                    line
                }
            })
            .collect();
        let bounds = around(&placed.nodes, lines.iter().flatten());
        let whole = size(
            bounds.size.width + PAD * 2.0 + fan,
            bounds.size.height + PAD * 2.0 + fan,
        );
        let down = self.direction == GraphDirection::Down;
        let (zoom, start) = fit(whole, room, self.scale, self.least, self.align, down);
        let origin = start + point(PAD - bounds.left(), PAD - bounds.top()) * zoom;
        let color = mix_oklab(t.color("graph-edge"), t.color("muted-foreground"), 0.7);
        let strokes: Vec<Stroke> = lines
            .into_iter()
            .map(|line| Stroke::plain(line, color, 1.0 / zoom))
            .collect();
        let paint = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                for stroke in &strokes {
                    stroke.paint(bounds, bounds.origin + origin.map(px), zoom, 0.0, window);
                }
            },
        );
        let mut boxes = Vec::with_capacity(self.steps.len());
        for (nth, (step, at)) in self.steps.iter().zip(&placed.nodes).enumerate() {
            let at = Bounds::new(at.origin * zoom + origin, at.size * zoom);
            if step.fan_out {
                let behind = Bounds::new(at.origin + point(FAN, FAN) * zoom, at.size);
                boxes.push(
                    step.face(("behind", nth).into(), behind, zoom, false, &t, cx)
                        .into_any_element(),
                );
            }
            let id = ElementId::from(("step", nth));
            let said = step.said(cx);
            let face = step.face(id.clone(), at, zoom, true, &t, cx).child(probe(said.clone()));
            boxes.push(Tooltip::new(said).on(id, false, face, window, cx).into_any_element());
        }
        stage.child(paint.absolute().inset_0()).children(boxes)
    }
}

impl MiniGraphStep {
    /// Its box; `own` for the one in front.
    fn face(&self, id: ElementId, at: Bounds<f32>, zoom: f32, own: bool, t: &Tokens, cx: &App) -> Stateful<Div> {
        let status = self.status.as_deref();
        let color = status.map(|status| status_look(status, cx).color.color(t));
        let ground = match color {
            _ if self.source => t.color("card"),
            Some(color) if !status.is_some_and(ahead) => color,
            _ => t.color("node"),
        };
        let dashed = own && (self.source || status == Some("skipped"));
        div()
            .id(id)
            .absolute()
            .left(px(at.left()))
            .top(px(at.top()))
            .w(px(at.size.width))
            .h(px(at.size.height))
            .rounded(t.radius("node") / 2.0 * zoom)
            .border_1()
            .border_color(color.unwrap_or_else(|| t.color("node-line")))
            .when(dashed, |el| el.border_dashed())
            .bg(ground)
    }
}

/// A line drawn back from where it leaves its box.
fn leaving(mut line: Vec<Point<f32>>, by: f32) -> Vec<Point<f32>> {
    if let [first, next, ..] = line[..] {
        let run = next - first;
        let length = run.x.hypot(run.y);
        if length > by * 2.0 {
            line[0] = first + run * (by / length);
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(code: &'static str, needs: &[&'static str]) -> MiniGraphStep {
        MiniGraphStep::new(code).needs(needs.iter().copied())
    }

    #[test]
    fn an_edge_another_path_implies_is_left_out_when_asked() {
        let steps = [
            step("fetch", &[]),
            step("check", &["fetch", "fetch", "gone"]),
            step("load", &["fetch", "check", "load"]),
        ];
        assert_eq!(edges(&steps, false), [(0, 1), (0, 2), (1, 2)]);
        assert_eq!(edges(&steps, true), [(0, 1), (1, 2)]);
    }

    #[test]
    fn a_drawing_fills_its_box_or_keeps_one_scale() {
        let (whole, room) = (size(100.0, 20.0), size(400.0, 32.0));
        let at = |whole, scale, align| fit(whole, room, scale, 0.5, align, false);
        let (zoom, start) = at(whole, MiniScale::Fill, MiniAlign::Center);
        assert_eq!((zoom, start), (1.6, point(120.0, 0.0)));
        let (zoom, start) = at(whole, MiniScale::Natural, MiniAlign::Start);
        assert_eq!((zoom, start), (NATURAL, point(0.0, 10.0)));
        // shrunk as far as it may be, and cut at its end past that
        let (zoom, start) = at(size(1_000.0, 20.0), MiniScale::Natural, MiniAlign::Center);
        assert_eq!((zoom, start.x), (0.4, 0.0));
        let (zoom, start) = at(size(4_000.0, 20.0), MiniScale::Natural, MiniAlign::Center);
        assert_eq!((zoom, start.x), (0.3, 0.0));
    }
}
