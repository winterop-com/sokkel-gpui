//! The data of an edge, the path of its line, and the paint of that line.

use gpui::{Bounds, Hsla, PathBuilder, Pixels, Point, SharedString, Window, point, px};
use sokkel_gpui::{Tokens, mix_oklab};

use crate::layout::GraphDirection;

/// An arrowhead's length, and how far a loop swings out from its node.
const ARROW: f32 = 7.0;
const LOOP: f32 = 36.0;
/// The dashes of a line not taken, and of one data flows along.
const DASHES: (f32, f32) = (4.0, 4.0);
const FLOW: (f32, f32) = (6.0, 5.0);
/// And of a connection still being drawn.
const PENDING: (f32, f32) = (5.0, 4.0);
/// How many lines a turned bend and a curve are drawn with.
const BEND_LINES: usize = 6;
const CURVE_LINES: usize = 32;
/// How far past the canvas an edge is still drawn, so neither its width nor its arrow is cut.
const EDGE_ROOM: f32 = 16.0;

/// The path of the edges between ranks: right-angled steps with rounded corners, straight lines, or
/// curves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GraphRouting {
    #[default]
    Orthogonal,
    Polyline,
    Splines,
}

/// How visible an edge is, compared with the others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EdgeTone {
    #[default]
    Plain,
    /// A path that is not used yet, as a dashed line.
    Quiet,
    /// The current path, as a darker line.
    Strong,
}

/// The motion along an edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeMotion {
    /// Dashes that move to the target.
    Flowing,
    /// The same line without motion, for reduced motion.
    Lit,
    /// One brighter pulse that then fades.
    Pulse,
}

/// An edge from one node to another, by their codes.
#[derive(Clone, Debug, PartialEq)]
pub struct GraphLink {
    pub source: SharedString,
    pub target: SharedString,
    pub label: Option<SharedString>,
    pub tone: EdgeTone,
    /// The state whose color the line gets. It is the last state of its source.
    pub tint: Option<SharedString>,
    pub motion: Option<EdgeMotion>,
    /// Whether the line is dashed, for any tone. By default, only a quiet edge is dashed.
    pub dashed: Option<bool>,
    pub arrow: bool,
}

