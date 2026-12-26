//! Flow lines (sokkel-ui `FlowLines`): art for the brand pane of a sign-in screen. It is a small graph that comes from
//! a seed, with one bright path that flows toward its last node.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, App, Bounds, Corners, Edges, Hsla, PathBuilder, Pixels, Point, Window, canvas, div,
    fill, point, prelude::*, px, quad, size,
};

use crate::{Tokens, tokens};

/// The art's box and a node's card in it.
pub(super) const WIDE: f32 = 720.0;
pub(super) const HIGH: f32 = 560.0;
const NODE_W: f32 = 72.0;
const NODE_H: f32 = 36.0;
const COLUMNS: usize = 6;
const DASH: f32 = 12.0;

/// Numbers from 0 to 1, the same ones for the same seed.
pub(super) fn seeded(seed: u32) -> impl FnMut() -> f64 {
    let mut state = seed.max(1);
    move || {
        state = state.wrapping_add(0x6d2b_79f5);
        let mut mixed = (state ^ (state >> 15)).wrapping_mul(state | 1);
        mixed ^= mixed.wrapping_add((mixed ^ (mixed >> 7)).wrapping_mul(mixed | 61));
        f64::from(mixed ^ (mixed >> 14)) / 4_294_967_296.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Node {
    x: f32,
    y: f32,
    column: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Edge {
    from: usize,
    to: usize,
    lit: bool,
}

/// Nodes in columns, each joined to its nearest neighbors on either side, with one lit path from
/// the first to the last.
fn graph(seed: u32) -> (Vec<Node>, Vec<Edge>) {
    let mut random = seeded(seed);
    let step = (WIDE - NODE_W - 16.0) / (COLUMNS - 1) as f32;
    let mut nodes = Vec::new();
    let mut columns: Vec<Vec<usize>> = Vec::new();
    for column in 0..COLUMNS {
        let ends = column == 0 || column == COLUMNS - 1;
        let count = if ends { 1 } else { 2 + (random() * 3.0) as usize };
        let spacing = HIGH / (count + 1) as f32;
        columns.push(Vec::new());
        for row in 0..count {
            let jitter = if ends {
                0.0
            } else {
                (random() as f32 - 0.5) * spacing * 0.4
            };
            columns[column].push(nodes.len());
            nodes.push(Node {
                x: 8.0 + column as f32 * step,
                y: spacing * (row + 1) as f32 + jitter - NODE_H / 2.0,
                column,
            });
        }
    }
    let nearest = |y: f32, among: &[usize]| {
        let away = |index: usize| (nodes[index].y - y).abs();
        among[1..]
            .iter()
            .fold(among[0], |best, at| if away(*at) < away(best) { *at } else { best })
    };
    let mut edges: Vec<Edge> = Vec::new();
    let mut join = |from: usize, to: usize| {
        if !edges.iter().any(|edge| edge.from == from && edge.to == to) {
            edges.push(Edge { from, to, lit: false });
        }
    };
    for pair in columns.windows(2) {
        pair[1].iter().for_each(|to| join(nearest(nodes[*to].y, &pair[0]), *to));
        pair[0]
            .iter()
            .for_each(|from| join(*from, nearest(nodes[*from].y, &pair[1])));
    }
    let mut at = 0;
    while nodes[at].column < COLUMNS - 1 {
        let ways: Vec<usize> = (0..edges.len()).filter(|edge| edges[*edge].from == at).collect();
        let way = ways[(random() * ways.len() as f64) as usize];
        edges[way].lit = true;
        at = edges[way].to;
    }
    (nodes, edges)
}

/// The graph, in the center of its container, which it fills. Its bright path flows unless reduced motion is on.
#[derive(IntoElement)]
pub struct FlowLines {
    seed: u32,
}

impl FlowLines {
    pub fn new() -> Self {
        Self { seed: 3 }
    }

    /// The seed of the graph. The same seed always gives the same graph.
    pub fn seed(mut self, seed: u32) -> Self {
        self.seed = seed;
        self
    }
}

impl Default for FlowLines {
    fn default() -> Self {
        Self::new()
    }
}

struct Inks {
    line: Hsla,
    card: Hsla,
    lit: Hsla,
    on_lit: Hsla,
    muted: Hsla,
    radius: f32,
}

impl Inks {
    fn of(t: &Tokens) -> Self {
        Self {
            line: t.color("border"),
            card: t.color("card"),
            lit: t.color("primary"),
            on_lit: t.color("primary-foreground"),
            muted: t.color("muted-foreground"),
            radius: f32::from(t.radius("node")),
        }
    }
}

impl RenderOnce for FlowLines {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let inks = std::rc::Rc::new(Inks::of(&tokens(window, cx)));
        let drawing = std::rc::Rc::new(graph(self.seed));
        let flow = Animation::new(Duration::from_millis(1600))
            .repeat()
            .with_max_fps(crate::parts::MOTION_FPS);
        div().size_full().with_animation("flow", flow, move |art, share| {
            let (inks, drawing) = (inks.clone(), drawing.clone());
            art.child(
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, _| paint(bounds, &drawing.0, &drawing.1, &inks, share, window),
                )
                .size_full(),
            )
        })
    }
}

/// The points of a line that leaves `from` and reaches `to` level.
fn curve(from: Point<f32>, to: Point<f32>) -> Vec<Point<f32>> {
    let middle = (from.x + to.x) / 2.0;
    (0..=48)
        .map(|nth| {
            let s = nth as f32 / 48.0;
            let (a, b, c, d) = (
                (1.0 - s).powi(3),
                3.0 * s * (1.0 - s).powi(2),
                3.0 * s * s * (1.0 - s),
                s.powi(3),
            );
            point(
                a * from.x + (b + c) * middle + d * to.x,
                (a + b) * from.y + (c + d) * to.y,
            )
        })
        .collect()
}

/// The dashes of a line, `on` long and `off` apart, moved `offset` along it.
pub(super) fn dashes(line: &[Point<f32>], (on, off): (f32, f32), offset: f32) -> Vec<Vec<Point<f32>>> {
    let mut out = Vec::new();
    let mut dash: Vec<Point<f32>> = Vec::new();
    let mut walked = -offset;
    for pair in line.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let length = (b.x - a.x).hypot(b.y - a.y);
        let steps = length.ceil().max(1.0);
        for step in 0..steps as usize {
            let share = step as f32 / steps;
            if (walked + length * share).rem_euclid(on + off) < on {
                dash.push(point(a.x + (b.x - a.x) * share, a.y + (b.y - a.y) * share));
            } else if !dash.is_empty() {
                out.push(std::mem::take(&mut dash));
            }
        }
        walked += length;
    }
    out.push(dash);
    out.retain(|dash| dash.len() > 1);
    out
}

