//! Puts a graph in ranks, as the layered layout of elk for the graphs of sokkel-ui.
//!
//! - The ranks come from the longest path. Edges against the order of the nodes are reversed to
//!   break cycles.
//! - The order of the nodes in a rank gives fewer crossings, and their positions make the edges
//!   straighter.
//! - The edges go in right-angled steps through the gaps between the ranks.

use std::collections::HashMap;
use std::ops::Range;

use gpui::{Bounds, Point, Size, point};

use crate::edge::rough_route;

/// The direction of the ranks of a graph: left to right, or top to bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GraphDirection {
    #[default]
    Right,
    Down,
}

/// The gaps in a layout, in points: between ranks, between nodes of a rank, between an edge and a
/// node, and between two edges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GraphSpacing {
    pub rank: f32,
    pub node: f32,
    pub edge_node: f32,
    pub edge_edge: f32,
}

impl GraphSpacing {
    pub const COMPACT: Self = Self {
        rank: 24.0,
        node: 12.0,
        edge_node: 8.0,
        edge_edge: 6.0,
    };
    pub const NORMAL: Self = Self {
        rank: 40.0,
        node: 20.0,
        edge_node: 14.0,
        edge_edge: 10.0,
    };
    pub const ROOMY: Self = Self {
        rank: 72.0,
        node: 36.0,
        edge_node: 20.0,
        edge_edge: 14.0,
    };
}

impl Default for GraphSpacing {
    fn default() -> Self {
        Self::NORMAL
    }
}

/// The layout of a graph, in the graph's own points with its top left at the origin. It has the box
/// of each node, and the route of each edge from its source to its target. The route is empty for
/// an edge from a node to itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlacedGraph {
    pub nodes: Vec<Bounds<f32>>,
    pub edges: Vec<Vec<Point<f32>>>,
}

impl PlacedGraph {
    /// The area of the drawing, with the bends of its edges.
    pub fn bounds(&self) -> Bounds<f32> {
        around(&self.nodes, self.edges.iter().flatten())
    }
}

/// The box around some boxes and points; empty at the origin without any.
pub(crate) fn around<'a>(boxes: &[Bounds<f32>], points: impl Iterator<Item = &'a Point<f32>>) -> Bounds<f32> {
    let points = points.map(|at| Bounds::new(*at, Size::default()));
    let all = boxes.iter().copied().chain(points);
    all.reduce(|all, one| all.union(&one)).unwrap_or_default()
}

/// The most points long edges pass the ranks between by. Past them the longest edges run from box
/// to box, so a chain whose last step needs every one before does not grow with its square.
const MOST_PASSING: usize = 10_000;

/// How much farther apart two rows of a graph cut into them stand than two nodes, and how many cuts
/// are tried for one narrow enough.
const ROW_GAP: f32 = 24.0;
const WRAP_TRIES: usize = 6;

/// One hop of an edge between neighboring ranks, from one stop to the next. A stop is a node, by
/// its index, or after those a point a long edge passes through on a rank between.
#[derive(Clone, Copy, Debug)]
struct Hop {
    from: usize,
    to: usize,
}

/// An edge between two nodes, turned round where it ran against their order.
#[derive(Clone, Debug)]
struct Kept {
    edge: usize,
    from: usize,
    to: usize,
    turned: bool,
    hops: Range<usize>,
}

/// The hops at one end of each stop, in their own order.
#[derive(Clone, Debug)]
struct Beside {
    first: Vec<usize>,
    hops: Vec<usize>,
}

impl Beside {
    fn new(stops: usize, ends: impl Iterator<Item = usize> + Clone) -> Self {
        let mut first = vec![0; stops + 1];
        for end in ends.clone() {
            first[end + 1] += 1;
        }
        for stop in 0..stops {
            first[stop + 1] += first[stop];
        }
        let mut next = first.clone();
        let mut hops = vec![0; first[stops]];
        for (hop, end) in ends.enumerate() {
            hops[next[end]] = hop;
            next[end] += 1;
        }
        Self { first, hops }
    }

    fn of(&self, stop: usize) -> &[usize] {
        &self.hops[self.first[stop]..self.first[stop + 1]]
    }
}

/// A graph in ranks, each in the order that crosses fewest edges: all of a layout that its boxes'
/// sizes have no say in, so a box that grows orders nothing again.
#[derive(Clone, Debug)]
pub(crate) struct Ranked {
    nodes: usize,
    edges: usize,
    kept: Vec<Kept>,
    hops: Vec<Hop>,
    /// The rank of each stop, and the hops that leave each rank.
    rank: Vec<usize>,
    leaving: Vec<Vec<usize>>,
    into: Beside,
    out: Beside,
    layers: Vec<Vec<usize>>,
}

/// Does the layout of a graph in `direction`, for nodes of these sizes and edges between their
/// indices.
pub fn layout(
    sizes: &[Size<f32>],
    edges: &[(usize, usize)],
    direction: GraphDirection,
    spacing: GraphSpacing,
) -> PlacedGraph {
    Ranked::new(sizes.len(), edges, None).placed(sizes, direction, spacing)
}

