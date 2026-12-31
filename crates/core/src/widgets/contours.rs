//! Contours (sokkel-ui `Contours`): art for the brand pane of a sign-in screen, for a service about places. It is a map
//! of a few hills from a seed, with one bright line around the summit. It does not move.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{App, Hsla, Point, SharedString, Window, canvas, point, prelude::*};

use super::flow_lines::{HIGH, WIDE, seeded};
use super::street_route::Pen;
use crate::tokens;

/// How far the lines go past the map's edges, so none ends inside a box that cuts the map.
const REACH: f64 = 120.0;
/// The step of the grid on which the heights are read.
const CELL: f64 = 10.0;
/// The step of the light lines behind the map.
const GRID: usize = 80;

type Line = Vec<Point<f32>>;

/// The lines of each level, from the lowest to the highest.
#[derive(Debug, PartialEq)]
struct Map {
    levels: Vec<Vec<Line>>,
    /// The level whose line is around the summit.
    lit: usize,
    summit: Point<f32>,
}

struct Hill {
    at: (f64, f64),
    spread: (f64, f64),
    angle: f64,
    height: f64,
}

/// An edge of the grid: the corner at its start, and whether it goes down.
type Edge = (usize, usize, bool);

/// The heights of the grid, by rows.
struct Heights(Vec<Vec<f64>>);

impl Heights {
    /// The place where the edge has the height `level`.
    fn crossing(&self, (row, column, down): Edge, level: f64) -> Point<f32> {
        let from = self.0[row][column];
        let to = self.0[row + usize::from(down)][column + usize::from(!down)];
        let along = CELL * (level - from) / (to - from);
        let (x, y) = (-REACH + column as f64 * CELL, -REACH + row as f64 * CELL);
        match down {
            true => point(x as f32, (y + along) as f32),
            false => point((x + along) as f32, y as f32),
        }
    }

    /// The lines at the height `level`. Marching squares cut each cell, and the cuts that share an edge are one line.
    fn lines(&self, level: f64) -> Vec<Line> {
        let mut cuts: Vec<[Edge; 2]> = Vec::new();
        for row in 0..self.0.len() - 1 {
            for column in 0..self.0[row].len() - 1 {
                let over = |row: usize, column: usize| usize::from(self.0[row][column] > level);
                let shape = over(row, column) << 3
                    | over(row, column + 1) << 2
                    | over(row + 1, column + 1) << 1
                    | over(row + 1, column);
                let (north, south) = ((row, column, false), (row + 1, column, false));
                let (west, east) = ((row, column, true), (row, column + 1, true));
                match shape {
                    1 | 14 => cuts.push([west, south]),
                    2 | 13 => cuts.push([south, east]),
                    3 | 12 => cuts.push([west, east]),
                    4 | 11 => cuts.push([north, east]),
                    6 | 9 => cuts.push([north, south]),
                    7 | 8 => cuts.push([west, north]),
                    5 => cuts.extend([[west, north], [south, east]]),
                    10 => cuts.extend([[west, south], [north, east]]),
                    _ => {}
                }
            }
        }
        joined(&cuts)
            .into_iter()
            .map(|line| line.into_iter().map(|edge| self.crossing(edge, level)).collect())
            .collect()
    }
}

/// The cuts as long lines. An edge is in one cut or two. A line that ends where it starts is a loop.
fn joined(cuts: &[[Edge; 2]]) -> Vec<Vec<Edge>> {
    let mut at: HashMap<Edge, Vec<usize>> = HashMap::new();
    for (index, cut) in cuts.iter().enumerate() {
        for edge in cut {
            at.entry(*edge).or_default().push(index);
        }
    }
    let mut used = vec![false; cuts.len()];
    let mut follow = |line: &mut Vec<Edge>| {
        while let Some(last) = line.last().copied()
            && let Some(next) = at[&last].iter().copied().find(|cut| !used[*cut])
        {
            used[next] = true;
            let [one, other] = cuts[next];
            line.push(if one == last { other } else { one });
        }
    };
    let mut lines = Vec::new();
    for cut in cuts {
        let mut line = vec![cut[0]];
        follow(&mut line);
        // the rest of an open line is on the other side of where it began
        line.reverse();
        follow(&mut line);
        if line.len() > 1 {
            lines.push(line);
        }
    }
    lines
}