impl GraphLink {
    pub fn new(source: impl Into<SharedString>, target: impl Into<SharedString>) -> Self {
        Self {
            source: source.into(),
            target: target.into(),
            label: None,
            tone: EdgeTone::Plain,
            tint: None,
            motion: None,
            dashed: None,
            arrow: false,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn tone(mut self, tone: EdgeTone) -> Self {
        self.tone = tone;
        self
    }

    pub fn tint(mut self, status: impl Into<SharedString>) -> Self {
        self.tint = Some(status.into());
        self
    }

    pub fn motion(mut self, motion: EdgeMotion) -> Self {
        self.motion = Some(motion);
        self
    }

    pub fn dashed(mut self, dashed: bool) -> Self {
        self.dashed = Some(dashed);
        self
    }

    /// Adds an arrowhead at the target.
    pub fn arrow(mut self) -> Self {
        self.arrow = true;
        self
    }
}

fn length(a: Point<f32>, b: Point<f32>) -> f32 {
    (b.x - a.x).hypot(b.y - a.y)
}

fn between(a: Point<f32>, b: Point<f32>, share: f32) -> Point<f32> {
    point(a.x + (b.x - a.x) * share, a.y + (b.y - a.y) * share)
}

/// Where edges leave a box (`out`) or come into it.
pub(crate) fn port_of(node: &Bounds<f32>, direction: GraphDirection, out: bool) -> Point<f32> {
    let middle = node.center();
    match (direction, out) {
        (GraphDirection::Down, true) => point(middle.x, node.bottom()),
        (GraphDirection::Down, false) => point(middle.x, node.top()),
        (GraphDirection::Right, true) => point(node.right(), middle.y),
        (GraphDirection::Right, false) => point(node.left(), middle.y),
    }
}

/// A route between two boxes the layout gave none, as one moved by hand: out of the source's far
/// side and into the target's near side, through two points halfway along.
pub(crate) fn rough_route(source: &Bounds<f32>, target: &Bounds<f32>, direction: GraphDirection) -> Vec<Point<f32>> {
    let (start, end) = (port_of(source, direction, true), port_of(target, direction, false));
    let middle = between(start, end, 0.5);
    let (a, b) = match direction {
        GraphDirection::Down => (point(start.x, middle.y), point(end.x, middle.y)),
        GraphDirection::Right => (point(middle.x, start.y), point(middle.x, end.y)),
    };
    vec![start, a, b, end]
}

/// The middle of a line, by length.
pub(crate) fn midpoint(line: &[Point<f32>]) -> Point<f32> {
    let mut left = line.windows(2).map(|w| length(w[0], w[1])).sum::<f32>() / 2.0;
    for w in line.windows(2) {
        let run = length(w[0], w[1]);
        if left <= run {
            return between(w[0], w[1], if run == 0.0 { 0.0 } else { left / run });
        }
        left -= run;
    }
    line.last().copied().unwrap_or_default()
}

/// A right-angled route's points as the line drawn along them, `bend` the radius its corners turn
/// on.
pub(crate) fn line_of(
    route: &[Point<f32>],
    routing: GraphRouting,
    direction: GraphDirection,
    bend: f32,
) -> Vec<Point<f32>> {
    if route.len() < 3 {
        return route.to_vec();
    }
    match routing {
        GraphRouting::Orthogonal => turned(route, bend),
        GraphRouting::Polyline => stations(route),
        GraphRouting::Splines => {
            let stations = stations(route);
            let mut line = vec![stations[0]];
            for w in stations.windows(2) {
                let (from, to) = (w[0], w[1]);
                let middle = between(from, to, 0.5);
                let (one, two) = match direction {
                    GraphDirection::Right => (point(middle.x, from.y), point(middle.x, to.y)),
                    GraphDirection::Down => (point(from.x, middle.y), point(to.x, middle.y)),
                };
                line.extend(curve(from, one, two, to));
            }
            line
        }
    }
}

/// A route without the steps it takes sideways next to its ends: the ends, and where it passes the
/// ranks between them.
fn stations(route: &[Point<f32>]) -> Vec<Point<f32>> {
    let last = route.len() - 1;
    let kept = route
        .iter()
        .enumerate()
        .filter(|(nth, _)| *nth != 1 && *nth != last - 1);
    kept.map(|(_, at)| *at).collect()
}

fn turned(route: &[Point<f32>], bend: f32) -> Vec<Point<f32>> {
    let mut line = vec![route[0]];
    for w in route.windows(3) {
        let (before, corner, after) = (w[0], w[1], w[2]);
        let (a, b) = (length(before, corner), length(corner, after));
        let inward = bend.min(a / 2.0).min(b / 2.0);
        if inward <= 0.0 {
            line.push(corner);
            continue;
        }
        let (from, to) = (between(corner, before, inward / a), between(corner, after, inward / b));
        line.extend((0..=BEND_LINES).map(|k| {
            let u = k as f32 / BEND_LINES as f32;
            between(between(from, corner, u), between(corner, to, u), u)
        }));
    }
    line.push(route[route.len() - 1]);
    line
}

/// A cubic curve as short lines, its start left out.
fn curve(a: Point<f32>, one: Point<f32>, two: Point<f32>, b: Point<f32>) -> impl Iterator<Item = Point<f32>> {
    (1..=CURVE_LINES).map(move |k| {
        let u = k as f32 / CURVE_LINES as f32;
        let (p, q, r) = (between(a, one, u), between(one, two, u), between(two, b, u));
        between(between(p, q, u), between(q, r, u), u)
    })
}

/// The loop of an edge that comes back to its own node, over its top or round its right side, and
/// where its label stands.
pub(crate) fn loop_of(node: &Bounds<f32>, direction: GraphDirection) -> (Vec<Point<f32>>, Point<f32>) {
    let (from, to) = (port_of(node, direction, true), port_of(node, direction, false));
    let (one, two, label) = match direction {
        GraphDirection::Down => {
            let side = from.x.max(to.x) + LOOP * 2.0;
            let label = point(side - LOOP / 2.0, (from.y + to.y) / 2.0);
            (point(side, from.y + LOOP), point(side, to.y - LOOP), label)
        }
        GraphDirection::Right => {
            let top = from.y.min(to.y) - LOOP * 1.6;
            let label = point((from.x + to.x) / 2.0, top + LOOP * 0.4);
            (point(from.x + LOOP, top), point(to.x - LOOP, top), label)
        }
    };
    let line = std::iter::once(from).chain(curve(from, one, two, to)).collect();
    (line, label)
}

/// The line of a connection being drawn from a port to the pointer: it bends out of the port's
/// side, and swings round when the pointer is behind it.
pub(crate) fn connection(
    from: Point<f32>,
    to: Point<f32>,
    direction: GraphDirection,
    outward: bool,
) -> Vec<Point<f32>> {
    let sign = if outward { 1.0 } else { -1.0 };
    let leave = match direction {
        GraphDirection::Down => point(0.0, sign),
        GraphDirection::Right => point(sign, 0.0),
    };
    let along = (to.x - from.x) * leave.x + (to.y - from.y) * leave.y;
    let reach = if along >= 0.0 {
        along / 2.0
    } else {
        6.25 * (-along).sqrt()
    };
    let one = point(from.x + leave.x * reach, from.y + leave.y * reach);
    let two = point(to.x - leave.x * reach, to.y - leave.y * reach);
    std::iter::once(from).chain(curve(from, one, two, to)).collect()
}

/// How far a point is from a line.
pub(crate) fn distance_to(line: &[Point<f32>], at: Point<f32>) -> f32 {
    let to = |w: &[Point<f32>]| {
        let run = point(w[1].x - w[0].x, w[1].y - w[0].y);
        let square = run.x * run.x + run.y * run.y;
        let along = (at.x - w[0].x) * run.x + (at.y - w[0].y) * run.y;
        let share = if square > 0.0 {
            (along / square).clamp(0.0, 1.0)
        } else {
            0.0
        };
        length(between(w[0], w[1], share), at)
    };
    line.windows(2).map(to).fold(f32::INFINITY, f32::min)
}

/// The stretch of the run from `a` to `b` that lies in `room`, as shares of it.
fn within(a: Point<f32>, b: Point<f32>, room: &Bounds<f32>) -> Option<(f64, f64)> {
    let (mut from, mut to) = (0.0f64, 1.0f64);
    let sides = [
        (a.x, b.x, room.left(), room.right()),
        (a.y, b.y, room.top(), room.bottom()),
    ];
    for (a, b, low, high) in
        sides.map(|(a, b, low, high)| (f64::from(a), f64::from(b), f64::from(low), f64::from(high)))
    {
        if a == b {
            if a < low || a > high {
                return None;
            }
            continue;
        }
        let (one, two) = ((low - a) / (b - a), (high - a) / (b - a));
        (from, to) = (from.max(one.min(two)), to.min(one.max(two)));
    }
    // a place that is no number is nowhere
    (from < to).then_some((from, to))
}

/// What of `line` lies in `room`, in the pieces it is drawn in: whole, or cut into dashes `on` long
/// with `off` between them, moved `shift` along it.
fn pieces(line: &[Point<f32>], dash: Option<(f32, f32)>, shift: f32, room: &Bounds<f32>) -> Vec<Vec<Point<f32>>> {
    let mut all: Vec<Vec<Point<f32>>> = Vec::new();
    // how far along the line a run starts, and where the last piece ended
    let (mut start, mut ended) = (0.0f64, f64::NAN);
    let longest = f64::from(room.size.width + room.size.height);
    for w in line.windows(2) {
        let (a, b) = (w[0], w[1]);
        let run = f64::from(b.x - a.x).hypot(f64::from(b.y - a.y));
        let Some((from, to)) = within(a, b, room).filter(|_| run > 0.0) else {
            start += run;
            continue;
        };
        let (from, to) = (start + from * run, start + to * run);
        if to - from > longest {
            // so far off that no number tells its places apart
            start += run;
            continue;
        }
        let at = |along: f64| {
            let share = (along - start) / run;
            let part = |a: f32, b: f32| (f64::from(a) + f64::from(b - a) * share) as f32;
            point(part(a.x, b.x), part(a.y, b.y))
        };
        let mut piece = |one: f64, two: f64| {
            if two - one < 1e-3 {
                return;
            }
            match all.last_mut().filter(|_| one == start && ended == start) {
                // round the corner from the run before
                Some(last) => last.push(at(two)),
                None => all.push(vec![at(one), at(two)]),
            }
            ended = two;
        };
        match dash.map(|(on, off)| (f64::from(on), f64::from(on + off), f64::from(shift))) {
            None => piece(from, to),
            Some((on, step, shift)) => {
                let first = ((from - shift) / step).floor();
                for nth in 0..=((to - from) / step) as usize + 1 {
                    let one = (first + nth as f64) * step + shift;
                    piece(one.max(from), (one + on).min(to));
                }
            }
        }
        start += run;
    }
    all
}

/// One edge ready to paint, its line in the graph's own points.
#[derive(Clone, Debug)]
pub(crate) struct Stroke {
    pub line: Vec<Point<f32>>,
    pub color: Hsla,
    pub width: f32,
    dash: Option<(f32, f32)>,
    arrow: bool,
}

impl Stroke {
    /// `link` along `line`: `tint` its state's color, `pulse` how far a handover's pulse has
    /// settled, from 0 to 1.
    pub(crate) fn of(
        link: &GraphLink,
        line: Vec<Point<f32>>,
        tint: Option<Hsla>,
        chosen: bool,
        pulse: f32,
        t: &Tokens,
    ) -> Self {
        let (edge, muted, ink) = (
            t.color("graph-edge"),
            t.color("muted-foreground"),
            t.color("foreground"),
        );
        let resting = mix_oklab(edge, muted, 0.7);
        let (mut color, mut width) = match (link.motion, link.tone) {
            _ if chosen => (ink, 2.25),
            (Some(EdgeMotion::Flowing | EdgeMotion::Lit), _) => (mix_oklab(ink, edge, 0.75), 2.0),
            (_, EdgeTone::Strong) => (muted, 1.75),
            _ => (tint.map_or(resting, |tint| mix_oklab(tint, resting, 0.35)), 1.4),
        };
        if link.motion == Some(EdgeMotion::Pulse) && pulse < 1.0 {
            color = mix_oklab(color, ink, pulse);
            width = 3.0 + (width - 3.0) * pulse;
        }
        let dash = if link.motion == Some(EdgeMotion::Flowing) {
            Some(FLOW)
        } else {
            link.dashed.unwrap_or(link.tone == EdgeTone::Quiet).then_some(DASHES)
        };
        Self {
            line,
            color,
            width,
            dash,
            arrow: link.arrow,
        }
    }

    /// A connection still being drawn.
    pub(crate) fn pending(line: Vec<Point<f32>>, color: Hsla) -> Self {
        Self {
            line,
            color,
            width: 2.0,
            dash: Some(PENDING),
            arrow: false,
        }
    }

    /// A plain line.
    pub(crate) fn plain(line: Vec<Point<f32>>, color: Hsla, width: f32) -> Self {
        Self {
            line,
            color,
            width,
            dash: None,
            arrow: false,
        }
    }

    pub(crate) fn dashed(mut self, dashed: bool) -> Self {
        self.dash = dashed.then_some(DASHES);
        self
    }

    pub(crate) fn arrow(mut self, arrow: bool) -> Self {
        self.arrow = arrow;
        self
    }

    /// Paints what lies in `room` of it, `zoom` times as large with the graph's origin at `at`;
    /// `flow` is how far, from 0 to 1, flowing dashes have moved toward the next one's place.
    pub(crate) fn paint(&self, room: Bounds<Pixels>, at: Point<Pixels>, zoom: f32, flow: f32, window: &mut Window) {
        let shown = Bounds::new((room.origin - at).map(f32::from), room.size.map(f32::from));
        let shown = Bounds::new(shown.origin / zoom, shown.size / zoom).dilate(EDGE_ROOM);
        let shift = match self.dash {
            Some(dash) if dash == FLOW => flow * (dash.0 + dash.1),
            _ => 0.0,
        };
        let lines = pieces(&self.line, self.dash, shift, &shown);
        if lines.is_empty() {
            return;
        }
        let on_screen = |p: &Point<f32>| at + point(px(p.x * zoom), px(p.y * zoom));
        let mut path = PathBuilder::stroke(px(self.width * zoom));
        for line in &lines {
            path.move_to(on_screen(&line[0]));
            for next in &line[1..] {
                path.line_to(on_screen(next));
            }
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, self.color);
        }
        if self.arrow && self.line.last().is_some_and(|tip| shown.contains(tip)) {
            let points = self.arrowhead().map(|p| on_screen(&p));
            let mut head = PathBuilder::fill();
            head.add_polygon(&points, true);
            if let Ok(head) = head.build() {
                window.paint_path(head, self.color);
            }
        }
    }

    /// The arrowhead at the line's end, pointing the way the line last ran.
    fn arrowhead(&self) -> [Point<f32>; 3] {
        let tip = self.line[self.line.len() - 1];
        let before = self.line.iter().rev().copied();
        let from = before.into_iter().find(|p| length(*p, tip) > 0.5).unwrap_or(tip);
        let run = length(from, tip).max(1.0);
        let (ux, uy) = ((tip.x - from.x) / run, (tip.y - from.y) / run);
        let base = point(tip.x - ux * ARROW, tip.y - uy * ARROW);
        let half = ARROW / 2.0;
        [
            tip,
            point(base.x - uy * half, base.y + ux * half),
            point(base.x + uy * half, base.y - ux * half),
        ]
    }
}

#[cfg(test)]
mod tests {
    use gpui::size;