impl Ranked {
    /// The ranks of `n` nodes, with at most `most` in each where that is given.
    pub(crate) fn new(n: usize, edges: &[(usize, usize)], most: Option<usize>) -> Self {
        // an edge against the order given is turned round, which leaves no cycle
        let known = edges.iter().enumerate();
        let known = known.filter(|(_, (s, t))| s != t && *s < n && *t < n);
        let mut kept: Vec<Kept> = known
            .map(|(edge, &(s, t))| Kept {
                edge,
                from: s.min(t),
                to: s.max(t),
                turned: s > t,
                hops: 0..0,
            })
            .collect();

        // ranks by the longest path, then a node with nothing before it moved up to just before the
        // first it leads to, as network simplex keeps edges short. The order given is a topological
        // one once edges against it are turned, so one pass settles each
        let mut rank = vec![0usize; n];
        let leads = Beside::new(n, kept.iter().map(|edge| edge.from));
        let mut led = vec![false; n];
        for v in 0..n {
            for &e in leads.of(v) {
                let to = kept[e].to;
                rank[to] = rank[to].max(rank[v] + 1);
                led[to] = true;
            }
        }
        for v in (0..n).filter(|v| !led[*v]) {
            if let Some(first) = leads.of(v).iter().map(|&e| rank[kept[e].to]).min() {
                rank[v] = first - 1;
            }
        }
        if let Some(most) = most {
            // a rank that holds more is cut into ranks one after another, in the order given
            let ranks = rank.iter().max().map_or(0, |r| r + 1);
            let mut held = vec![0; ranks];
            let nth: Vec<usize> = rank
                .iter()
                .map(|&r| {
                    held[r] += 1;
                    (held[r] - 1) / most.max(1)
                })
                .collect();
            let mut before = 0;
            let first: Vec<usize> = held
                .iter()
                .map(|held| {
                    before += held.div_ceil(most.max(1));
                    before - held.div_ceil(most.max(1))
                })
                .collect();
            rank = rank.iter().zip(nth).map(|(&r, nth)| first[r] + nth).collect();
        }
        let ranks = rank.iter().max().map_or(0, |r| r + 1);

        // the longest edges with points to pass by, where there are too many
        let mut left = MOST_PASSING;
        let mut by_length: Vec<usize> = (0..kept.len()).collect();
        by_length.sort_by_key(|&e| rank[kept[e].to] - rank[kept[e].from]);
        let mut passes = vec![false; kept.len()];
        for e in by_length {
            let points = rank[kept[e].to] - rank[kept[e].from] - 1;
            if points > left {
                break;
            }
            left -= points;
            passes[e] = true;
        }

        // stops: the nodes, then a passing point on every rank a long edge crosses, each standing in
        // the order given by its node's index, a passing point by its source's
        let mut order: Vec<f32> = (0..n).map(|v| v as f32).collect();
        let mut hops: Vec<Hop> = Vec::with_capacity(kept.len());
        for (edge, _) in kept.iter_mut().zip(passes).filter(|(_, passes)| *passes) {
            let first = hops.len();
            let mut from = edge.from;
            for r in rank[edge.from] + 1..rank[edge.to] {
                order.push(edge.from as f32 + 0.5);
                rank.push(r);
                let to = rank.len() - 1;
                hops.push(Hop { from, to });
                from = to;
            }
            hops.push(Hop { from, to: edge.to });
            edge.hops = first..hops.len();
        }
        let mut leaving = vec![Vec::new(); ranks];
        for (h, hop) in hops.iter().enumerate() {
            leaving[rank[hop.from]].push(h);
        }
        let mut layers: Vec<Vec<usize>> = vec![Vec::new(); ranks];
        for (stop, r) in rank.iter().enumerate() {
            layers[*r].push(stop);
        }
        for layer in &mut layers {
            layer.sort_by(|a, b| order[*a].total_cmp(&order[*b]));
        }
        let mut ranked = Self {
            nodes: n,
            edges: edges.len(),
            into: Beside::new(rank.len(), hops.iter().map(|hop| hop.to)),
            out: Beside::new(rank.len(), hops.iter().map(|hop| hop.from)),
            kept,
            hops,
            rank,
            leaving,
            layers,
        };
        ranked.untangle(&order);
        ranked
    }