/// A few soft hills on a small slope, the highest in the middle of the map. The numbers are drawn in sokkel-ui's order,
/// so a seed is the same map there.
fn map(seed: u32, levels: usize, hills: usize) -> Map {
    let (wide, high) = (f64::from(WIDE), f64::from(HIGH));
    let levels = levels.max(1);
    let mut random = seeded(seed);
    let hills: Vec<Hill> = (0..hills.max(1))
        .map(|index| {
            let first = index == 0;
            let mut within = |from: f64, by: f64| from + random() * by;
            Hill {
                at: match first {
                    true => (wide * within(0.38, 0.24), high * within(0.36, 0.28)),
                    false => (wide * within(0.0, 1.0), high * within(0.0, 1.0)),
                },
                spread: (
                    within(90.0, if first { 120.0 } else { 160.0 }),
                    within(80.0, if first { 100.0 } else { 140.0 }),
                ),
                angle: within(0.0, std::f64::consts::PI),
                height: if first { 1.0 } else { within(0.3, 0.45) },
            }
        })
        .collect();
    let tilt = ((random() - 0.5) * 0.4, (random() - 0.5) * 0.4);
    let height = |x: f64, y: f64| {
        let over = |hill: &Hill| {
            let (dx, dy) = (x - hill.at.0, y - hill.at.1);
            let (sin, cos) = hill.angle.sin_cos();
            let u = (dx * cos + dy * sin) / hill.spread.0;
            let v = (dy * cos - dx * sin) / hill.spread.1;
            hill.height * (-(u * u + v * v)).exp()
        };
        hills.iter().map(over).sum::<f64>() + tilt.0 * (x / wide - 0.5) + tilt.1 * (y / high - 0.5)
    };
    let along = |length: f64| (0..=((length + 2.0 * REACH) / CELL).ceil() as usize).map(|at| -REACH + at as f64 * CELL);
    let grid: Vec<Vec<f64>> = along(high)
        .map(|y| along(wide).map(|x| height(x, y)).collect())
        .collect();
    let (mut low, mut top, mut summit) = (f64::MAX, f64::MIN, (0, 0));
    for (row, heights) in grid.iter().enumerate() {
        for (column, value) in heights.iter().enumerate() {
            low = low.min(*value);
            if *value > top {
                (top, summit) = (*value, (row, column));
            }
        }
    }
    let span = if top > low { top - low } else { 1.0 };
    let cuts: Vec<f64> = (1..=levels)
        .map(|nth| low + span * nth as f64 / (levels + 1) as f64)
        .collect();
    // the bright line is around the summit alone: above the top of each other hill, and near under the summit
    let others = hills[1..].iter().map(|hill| height(hill.at.0, hill.at.1));
    let others = others.fold(f64::MIN, f64::max);
    let under = cuts.iter().rposition(|cut| *cut < top - span * 0.12);
    let alone = cuts.iter().position(|cut| *cut > others + span * 0.03 && *cut < top);
    let grid = Heights(grid);
    Map {
        levels: cuts.iter().map(|cut| grid.lines(*cut)).collect(),
        lit: alone.max(under).unwrap_or_default(),
        summit: point(
            (-REACH + summit.1 as f64 * CELL) as f32,
            (-REACH + summit.0 as f64 * CELL) as f32,
        ),
    }
}

/// The map, which fills its container to the edges. The lines are stronger near the tops.
#[derive(IntoElement)]
pub struct Contours {
    seed: u32,
    levels: usize,
    hills: usize,
    lit: bool,
    grid: bool,
    color: Option<Hsla>,
}

impl Contours {
    pub fn new() -> Self {
        Self {
            seed: 9,
            levels: 9,
            hills: 4,
            lit: true,
            grid: true,
            color: None,
        }
    }

    /// The seed of the map. The same seed always gives the same map.
    pub fn seed(mut self, seed: u32) -> Self {
        self.seed = seed;
        self
    }

    /// The number of heights that have a line. The minimum is one.
    pub fn levels(mut self, count: usize) -> Self {
        self.levels = count;
        self
    }

    /// The number of hills. The minimum is one, and the highest is in the middle.
    pub fn hills(mut self, count: usize) -> Self {
        self.hills = count;
        self
    }

    /// Whether the line around the summit is bright, with a dot on the summit.
    pub fn lit(mut self, lit: bool) -> Self {
        self.lit = lit;
        self
    }

    /// Whether a light grid shows behind the lines.
    pub fn grid(mut self, grid: bool) -> Self {
        self.grid = grid;
        self
    }

    /// The color of the bright line, in place of the theme's primary color.
    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = Some(color.into());
        self
    }
}