    use super::*;

    fn node(x: f32, y: f32) -> Bounds<f32> {
        Bounds::new(point(x, y), size(100.0, 40.0))
    }

    #[test]
    fn a_rough_route_leaves_one_box_and_comes_into_the_next() {
        let route = rough_route(&node(0.0, 0.0), &node(200.0, 100.0), GraphDirection::Right);
        assert_eq!(route[0], point(100.0, 20.0));
        assert_eq!(route[3], point(200.0, 120.0));
        assert_eq!((route[1].x, route[2].x), (150.0, 150.0));
        assert_eq!(midpoint(&route), point(150.0, 70.0));
    }

    #[test]
    fn a_bend_turns_inside_its_corner() {
        let route = [point(0.0, 0.0), point(50.0, 0.0), point(50.0, 50.0)];
        let line = turned(&route, 6.0);
        assert_eq!((line[1], line[line.len() - 2]), (point(44.0, 0.0), point(50.0, 6.0)));
        assert!(!line.contains(&route[1]));
        assert_eq!(turned(&route, 0.0), route);
    }

    #[test]
    fn straight_and_curved_edges_leave_out_the_steps_sideways() {
        let next = rough_route(&node(0.0, 0.0), &node(200.0, 100.0), GraphDirection::Right);
        let line = |route: &[Point<f32>], routing| line_of(route, routing, GraphDirection::Right, 6.0);
        assert_eq!(line(&next, GraphRouting::Polyline), [next[0], next[3]]);
        let curve = line(&next, GraphRouting::Splines);
        assert!(
            (curve[1].y - next[0].y).abs() < 2.0,
            "it leaves along the ranks: {:?}",
            curve[1]
        );
        // past one rank between
        let xs = [0.0, 20.0, 20.0, 80.0, 80.0, 100.0];
        let ys = [0.0, 0.0, 30.0, 30.0, 60.0, 60.0];
        let long: Vec<_> = xs.into_iter().zip(ys).map(|(x, y)| point(x, y)).collect();
        assert_eq!(
            line(&long, GraphRouting::Polyline),
            [long[0], long[2], long[3], long[5]]
        );
    }