    /// Sweeps the ranks by barycenter from the order given, keeping the order crossing fewest.
    fn untangle(&mut self, order: &[f32]) {
        let ranks = self.layers.len();
        let mut index = vec![0; self.rank.len()];
        for layer in &self.layers {
            place(layer, &mut index);
        }
        let mut fewest = self.crossings(&index);
        let mut layers = self.layers.clone();
        // how many sweeps in a row have changed nothing: after one each way none ever will
        let mut still = 0;
        for sweep in 0..8 {
            if fewest == 0 || still == 2 {
                break;
            }
            let downward = sweep % 2 == 0;
            still += 1;
            for step in 1..ranks {
                let r = if downward { step } else { ranks - 1 - step };
                let keys = layers[r].iter().enumerate().map(|(at, &v)| {
                    let others = if downward { self.into.of(v) } else { self.out.of(v) };
                    let other = |&h: &usize| if downward { self.hops[h].from } else { self.hops[h].to };
                    let sum = others.iter().map(|h| index[other(h)] as f32).sum::<f32>();
                    let key = if others.is_empty() {
                        at as f32
                    } else {
                        sum / others.len() as f32
                    };
                    (key, v)
                });
                let mut keyed: Vec<(f32, usize)> = keys.collect();
                keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(order[a.1].total_cmp(&order[b.1])));
                let sorted = keyed.into_iter().map(|(_, v)| v);
                if !sorted.clone().eq(layers[r].iter().copied()) {
                    layers[r] = sorted.collect();
                    place(&layers[r], &mut index);
                    still = 0;
                }
            }
            let now = self.crossings(&index);
            if now < fewest {
                fewest = now;
                self.layers.clone_from(&layers);
            }
        }
    }

    /// How many pairs of hops cross between neighboring ranks, each stop at its `index` in its rank.
    fn crossings(&self, index: &[usize]) -> usize {
        let mut count = 0;
        for (r, leaving) in self.leaving.iter().enumerate().filter(|(_, hops)| hops.len() > 1) {
            let ends = leaving
                .iter()
                .map(|&h| (index[self.hops[h].from], index[self.hops[h].to]));
            let mut ends: Vec<(usize, usize)> = ends.collect();
            ends.sort_unstable();
            // a Fenwick tree of the ends seen, in which those past each new one are counted
            let mut seen = vec![0usize; self.layers[r + 1].len() + 1];
            for (nth, (_, to)) in ends.into_iter().enumerate() {
                let mut before = 0;
                let mut at = to + 1;
                while at > 0 {
                    before += seen[at];
                    at &= at - 1;
                }
                count += nth - before;
                at = to + 1;
                while at < seen.len() {
                    seen[at] += 1;
                    at += at.isolate_lowest_one();
                }
            }
        }
        count
    }

    /// The ranks placed for boxes of these sizes.
    pub(crate) fn placed(&self, sizes: &[Size<f32>], direction: GraphDirection, spacing: GraphSpacing) -> PlacedGraph {
        self.stood(sizes, direction, spacing).drawn(&[0])
    }

    fn stood<'a>(&'a self, sizes: &'a [Size<f32>], direction: GraphDirection, spacing: GraphSpacing) -> Stood<'a> {
        let mut stood = Stood {
            ranked: self,
            sizes,
            down: direction == GraphDirection::Down,
            spacing,
            center: Vec::new(),
            start_port: Vec::new(),
            end_port: Vec::new(),
            depth: Vec::new(),
            start: Vec::with_capacity(self.layers.len()),
            lane: vec![None; self.hops.len()],
        };
        let across = |stop: usize| stood.across(stop);
        let center = self.centers(&across, spacing);
        let (start_port, end_port) = self.ports(&center, &across, spacing);

        // along: each rank as deep as its deepest node, the gap after it widened for the edges whose
        // bends run through it
        let depth = self.layers.iter();
        let depth: Vec<f32> = depth
            .map(|layer| layer.iter().map(|&v| stood.along(v)).fold(0.0, f32::max))
            .collect();
        let mut at = 0.0;
        for (r, depth) in depth.iter().enumerate() {
            stood.start.push(at);
            at += depth;
            let (bending, count) = self.lanes(r, &start_port, &end_port, spacing);
            let spread = (count as f32 - 1.0).max(0.0) * spacing.edge_edge;
            let width = spacing.rank.max(2.0 * spacing.edge_node + spread);
            let first = at + width / 2.0 - spread / 2.0;
            for (h, k) in bending {
                stood.lane[h] = Some(first + k as f32 * spacing.edge_edge);
            }
            at += width;
        }
        (stood.center, stood.start_port, stood.end_port, stood.depth) = (center, start_port, end_port, depth);
        stood
    }

    /// Each stop's middle across the ranks: a rank packed, then pulled toward its neighbors' centers
    /// in alternating sweeps, holding its order and gaps.
    fn centers(&self, across: &impl Fn(usize) -> f32, spacing: GraphSpacing) -> Vec<f32> {
        let real = |stop: usize| stop < self.nodes;
        let gap = |a: usize, b: usize| match (real(a), real(b)) {
            (true, true) => spacing.node,
            (false, false) => spacing.edge_edge,
            _ => spacing.edge_node,
        };
        let mut center = vec![0.0f32; self.rank.len()];
        for layer in &self.layers {
            let mut at = 0.0;
            for (k, &v) in layer.iter().enumerate() {
                if k > 0 {
                    at += gap(layer[k - 1], v);
                }
                center[v] = at + across(v) / 2.0;
                at += across(v);
            }
        }
        let apart = self.layers.iter().map(|layer| {
            let pairs = layer.windows(2);
            let apart = pairs.map(|w| across(w[0]) / 2.0 + gap(w[0], w[1]) + across(w[1]) / 2.0);
            apart.collect::<Vec<f32>>()
        });
        let apart: Vec<Vec<f32>> = apart.collect();
        let ranks = self.layers.len();
        // where neighbors want one place, a long edge passing keeps it and a node gives way: were both
        // to give, a chain with steps beside it would climb by half a gap at every one
        let hold = |stop: usize| if real(stop) { 1.0 } else { 1000.0 };
        let holds = self.layers.iter().map(|layer| layer.iter().map(|&v| hold(v)).collect());
        let holds: Vec<Vec<f32>> = holds.collect();
        let mut others: Vec<(f32, f32)> = Vec::new();
        let mut still = 0;
        // each sweep pulls a rank toward the rank it came from: down toward those before it, back up
        // toward those after it, the last sweep down
        for sweep in 0..25 {
            if still == 2 {
                break;
            }
            let downward = sweep % 2 == 0;
            still += 1;
            for step in 1..ranks {
                let r = if downward { step } else { ranks - 1 - step };
                let mut wanted = Vec::with_capacity(self.layers[r].len());
                for &v in &self.layers[r] {
                    let beside = if downward { self.into.of(v) } else { self.out.of(v) };
                    others.clear();
                    others.extend(beside.iter().map(|&h| {
                        let u = if downward { self.hops[h].from } else { self.hops[h].to };
                        // a long edge's passing points pull hardest, so it runs straight, as network
                        // simplex weighs them
                        let weight = match (real(v), real(u)) {
                            (true, true) => 1.0,
                            (false, false) => 8.0,
                            _ => 2.0,
                        };
                        (center[u], weight)
                    }));
                    wanted.push(if others.is_empty() {
                        center[v]
                    } else {
                        median(&mut others)
                    });
                }
                for (&v, c) in self.layers[r].iter().zip(spaced(&wanted, &holds[r], &apart[r])) {
                    if center[v] != c {
                        center[v] = c;
                        still = 0;
                    }
                }
            }
        }
        center
    }

    /// Where each hop leaves its stop and comes into the next: a node's edges leave its far side and
    /// arrive on its near side, spread along it in the order of their other ends.
    fn ports(&self, center: &[f32], across: &impl Fn(usize) -> f32, spacing: GraphSpacing) -> (Vec<f32>, Vec<f32>) {
        let mut start: Vec<f32> = self.hops.iter().map(|hop| center[hop.from]).collect();
        let mut end: Vec<f32> = self.hops.iter().map(|hop| center[hop.to]).collect();
        for v in 0..self.nodes {
            for leaving in [true, false] {
                let beside = if leaving { self.out.of(v) } else { self.into.of(v) };
                let other = |h: usize| center[if leaving { self.hops[h].to } else { self.hops[h].from }];
                let mut side = beside.to_vec();
                side.sort_by(|&a, &b| other(a).total_cmp(&other(b)));
                let count = side.len() as f32;
                let step = spacing.edge_edge.min(across(v) / (count + 1.0));
                for (k, &h) in side.iter().enumerate() {
                    let at = center[v] + (k as f32 - (count - 1.0) / 2.0) * step;
                    if leaving {
                        start[h] = at;
                    } else {
                        end[h] = at;
                    }
                }
            }
        }
        (start, end)
    }

    /// The hops after a rank that bend, each with its lane in the gap, and how many lanes there are:
    /// ordered so that edges running the same way do not cross, bends whose runs do not overlap
    /// sharing one.
    fn lanes(&self, r: usize, start: &[f32], end: &[f32], spacing: GraphSpacing) -> (Vec<(usize, usize)>, usize) {
        let leaving = self.leaving[r].iter().copied();
        let mut bending: Vec<usize> = leaving.filter(|&h| (start[h] - end[h]).abs() > 0.5).collect();
        // falling edges, the lowest start first; then rising ones, the highest start first
        bending.sort_by(|&a, &b| {
            let falls = |h: usize| end[h] > start[h];
            match (falls(a), falls(b)) {
                (true, false) => std::cmp::Ordering::Less,
                (false, true) => std::cmp::Ordering::Greater,
                (true, true) => start[b].total_cmp(&start[a]),
                (false, false) => start[a].total_cmp(&start[b]),
            }
        });
        // one that overlaps an earlier one goes past it
        let mut taken: Vec<(f32, f32, usize)> = Vec::with_capacity(bending.len());
        for &h in &bending {
            let (from, to) = (start[h].min(end[h]), start[h].max(end[h]));
            let clear = |o: &(f32, f32, usize)| to + spacing.edge_edge <= o.0 || o.1 + spacing.edge_edge <= from;
            let lane = taken.iter().map(|o| if clear(o) { 0 } else { o.2 + 1 }).max();
            taken.push((from, to, lane.unwrap_or(0)));
        }
        let count = taken.iter().map(|o| o.2 + 1).max().unwrap_or(0);
        (bending.into_iter().zip(taken.into_iter().map(|o| o.2)).collect(), count)
    }
}