impl Default for Contours {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for Contours {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (seed, levels, hills) = (self.seed, self.levels, self.hills);
        // the page around it can be drawn again for each key, and the map stays the same
        let key = SharedString::from(format!("contours {seed} {levels} {hills}"));
        let map = window.use_keyed_state(key, cx, |_, _| Rc::new(map(seed, levels, hills)));
        let map = map.read(cx).clone();
        let line = t.color("border");
        let ink = self.color.unwrap_or_else(|| t.color("primary"));
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                Pen::fill(bounds, window, |pen, window| {
                    if self.grid {
                        draw_grid(pen, line.opacity(0.4), window);
                    }
                    map.draw(pen, line, self.lit.then_some(ink), window);
                });
            },
        )
        .size_full()
    }
}

fn draw_grid(pen: &Pen, ink: Hsla, window: &mut Window) {
    for x in (0..=WIDE as usize).step_by(GRID) {
        let ends = [-HIGH, 2.0 * HIGH].map(|y| point(x as f32, y));
        pen.line(&ends, 1.0, ink, window);
    }
    for y in (0..=HIGH as usize).step_by(GRID) {
        let ends = [-WIDE, 2.0 * WIDE].map(|x| point(x, y as f32));
        pen.line(&ends, 1.0, ink, window);
    }
}

impl Map {
    /// Draws the lines in `line`, and the one around the summit in `lit` if there is such a color.
    fn draw(&self, pen: &Pen, line: Hsla, lit: Option<Hsla>, window: &mut Window) {
        let count = self.levels.len() as f32;
        for (index, lines) in self.levels.iter().enumerate() {
            if lit.is_some() && index == self.lit {
                continue;
            }
            let width = if index % 3 == 2 { 2.0 } else { 1.25 };
            let ink = line.opacity(0.45 + 0.55 * (index + 1) as f32 / count);
            for points in lines {
                pen.line(points, width, ink, window);
            }
        }
        let Some(ink) = lit else { return };
        for (width, ink) in [(8.0, ink.opacity(0.15)), (2.5, ink)] {
            for points in &self.levels[self.lit] {
                pen.line(points, width, ink, window);
            }
        }
        pen.disc(self.summit, 16.0, ink.opacity(0.15), window);
        pen.disc(self.summit, 6.0, ink, window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn long(lines: &[Line]) -> f32 {
        let step = |pair: &[Point<f32>]| (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y);
        lines.iter().flat_map(|line| line.windows(2)).map(step).sum()
    }

    #[test]
    fn a_seed_is_the_same_map_as_in_sokkel_ui() {
        // the bright level, the summit, and the number of cuts and the length of each level, from sokkel-ui's own code
        let webs = [
            (
                9,
                7,
                (310.0, 320.0),
                [208, 244, 208, 180, 154, 126, 84, 66, 44],
                [1631, 1914, 1617, 1400, 1206, 998, 696, 521, 350],
            ),
            (
                17,
                7,
                (400.0, 240.0),
                [181, 276, 212, 166, 128, 102, 82, 66, 46],
                [1347, 2116, 1657, 1307, 1032, 829, 666, 515, 348],
            ),
            (
                33,
                8,
                (370.0, 300.0),
                [244, 349, 322, 272, 220, 166, 140, 102, 36],
                [1872, 2721, 2526, 2130, 1708, 1338, 1136, 782, 286],
            ),
        ];
        for (seed, lit, (x, y), cuts, lengths) in webs {
            let ours = map(seed, 9, 4);
            assert_eq!((ours.lit, ours.summit), (lit, point(x, y)));
            for (lines, (cuts, length)) in ours.levels.iter().zip(cuts.into_iter().zip(lengths)) {
                assert_eq!(lines.iter().map(|line| line.len() - 1).sum::<usize>(), cuts);
                assert!(
                    (long(lines) - length as f32).abs() < 4.0,
                    "{} for {length}",
                    long(lines)
                );
            }
        }
        let small = map(9, 5, 2);
        assert_eq!((small.lit, small.summit), (4, point(330.0, 340.0)));
    }

    #[test]
    fn a_line_is_a_loop_or_ends_past_the_edges() {
        for seed in 0..40 {
            for line in map(seed, 9, 4).levels.iter().flatten() {
                let ends = [line[0], line[line.len() - 1]];
                let past = |at: &Point<f32>| {
                    at.x <= -REACH as f32
                        || at.y <= -REACH as f32
                        || at.x >= WIDE + REACH as f32
                        || at.y >= HIGH + REACH as f32
                };
                assert!(ends[0] == ends[1] || ends.iter().all(past), "{seed}: {ends:?}");
            }
        }
    }

    #[test]
    fn a_map_has_a_bright_line_for_any_numbers() {
        for seed in 0..60 {
            for (levels, hills) in [(9, 4), (0, 0), (1, 1), (20, 8)] {
                let map = map(seed, levels, hills);
                assert_eq!(map.levels.len(), levels.max(1));
                assert!(!map.levels[map.lit].is_empty());
            }
        }
    }
}