    #[test]
    fn an_edge_is_pressed_by_its_nearest_line() {
        let line = [point(0.0, 0.0), point(50.0, 0.0), point(50.0, 50.0)];
        assert_eq!(distance_to(&line, point(25.0, 4.0)), 4.0);
        assert_eq!(distance_to(&line, point(53.0, 30.0)), 3.0);
        assert_eq!(distance_to(&line, point(50.0, 60.0)), 10.0);
    }

    #[test]
    fn a_connection_leaves_by_its_ports_side() {
        let line = connection(point(0.0, 0.0), point(-100.0, 0.0), GraphDirection::Right, true);
        assert!(line[1].x > 0.0, "it swings out before it turns back: {:?}", line[1]);
        assert_eq!(line[line.len() - 1], point(-100.0, 0.0));
    }

    /// Room for everything a test draws.
    fn all() -> Bounds<f32> {
        Bounds::new(point(-1e3, -1e3), size(2e3, 2e3))
    }

    #[test]
    fn dashes_go_round_corners_and_move_along() {
        let line = [point(0.0, 0.0), point(6.0, 0.0), point(6.0, 20.0)];
        let still = pieces(&line, Some((4.0, 4.0)), 0.0, &all());
        assert_eq!(still[0], [point(0.0, 0.0), point(4.0, 0.0)]);
        assert_eq!(still[1][0], point(6.0, 2.0));
        let moved = pieces(&line, Some((4.0, 4.0)), 2.0, &all());
        assert_eq!(moved[0], [point(2.0, 0.0), point(6.0, 0.0)]);
        let round = pieces(&line, Some((4.0, 4.0)), 4.0, &all());
        assert_eq!(round[0], [point(4.0, 0.0), point(6.0, 0.0), point(6.0, 2.0)]);
        let long: f32 = still
            .iter()
            .flat_map(|d| d.windows(2))
            .map(|w| length(w[0], w[1]))
            .sum();
        assert!((long - 14.0).abs() < 0.01, "{still:?}");
        assert_eq!(pieces(&line, None, 0.0, &all()), [line]);
    }