/// A graph's stops placed in ranks running on in one row, which [`Stood::drawn`] may cut into more.
struct Stood<'a> {
    ranked: &'a Ranked,
    sizes: &'a [Size<f32>],
    down: bool,
    spacing: GraphSpacing,
    /// Each stop's middle across the ranks, and where each hop leaves its stop and comes in.
    center: Vec<f32>,
    start_port: Vec<f32>,
    end_port: Vec<f32>,
    /// How deep each rank is, and where it starts.
    depth: Vec<f32>,
    start: Vec<f32>,
    /// Where each hop that bends does so.
    lane: Vec<Option<f32>>,
}

/// One row of a graph cut into them.
#[derive(Clone, Copy, Debug)]
struct Row {
    /// How far it is moved along the ranks and across them.
    along: f32,
    across: f32,
    /// Where it ends along the ranks and across them.
    end: f32,
    foot: f32,
}

impl Stood<'_> {
    /// A stop's length along the ranks and across them; a passing point has none.
    fn along(&self, stop: usize) -> f32 {
        let size = self.sizes.get(stop).copied().unwrap_or_default();
        if self.down { size.height } else { size.width }
    }

    fn across(&self, stop: usize) -> f32 {
        let size = self.sizes.get(stop).copied().unwrap_or_default();
        if self.down { size.width } else { size.height }
    }

    /// The room the edges that run on past a rank take beside it, where the graph is cut there.
    fn turn(&self, rank: usize) -> f32 {
        match self.ranked.leaving[rank].len() {
            0 => 0.0,
            count => self.spacing.edge_node + (count - 1) as f32 * self.spacing.edge_edge,
        }
    }

    /// The first rank of each row, no row longer than `limit` where one rank alone is not: as few rows
    /// as that takes, cut where the fewest edges run on, and as even as they come.
    fn cuts(&self, limit: f32) -> Vec<usize> {
        let ranks = self.depth.len();
        // for the ranks from each on: what their rows cost, and where the first row ends
        let mut best = vec![(0.0f32, ranks); ranks + 1];
        for first in (0..ranks).rev() {
            let before = if first > 0 { self.turn(first - 1) } else { 0.0 };
            best[first].0 = f32::INFINITY;
            for next in first + 1..=ranks {
                let last = next - 1;
                let (after, cut) = match next < ranks {
                    true => (self.turn(last), self.ranked.leaving[last].len()),
                    false => (0.0, 0),
                };
                let long = before + self.start[last] + self.depth[last] - self.start[first] + after;
                if long > limit && last > first {
                    break;
                }
                let slack = (1.0 - long / limit).max(0.0);
                let cost = best[next].0 + 1000.0 + cut as f32 + slack * slack;
                if cost < best[first].0 {
                    best[first] = (cost, next);
                }
            }
        }
        let next = |first: &usize| Some(best[*first].1).filter(|next| *next < ranks);
        std::iter::successors(Some(0), next).collect()
    }

    /// Where the rows starting at these ranks stand: one under another, each from the same start.
    fn rows(&self, cuts: &[usize]) -> Vec<Row> {
        let ranked = self.ranked;
        let indent = cuts[1..].iter().map(|first| self.turn(first - 1)).fold(0.0, f32::max);
        let mut rows: Vec<Row> = Vec::with_capacity(cuts.len());
        for (nth, &first) in cuts.iter().enumerate() {
            let next = cuts.get(nth + 1).copied().unwrap_or(self.depth.len());
            let stops = ranked.layers[first..next].iter().flatten();
            let (top, foot) = stops.fold((f32::INFINITY, f32::NEG_INFINITY), |(top, foot), &v| {
                let half = self.across(v) / 2.0;
                (top.min(self.center[v] - half), foot.max(self.center[v] + half))
            });
            let gap = match first {
                0 => 0.0,
                first => (self.turn(first - 1) + self.spacing.edge_node).max(self.spacing.node + ROW_GAP),
            };
            let across = rows.last().map_or(0.0, |row| row.foot + gap - top);
            let along = indent - self.start[first];
            rows.push(Row {
                along,
                across,
                end: along + self.start[next - 1] + self.depth[next - 1],
                foot: foot + across,
            });
        }
        rows
    }

    /// The boxes and routes, in rows that start at these ranks.
    fn drawn(&self, cuts: &[usize]) -> PlacedGraph {
        let ranked = self.ranked;
        let nodes = ranked.nodes;
        if nodes == 0 {
            return PlacedGraph {
                nodes: Vec::new(),
                edges: vec![Vec::new(); ranked.edges],
            };
        }
        let rows = self.rows(cuts);
        let in_row = |rank: usize| cuts.partition_point(|first| *first <= rank) - 1;
        let row_of: Vec<usize> = (0..self.depth.len()).map(in_row).collect();
        let row = |v: usize| &rows[row_of[ranked.rank[v]]];
        let at = |a: f32, c: f32| if self.down { point(c, a) } else { point(a, c) };
        // where an edge comes into a stop: a node's own side, or the start of the rank it passes
        let near = |v: usize| {
            let r = ranked.rank[v];
            let aside = if v < nodes {
                (self.depth[r] - self.along(v)) / 2.0
            } else {
                0.0
            };
            self.start[r] + aside + row(v).along
        };
        let mut placed = PlacedGraph {
            nodes: (0..nodes)
                .map(|v| {
                    let top = self.center[v] - self.across(v) / 2.0 + row(v).across;
                    Bounds::new(at(near(v), top), self.sizes[v])
                })
                .collect(),
            edges: vec![Vec::new(); ranked.edges],
        };
        // the edges that run on into the next row, the highest first: each goes round the ones under
        // it, so none crosses another
        let mut turns: HashMap<usize, usize> = HashMap::new();
        for first in &cuts[1..] {
            let mut on = ranked.leaving[first - 1].clone();
            on.sort_by(|&a, &b| {
                let ends = |h: usize| (self.start_port[h], self.end_port[h]);
                let ((a, a_end), (b, b_end)) = (ends(a), ends(b));
                a.total_cmp(&b).then(a_end.total_cmp(&b_end))
            });
            turns.extend(on.into_iter().enumerate().map(|(nth, h)| (h, nth)));
        }
        for edge in &ranked.kept {
            if edge.hops.is_empty() {
                let (from, to) = (&placed.nodes[edge.from], &placed.nodes[edge.to]);
                let way = if self.down {
                    GraphDirection::Down
                } else {
                    GraphDirection::Right
                };
                placed.edges[edge.edge] = rough_route(from, to, way);
            }
            let mut route: Vec<Point<f32>> = Vec::with_capacity(edge.hops.len() * 4);
            for h in edge.hops.clone() {
                let hop = ranked.hops[h];
                let (from, to) = (row(hop.from), row(hop.to));
                let (y1, y2) = (self.start_port[h] + from.across, self.end_port[h] + to.across);
                if hop.from >= nodes {
                    // straight across the rank it passes
                    let r = ranked.rank[hop.from];
                    let start = self.start[r] + from.along;
                    route.extend([at(start, y1), at(start + self.depth[r], y1)]);
                } else {
                    route.push(at(near(hop.from) + self.along(hop.from), y1));
                }
                if let Some(&nth) = turns.get(&h) {
                    let r = ranked.rank[hop.from];
                    let step = |nth: usize| self.spacing.edge_node + nth as f32 * self.spacing.edge_edge;
                    let under = ranked.leaving[r].len() - 1 - nth;
                    let (out, back) = (from.end + step(under), self.start[r + 1] + to.along - step(nth));
                    let foot = from.foot + step(under);
                    route.extend([at(out, y1), at(out, foot), at(back, foot), at(back, y2)]);
                } else if let Some(x) = self.lane[h] {
                    let x = x + from.along;
                    route.extend([at(x, y1), at(x, y2)]);
                }
                route.push(at(near(hop.to), y2));
            }
            route.dedup_by(|a, b| (a.x - b.x).hypot(a.y - b.y) < 0.01);
            if !route.is_empty() {
                placed.edges[edge.edge] = straightened(route);
            }
            if edge.turned {
                placed.edges[edge.edge].reverse();
            }
        }

        // the top left at the origin
        let corner = placed.bounds().origin;
        for node in &mut placed.nodes {
            node.origin -= corner;
        }
        for bend in placed.edges.iter_mut().flatten() {
            *bend -= corner;
        }
        placed
    }
}