fn paint(bounds: Bounds<Pixels>, nodes: &[Node], edges: &[Edge], inks: &Inks, share: f32, window: &mut Window) {
    let scale = (f32::from(bounds.size.width) / WIDE).min(f32::from(bounds.size.height) / HIGH);
    let corner = bounds.center() - point(px(WIDE * scale / 2.0), px(HIGH * scale / 2.0));
    let at = |x: f32, y: f32| corner + point(px(x * scale), px(y * scale));
    let area = |x: f32, y: f32, w: f32, h: f32| Bounds::new(at(x, y), size(px(w * scale), px(h * scale)));
    let round = |radius: f32| Corners::all(px(radius * scale));
    let line = |points: &[Point<f32>], width: f32, ink: Hsla, window: &mut Window| {
        let mut path = PathBuilder::stroke(px(width * scale));
        path.move_to(at(points[0].x, points[0].y));
        points[1..].iter().for_each(|to| path.line_to(at(to.x, to.y)));
        if let Ok(path) = path.build() {
            window.paint_path(path, ink);
        }
    };
    let mask = gpui::ContentMask {
        bounds: bounds.intersect(&window.content_mask().bounds),
    };
    window.with_content_mask(Some(mask), |window| {
        for ring in 0..6 {
            let radius = 160.0 + ring as f32 * 100.0;
            window.paint_quad(quad(
                area(WIDE - 60.0 - radius, HIGH / 2.0 - radius, radius * 2.0, radius * 2.0),
                round(radius),
                gpui::transparent_black(),
                Edges::all(px(scale.max(0.5))),
                inks.line.opacity(inks.line.a * 0.4),
                Default::default(),
            ));
        }
        let points = |edge: &Edge| {
            let (from, to) = (nodes[edge.from], nodes[edge.to]);
            curve(
                point(from.x + NODE_W, from.y + NODE_H / 2.0),
                point(to.x, to.y + NODE_H / 2.0),
            )
        };
        for edge in edges.iter().filter(|edge| !edge.lit) {
            line(&points(edge), 1.5, inks.line, window);
        }
        for edge in edges.iter().filter(|edge| edge.lit) {
            let points = points(edge);
            line(&points, 2.0, inks.lit.opacity(0.45), window);
            for dash in dashes(&points, (DASH, DASH), share * DASH * 2.0) {
                line(&dash, 2.0, inks.lit, window);
            }
        }
        for (index, node) in nodes.iter().enumerate() {
            let end = index == nodes.len() - 1;
            let on = edges
                .iter()
                .any(|edge| edge.lit && (edge.from == index || edge.to == index));
            if end {
                let halo = area(node.x - 8.0, node.y - 8.0, NODE_W + 16.0, NODE_H + 16.0);
                window.paint_quad(fill(halo, inks.lit.opacity(0.15)).corner_radii(round(inks.radius + 8.0)));
            }
            let (ground, edge, mark, words) = match (end, on) {
                (true, _) => (inks.lit, inks.lit, inks.on_lit, inks.on_lit),
                (_, true) => (inks.card, inks.lit.opacity(0.5), inks.lit, inks.muted.opacity(0.4)),
                _ => (inks.card, inks.line, inks.muted, inks.muted.opacity(0.4)),
            };
            window.paint_quad(quad(
                area(node.x, node.y, NODE_W, NODE_H),
                round(inks.radius),
                ground,
                Edges::all(px(scale)),
                edge,
                Default::default(),
            ));
            let middle = node.y + NODE_H / 2.0;
            window.paint_quad(fill(area(node.x + 10.0, middle - 4.0, 8.0, 8.0), mark).corner_radii(round(4.0)));
            let wide = if end { 30.0 } else { 24.0 };
            window.paint_quad(fill(area(node.x + 26.0, middle - 1.5, wide, 3.0), words));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_lit_from_the_first_node_to_the_last() {
        for seed in 0..40 {
            let (nodes, edges) = graph(seed);
            let lit: Vec<&Edge> = edges.iter().filter(|edge| edge.lit).collect();
            assert_eq!(lit.len(), COLUMNS - 1);
            let mut at = 0;
            for _ in 1..COLUMNS {
                at = lit.iter().find(|edge| edge.from == at).expect("the path goes on").to;
            }
            assert_eq!(at, nodes.len() - 1);
        }
    }

    #[test]
    fn dashes_cover_half_a_line() {
        let line = [point(0.0, 0.0), point(120.0, 0.0)];
        let long: f32 = dashes(&line, (DASH, DASH), 6.0)
            .iter()
            .map(|dash| dash[dash.len() - 1].x - dash[0].x)
            .sum();
        assert!((50.0..=62.0).contains(&long), "{long}");
    }
}