    #[test]
    fn an_edge_far_past_the_canvas_is_cut_to_it() {
        let room = Bounds::new(point(0.0, 0.0), size(800.0, 600.0));
        for far in [1e6, 1e9, 1e17, 1e30, f32::INFINITY, f32::NAN] {
            for dash in [None, Some(DASHES), Some(FLOW)] {
                let lines = [
                    [point(10.0, 10.0), point(far, 10.0)],
                    [point(-far, 10.0), point(10.0, 10.0)],
                    [point(-far, 700.0), point(far, 700.0)],
                    [point(far, far), point(-far, -far)],
                ];
                for line in lines {
                    let count = pieces(&line, dash, 3.0, &room).len();
                    assert!(count <= 1_010 / 8 + 2, "{count} pieces of {line:?}");
                }
            }
        }
        let line = [point(10.0, 10.0), point(1e9, 10.0)];
        assert_eq!(pieces(&line, Some(DASHES), 0.0, &room).len(), 99);
        assert!(pieces(&[point(0.0, 700.0), point(1e9, 700.0)], Some(DASHES), 0.0, &room).is_empty());
    }

    #[test]
    fn a_loop_leaves_and_comes_back() {
        let (line, label) = loop_of(&node(0.0, 100.0), GraphDirection::Right);
        assert_eq!(
            (line[0], line[line.len() - 1]),
            (point(100.0, 120.0), point(0.0, 120.0))
        );
        assert!(label.y < 100.0);
    }
}