/// What a graph is cut into rows by: the widest it may be drawn, and the canvas's room for it, in
/// the graph's own points, of no height where the canvas is as tall as its drawing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Wrap {
    pub width: Option<f32>,
    pub room: Option<Size<f32>>,
}

impl Wrap {
    fn limit(&self) -> f32 {
        let room = self.room.map_or(f32::INFINITY, |room| room.width);
        self.width.unwrap_or(f32::INFINITY).min(room)
    }

    /// The graph placed, whole where it is no wider than its limit. A longer one running right is
    /// cut into rows one under another; one running down has its wide ranks cut. Given a room, the
    /// cut is kept only where it is seen larger there than the graph whole.
    pub(crate) fn placed(
        &self,
        ranked: &Ranked,
        sizes: &[Size<f32>],
        edges: &[(usize, usize)],
        direction: GraphDirection,
        spacing: GraphSpacing,
    ) -> PlacedGraph {
        let stood = ranked.stood(sizes, direction, spacing);
        let whole = stood.drawn(&[0]);
        let (limit, across) = (self.limit(), whole.bounds().size.width);
        if across <= limit || limit <= 0.0 {
            return whole;
        }
        let room = self.room.filter(|room| room.height > 0.0);
        let zoom = |placed: &PlacedGraph, room: Size<f32>| {
            let size = placed.bounds().size;
            (room.width / size.width.max(1.0)).min(room.height / size.height.max(1.0))
        };
        let mut best: Option<(f32, PlacedGraph)> = None;
        let mut keep = |cut: PlacedGraph| {
            let width = cut.bounds().size.width;
            if best.as_ref().is_none_or(|(narrowest, _)| width < *narrowest) {
                best = Some((width, cut));
            }
            width - limit
        };
        match direction {
            GraphDirection::Right => {
                // the rows stand as far in as the widest turn between them asks, which is known
                // only once they are cut
                let mut length = limit;
                for _ in 0..WRAP_TRIES {
                    let over = keep(stood.drawn(&stood.cuts(length)));
                    length -= over;
                    if over <= 0.0 || length <= 0.0 {
                        break;
                    }
                }
            }
            GraphDirection::Down => {
                let widest = sizes.iter().map(|size| size.width).fold(1.0, f32::max);
                let fit = ((limit + spacing.node) / (widest + spacing.node)) as usize;
                let mut seen = 0.0;
                for most in (1..=fit.max(1)).rev().take(WRAP_TRIES) {
                    let cut = Ranked::new(sizes.len(), edges, Some(most)).placed(sizes, direction, spacing);
                    // narrower ranks are more of them: no further once it is seen smaller for it
                    if let Some(room) = room.filter(|_| self.width.is_none()) {
                        let larger = zoom(&cut, room);
                        if larger <= seen {
                            break;
                        }
                        seen = larger;
                    }
                    if keep(cut) <= 0.0 {
                        break;
                    }
                }
            }
        }
        let Some((_, cut)) = best.filter(|(width, _)| *width < across) else {
            return whole;
        };
        let larger = room.is_some_and(|room| zoom(&whole, room) >= zoom(&cut, room));
        if larger && self.width.is_none_or(|width| across <= width) {
            whole
        } else {
            cut
        }
    }
}

/// Notes each stop's place in its rank.
fn place(layer: &[usize], index: &mut [usize]) {
    for (at, &stop) in layer.iter().enumerate() {
        index[stop] = at;
    }
}

/// The weighted middle of some values: where half the weight lies either side, or halfway between
/// the two values the half falls between.
fn median(values: &mut [(f32, f32)]) -> f32 {
    values.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = values.iter().map(|v| v.1).sum::<f32>() / 2.0;
    let mut below = 0.0;
    for (k, (value, weight)) in values.iter().enumerate() {
        below += weight;
        if (below - half).abs() < 1e-4 {
            return (value + values.get(k + 1).map_or(*value, |next| next.0)) / 2.0;
        }
        if below > half {
            return *value;
        }
    }
    values.last().map_or(0.0, |v| v.0)
}

/// Centers as near as can be to `wanted`, in order, each at least `apart[k]` past the one before:
/// the least-squares fit, by pooling neighbors that would overlap, each pulling by its `hold`.
fn spaced(wanted: &[f32], hold: &[f32], apart: &[f32]) -> Vec<f32> {
    let mut offset = vec![0.0f32; wanted.len()];
    for k in 1..wanted.len() {
        offset[k] = offset[k - 1] + apart[k - 1];
    }
    // with the gaps taken out, the centers need only not fall: pool adjacent violators
    let mut blocks: Vec<(f32, f32, usize)> = Vec::new();
    for (k, w) in wanted.iter().enumerate() {
        blocks.push((w - offset[k], hold[k], 1));
        while blocks.len() > 1 {
            let (b, pull, nb) = blocks[blocks.len() - 1];
            let (a, held, na) = blocks[blocks.len() - 2];
            if a <= b {
                break;
            }
            blocks.pop();
            let last = blocks.len() - 1;
            blocks[last] = ((a * held + b * pull) / (held + pull), held + pull, na + nb);
        }
    }
    let mut out = Vec::with_capacity(wanted.len());
    for (value, _, count) in blocks {
        for _ in 0..count {
            out.push(value + offset[out.len()]);
        }
    }
    out
}

/// A route without the points that lie on a straight run between their neighbors.
fn straightened(route: Vec<Point<f32>>) -> Vec<Point<f32>> {
    if route.len() < 3 {
        return route;
    }
    let mut out = vec![route[0]];
    for k in 1..route.len() - 1 {
        let (a, b, c) = (out[out.len() - 1], route[k], route[k + 1]);
        let flat = ((a.x - b.x).abs() < 0.01 && (b.x - c.x).abs() < 0.01)
            || ((a.y - b.y).abs() < 0.01 && (b.y - c.y).abs() < 0.01);
        if !flat {
            out.push(b);
        }
    }
    out.push(route[route.len() - 1]);
    out
}

#[cfg(test)]
mod tests {
    use gpui::size;

    use super::*;

    fn boxes(n: usize) -> Vec<Size<f32>> {
        vec![size(100.0, 44.0); n]
    }

    #[test]
    fn a_chain_runs_right_one_rank_apart() {
        let placed = layout(
            &boxes(3),
            &[(0, 1), (1, 2)],
            GraphDirection::Right,
            GraphSpacing::NORMAL,
        );
        assert_eq!(placed.nodes[0].left(), 0.0);
        assert_eq!(placed.nodes[1].left(), 140.0);
        assert_eq!(placed.nodes[2].left(), 280.0);
        assert_eq!(placed.nodes[0].center().y, placed.nodes[2].center().y);
        assert_eq!(placed.edges[0], vec![point(100.0, 22.0), point(140.0, 22.0)]);
    }

    #[test]
    fn a_long_chain_with_steps_beside_it_runs_level() {
        // in threes: a step, one beside the chain, and the step that waits for both
        let edges = (0..18usize).step_by(3).flat_map(|nth| {
            let on = [(nth, nth + 2), (nth, nth + 1), (nth + 1, nth + 2)];
            on.into_iter().chain((nth > 0).then(|| (nth - 1, nth)))
        });
        let edges: Vec<_> = edges.collect();
        let placed = layout(&boxes(18), &edges, GraphDirection::Right, GraphSpacing::NORMAL);
        let height = |nth: usize| placed.nodes[nth].center().y;
        assert!((height(0) - height(17)).abs() < 1.0);
        assert!(height(1) != height(0));
    }

    #[test]
    fn a_chain_runs_down_when_told() {
        let placed = layout(&boxes(2), &[(0, 1)], GraphDirection::Down, GraphSpacing::NORMAL);
        assert_eq!(placed.nodes[1].top(), 84.0);
        assert_eq!(placed.nodes[0].center().x, placed.nodes[1].center().x);
    }

    #[test]
    fn an_edge_against_the_order_closes_a_cycle_and_is_routed_back() {
        let placed = layout(
            &boxes(2),
            &[(0, 1), (1, 0)],
            GraphDirection::Right,
            GraphSpacing::NORMAL,
        );
        assert!(placed.nodes[1].left() > placed.nodes[0].right());
        let back = &placed.edges[1];
        assert_eq!(
            back.first().unwrap().x,
            placed.nodes[1].left(),
            "it leaves its source's near side"
        );
        assert_eq!(
            back.last().unwrap().x,
            placed.nodes[0].right(),
            "and arrives on its target's far side"
        );
    }

    #[test]
    fn nodes_of_a_rank_keep_their_gap() {
        let placed = layout(
            &boxes(3),
            &[(0, 2), (1, 2)],
            GraphDirection::Right,
            GraphSpacing::NORMAL,
        );
        assert!(placed.nodes[1].top() - placed.nodes[0].bottom() >= 20.0 - 0.01);
        // the one they lead to stands between them
        let middle = (placed.nodes[0].center().y + placed.nodes[1].center().y) / 2.0;
        assert!((placed.nodes[2].center().y - middle).abs() < 1.0);
    }

    #[test]
    fn a_long_edge_passes_the_ranks_between() {
        let placed = layout(
            &boxes(3),
            &[(0, 1), (1, 2), (0, 2)],
            GraphDirection::Right,
            GraphSpacing::NORMAL,
        );
        assert_eq!(placed.nodes[2].left(), 280.0);
        let long = &placed.edges[2];
        assert!(long.len() >= 2);
        // it passes beside the middle node, not through it
        for pair in long.windows(2) {
            let run = around(&[], pair.iter());
            assert!(!run.intersects(&placed.nodes[1]), "{long:?}");
        }
    }

    #[test]
    fn a_chain_whose_last_step_needs_every_one_is_placed_at_once() {
        // 2,000 steps, each before the last with an edge of its own to it
        let n = 2_000;
        let edges: Vec<_> = (1..n)
            .map(|v| (v - 1, v))
            .chain((0..n - 2).map(|v| (v, n - 1)))
            .collect();
        let ranked = Ranked::new(n, &edges, None);
        assert!(ranked.rank.len() <= n + MOST_PASSING, "{} stops", ranked.rank.len());
        let placed = ranked.placed(&boxes(n), GraphDirection::Right, GraphSpacing::NORMAL);
        assert!(placed.edges.iter().all(|route| route.len() >= 2));
        // the longest runs from box to box, without a point on every rank
        let longest = &placed.edges[n - 1];
        assert_eq!(longest.len(), 4);
        assert_eq!((longest[0].x, longest[3].x), (100.0, placed.nodes[n - 1].left()));
    }

    #[test]
    fn a_long_chain_is_cut_into_rows_no_wider_than_asked() {
        // twelve steps of 100 by 40, with an edge from each to the one after the next
        let n = 12;
        let edges: Vec<_> = (1..n).map(|v| (v - 1, v)).chain((2..n).map(|v| (v - 2, v))).collect();
        let ranked = Ranked::new(n, &edges, None);
        let place = |wrap: Wrap| wrap.placed(&ranked, &boxes(n), &edges, GraphDirection::Right, GraphSpacing::NORMAL);
        let whole = place(Wrap::default());
        assert_eq!(
            whole,
            ranked.placed(&boxes(n), GraphDirection::Right, GraphSpacing::NORMAL)
        );
        let cut = place(Wrap {
            width: Some(700.0),
            room: None,
        });
        assert!(cut.bounds().size.width <= 700.0, "{:?}", cut.bounds());
        let tops: Vec<_> = cut.nodes.iter().map(|node| node.top().round()).collect();
        assert!(tops[0] < tops[n - 1]);
        for (a, node) in cut.nodes.iter().enumerate() {
            assert!(cut.nodes[a + 1..].iter().all(|other| !node.intersects(other)));
            // no edge runs through a box it does not join
            for (route, (from, to)) in cut.edges.iter().zip(&edges) {
                let inner = Bounds::new(node.origin + point(1.0, 1.0), node.size - size(2.0, 2.0));
                let crosses = route
                    .windows(2)
                    .any(|w| around(&[], w.iter()).dilate(0.5).intersects(&inner));
                assert!(!crosses || a == *from || a == *to, "{from} to {to} through {a}");
            }
        }
        // a room it is seen larger in whole than cut keeps it whole
        let low = size(1_600.0, 60.0);
        assert_eq!(
            place(Wrap {
                width: None,
                room: Some(low)
            }),
            whole
        );
        let square = size(700.0, 700.0);
        assert!(
            place(Wrap {
                width: None,
                room: Some(square)
            })
            .bounds()
            .size
            .height
                > 200.0
        );
    }

    #[test]
    fn a_wide_rank_running_down_is_cut_into_several() {
        let edges: Vec<_> = (1..9).map(|v| (0, v)).chain((1..9).map(|v| (v, 9))).collect();
        let ranked = Ranked::new(10, &edges, None);
        let wrap = Wrap {
            width: Some(420.0),
            room: None,
        };
        let placed = wrap.placed(&ranked, &boxes(10), &edges, GraphDirection::Down, GraphSpacing::NORMAL);
        assert!(placed.bounds().size.width <= 420.0, "{:?}", placed.bounds());
        assert!(placed.nodes[9].top() > placed.nodes[8].bottom());
    }

    #[test]
    fn ranks_are_cut_no_further_than_they_are_seen_larger_for() {
        // one to eight and back to one, on a phone
        let edges: Vec<_> = (1..9).flat_map(|v| [(0, v), (v, 9)]).collect();
        let ranked = Ranked::new(10, &edges, None);
        let wrap = Wrap {
            width: None,
            room: Some(size(432.0, 576.0)),
        };
        let placed = wrap.placed(&ranked, &boxes(10), &edges, GraphDirection::Down, GraphSpacing::NORMAL);
        let mut ranks: Vec<_> = placed.nodes.iter().map(|at| at.top().to_bits()).collect();
        ranks.sort_unstable();
        ranks.dedup();
        assert!(ranks.len() > 3, "the eight are cut");
        assert!(ranks.len() < 10, "but not to one in each");
    }

    #[test]
    fn crossings_are_counted_as_pairs() {
        // two layers of three, wired backward: every pair crosses
        let ranked = Ranked::new(6, &[(0, 5), (1, 4), (2, 3), (0, 3)], None);
        let index: Vec<usize> = vec![0, 1, 2, 0, 1, 2];
        assert_eq!(ranked.crossings(&index), 3);
        assert_eq!(ranked.crossings(&[2, 1, 0, 0, 1, 2]), 1);
    }

    /// `cargo test --release -p sokkel-gpui-graph -- --ignored --nocapture layouts_take`
    #[test]
    #[ignore = "a measurement"]
    fn layouts_take() {
        let ranks_of_ten = |n: usize| {
            (10..n)
                .flat_map(|v| [(v - 10, v), (v / 10 * 10 - 10 + (v * 7) % 10, v)])
                .collect()
        };
        let to_last = |n: usize| {
            (1..n)
                .map(|v| (v - 1, v))
                .chain((0..n - 2).map(|v| (v, n - 1)))
                .collect()
        };
        let fan = |n: usize| (1..n).map(|v| (0, v)).collect();
        let shapes: [(&str, usize, Vec<(usize, usize)>); 6] = [
            ("ranks of ten", 1_000, ranks_of_ten(1_000)),
            ("ranks of ten", 2_000, ranks_of_ten(2_000)),
            ("all to the last", 100, to_last(100)),
            ("all to the last", 2_000, to_last(2_000)),
            ("a fan", 2_000, fan(2_000)),
            (
                "every step to one in three before",
                200,
                (0..200)
                    .flat_map(|v| (0..v).filter(|u| u % 3 == 0).map(move |u| (u, v)))
                    .collect(),
            ),
        ];
        for (name, n, edges) in shapes {
            let began = std::time::Instant::now();
            let ranked = Ranked::new(n, &edges, None);
            let ordered = began.elapsed();
            ranked.placed(&boxes(n), GraphDirection::Right, GraphSpacing::NORMAL);
            println!("{n} {name}: {ordered:?} to order, {:?} in all", began.elapsed());
        }
    }

    #[test]
    fn a_long_edge_runs_straight_and_its_target_stands_level_with_it() {
        // services calling on stores, the last store calling back on one before it
        let mut sizes = vec![size(122.0, 44.0); 5];
        sizes.extend([size(130.0, 44.0); 3]);
        let edges = [(0, 1), (1, 5), (1, 6), (1, 7), (2, 5), (2, 6), (3, 5), (4, 5), (7, 6)];
        let placed = layout(&sizes, &edges, GraphDirection::Right, GraphSpacing::NORMAL);
        let (api, storage, search) = (placed.nodes[1], placed.nodes[6], placed.nodes[7]);
        assert!(
            search.left() > storage.right(),
            "the store calling back stands a rank on"
        );
        assert!(
            (search.center().y - api.center().y).abs() < 4.0,
            "level with the one calling on it"
        );
        assert!(
            storage.center().y > api.center().y,
            "the long edge passes above what it skips"
        );
        assert_eq!(placed.nodes[0].center().y, api.center().y, "a lone caller stands level");
    }
}
