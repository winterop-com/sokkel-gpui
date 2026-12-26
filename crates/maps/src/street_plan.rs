//! An app's own streets as the background of a map: lines in the app, without tiles or a server.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use gpui::SharedString;

use crate::camera::mercator;
use crate::chart::{Chart, Feature, Kind, RoadClass, StreetName, written};
use crate::geodesy::run_on;
use crate::{Credit, Position, TileId};

/// A street, or a part of one, as positions in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Street {
    class: RoadClass,
    line: Vec<Position>,
    name: SharedString,
    tunnel: bool,
}

impl Street {
    pub fn new(class: RoadClass, line: impl IntoIterator<Item = Position>) -> Self {
        Self {
            class,
            line: line.into_iter().collect(),
            name: SharedString::default(),
            tunnel: false,
        }
    }

    /// The name along the street. Parts that meet and have the same name and class get one name, as
    /// one street.
    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = name.into();
        self
    }

    /// Draws the street below all other streets.
    pub fn tunnel(mut self) -> Self {
        self.tunnel = true;
        self
    }
}

/// The streets of a full city, for [`Basemap::street_plan`](crate::Basemap::street_plan). Make it
/// one time and clone it. A clone is the same plan, but a new plan is drawn again.
#[derive(Clone, Debug)]
pub struct StreetPlan {
    held: Arc<Plan>,
    credits: Vec<Credit>,
}

#[derive(Debug)]
struct Plan {
    nth: u64,
    /// The plainest first and tunnels under all, as they are drawn.
    roads: Vec<Line>,
    named: Vec<Line>,
    /// The named ones joined, once somebody asks.
    joined: OnceLock<Vec<Line>>,
}

/// A line on the world's square, 0 to 1 from its top left, and past 1 across the date line.
#[derive(Clone, Debug)]
struct Line {
    kind: Kind,
    class: RoadClass,
    name: SharedString,
    points: Vec<(f64, f64)>,
    /// Left, top, right, bottom.
    extent: [f64; 4],
}

impl Line {
    fn new(kind: Kind, class: RoadClass, name: SharedString, points: Vec<(f64, f64)>) -> Self {
        let extent = points
            .iter()
            .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |[l, t, r, b], (x, y)| {
                [l.min(*x), t.min(*y), r.max(*x), b.max(*y)]
            });
        Self {
            kind,
            class,
            name,
            points,
            extent,
        }
    }

    /// Its points in a tile, 0 to 1 from the top left, when it comes within `past` of it.
    fn on(&self, id: TileId, past: f64) -> impl Iterator<Item = Vec<[f32; 2]>> + use<'_> {
        let across = f64::from(1u32 << id.z);
        let (x, y) = (f64::from(id.x), f64::from(id.y));
        let [l, t, r, b] = self.extent.map(|at| at * across);
        // one across the date line is also on the turn of the world before
        let turns = [0.0, across].into_iter().filter(move |turn| {
            l - turn <= x + 1.0 + past && r - turn >= x - past && t <= y + 1.0 + past && b >= y - past
        });
        turns.map(move |turn| {
            let points = self.points.iter();
            points
                .map(|at| [(at.0 * across - turn - x) as f32, (at.1 * across - y) as f32])
                .collect()
        })
    }
}

/// How far past a tile a street is still drawn, in tiles: as wide as the widest there is.
const PAST: f64 = 1.0 / 16.0;
/// The tiles from which on streets and paths are drawn, as those of a service have them.
const STREETS_FROM: u8 = 11;
const PATHS_FROM: u8 = 13;

impl StreetPlan {
    /// A plan from streets. `credit` is the owner of the data, and the map always shows it.
    pub fn new(streets: impl IntoIterator<Item = Street>, credit: Credit) -> Self {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let (mut roads, mut named) = (Vec::new(), Vec::new());
        for street in streets {
            let Some(first) = street.line.first().map(|at| at.1) else {
                continue;
            };
            let whole = street.line.iter().all(|(lat, lon)| lat.is_finite() && lon.is_finite());
            if !whole || street.line.len() < 2 {
                continue;
            }
            // each point the shorter way round from the one before, the first on the earth's own turn
            let mut lon = run_on(0.0, first);
            let points = street.line.iter().map(|at| {
                lon = run_on(lon, at.1);
                mercator((at.0, lon))
            });
            let points: Vec<_> = points.collect();
            let class = street.class;
            let kind = if street.tunnel {
                Kind::Tunnel(class)
            } else {
                Kind::Road(class)
            };
            if let Some(name) = written(&street.name) {
                named.push(Line::new(kind, class, name, points.clone()));
            }
            let mut line = Line::new(kind, class, SharedString::default(), points);
            if line.extent[0] < 0.0 {
                line = shifted(line);
            }
            roads.push(line);
        }
        roads.sort_by_key(|line| line.kind);
        Self {
            held: Arc::new(Plan {
                nth: COUNT.fetch_add(1, Ordering::Relaxed),
                roads,
                named,
                joined: OnceLock::new(),
            }),
            credits: vec![credit],
        }
    }

    /// Adds another credit after the first.
    pub fn credit(mut self, credit: Credit) -> Self {
        self.credits.push(credit);
        self
    }

    pub(crate) fn credits(&self) -> &[Credit] {
        &self.credits
    }

    pub(crate) fn key(&self) -> SharedString {
        format!("plan {}", self.held.nth).into()
    }

    /// What lies in a tile. It goes through all there is, so it is for work off the UI thread.
    pub(crate) fn chart(&self, id: TileId) -> Chart {
        let shown = |class| match class {
            RoadClass::Path => id.z >= PATHS_FROM,
            RoadClass::Street => id.z >= STREETS_FROM,
            RoadClass::Main | RoadClass::Motorway => true,
        };
        let mut chart = Chart::default();
        for line in self.held.roads.iter().filter(|line| shown(line.class)) {
            for points in line.on(id, PAST) {
                chart.features.push(Feature::new(line.kind, vec![points]));
            }
        }
        let joined = self.held.joined.get_or_init(|| joined(&self.held.named));
        for line in joined.iter().filter(|line| shown(line.class)) {
            for points in line.on(id, 0.0) {
                let stretches = StreetName::stretches(line.class, &line.name, &points);
                chart.streets.extend(stretches.into_iter().map(Arc::new));
            }
        }
        chart
    }
}

/// The same line a turn of the world further east, so none begins left of it.
fn shifted(mut line: Line) -> Line {
    line.points.iter_mut().for_each(|at| at.0 += 1.0);
    line.extent[0] += 1.0;
    line.extent[2] += 1.0;
    line
}

/// The pieces of each street put end to end, so a name has room that no one piece has: from a
/// piece on to the one that bends the least from it.
fn joined(pieces: &[Line]) -> Vec<Line> {
    // some four centimeters apart is the same corner
    let corner = |(x, y): (f64, f64)| ((x * 1e9).round() as i64, (y * 1e9).round() as i64);
    let mut meets: HashMap<(&str, RoadClass, (i64, i64)), Vec<usize>> = HashMap::new();
    let ends = |piece: &Line| [piece.points[0], piece.points[piece.points.len() - 1]];
    for (nth, piece) in pieces.iter().enumerate() {
        for end in ends(piece) {
            let at = (piece.name.as_str(), piece.class, corner(end));
            meets.entry(at).or_default().push(nth);
        }
    }
    let mut used = vec![false; pieces.len()];
    let mut streets = Vec::new();
    for (nth, piece) in pieces.iter().enumerate() {
        if std::mem::replace(&mut used[nth], true) {
            continue;
        }
        let mut line = piece.points.clone();
        // on from its end, then turned round and on from its start
        for _ in 0..2 {
            loop {
                let (before, end) = (line[line.len() - 2], line[line.len() - 1]);
                let Some(near) = meets.get(&(piece.name.as_str(), piece.class, corner(end))) else {
                    break;
                };
                let onward = |other: usize| {
                    let mut points = pieces[other].points.clone();
                    if corner(points[0]) != corner(end) {
                        points.reverse();
                    }
                    let straight = along(before, end, points[1]);
                    (other, points, straight)
                };
                let next = near.iter().filter(|other| !used[**other]).map(|other| onward(*other));
                let Some((other, points, straight)) = next.max_by(|a, b| a.2.total_cmp(&b.2)) else {
                    break;
                };
                // a corner of more than sixty degrees is where a name ends
                if straight < 0.5 {
                    break;
                }
                used[other] = true;
                line.extend(&points[1..]);
            }
            line.reverse();
        }
        let line = Line::new(piece.kind, piece.class, piece.name.clone(), line);
        streets.push(if line.extent[0] < 0.0 { shifted(line) } else { line });
    }
    streets
}

/// How straight on a step goes from the one before: 1 when it does not turn, -1 when it goes back.
fn along(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    let ((ux, uy), (vx, vy)) = ((b.0 - a.0, b.1 - a.1), (c.0 - b.0, c.1 - b.1));
    let long = ux.hypot(uy) * vx.hypot(vy);
    if long > 0.0 { (ux * vx + uy * vy) / long } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: Position = (60.4, 5.27);

    fn plan(streets: impl IntoIterator<Item = Street>) -> StreetPlan {
        StreetPlan::new(streets, Credit::new("Tidevann Charts"))
    }

    fn step(east: f64, north: f64) -> Position {
        (AT.0 + north * 1e-3, AT.1 + east * 1e-3)
    }

    /// The tile that holds [`AT`].
    fn tile(z: u8) -> TileId {
        let (x, y) = mercator(AT);
        let across = f64::from(1u32 << z);
        TileId {
            z,
            x: (x * across) as u32,
            y: (y * across) as u32,
        }
    }

    #[test]
    fn pieces_of_a_street_are_named_as_one() {
        let piece = |from: f64, upto: f64| {
            Street::new(RoadClass::Street, [step(from, 0.0), step(upto, 0.0)]).name("Quay Street")
        };
        let side = Street::new(RoadClass::Street, [step(2.0, 0.0), step(2.0, 1.0)]).name("Quay Street");
        let other = Street::new(RoadClass::Street, [step(3.0, 0.0), step(4.0, 0.0)]).name("Mill Lane");
        // out of order, one the wrong way round, one off to the side and one of another name
        let plan = plan([piece(1.0, 2.0), side, piece(3.0, 2.0), piece(0.0, 1.0), other]);
        let streets = joined(&plan.held.named);
        let named: Vec<_> = streets
            .iter()
            .map(|line| (line.name.as_str(), line.points.len()))
            .collect();
        assert_eq!(named, [("Quay Street", 4), ("Quay Street", 2), ("Mill Lane", 2)]);
        // a ring ends where it began
        let ring = [(0.0, 0.0), (1.0, 0.4), (2.0, 0.4), (3.0, 0.0), (0.0, 0.0)];
        let ring = ring.windows(2).map(|pair| {
            let ends = pair.iter().map(|(east, north)| step(*east, *north));
            Street::new(RoadClass::Main, ends).name("Ring")
        });
        assert!(!joined(&self::plan(ring).held.named).is_empty());
    }

    #[test]
    fn a_tile_holds_what_is_near_it_and_is_drawn_there() {
        let line = || [step(-1.0, 0.0), step(1.0, 0.0)];
        let far = Street::new(RoadClass::Main, [step(900.0, 0.0), step(901.0, 0.0)]).name("Far Road");
        let plan = plan([
            Street::new(RoadClass::Main, line()).name("Harbor Road"),
            Street::new(RoadClass::Street, line()),
            Street::new(RoadClass::Path, line()).tunnel(),
            far,
        ]);
        let kinds = |z| -> Vec<Kind> { plan.chart(tile(z)).features.iter().map(|one| one.kind).collect() };
        assert_eq!(kinds(10), [Kind::Road(RoadClass::Main)]);
        let all = [
            Kind::Tunnel(RoadClass::Path),
            Kind::Road(RoadClass::Street),
            Kind::Road(RoadClass::Main),
        ];
        assert_eq!(kinds(14), all);
        let chart = plan.chart(tile(14));
        assert!(chart.streets.iter().all(|one| one.text == "Harbor Road"));
        let inside = chart.streets.iter().flat_map(|one| one.line.iter().flatten());
        assert!(inside.clone().count() > 0 && inside.clone().all(|at| (-1e-3..=1.001).contains(at)));
    }

    #[test]
    fn a_street_across_the_date_line_is_on_both_sides() {
        let plan = plan([
            Street::new(RoadClass::Main, [(60.4, 179.999), (60.4, -179.999)]).name("Date Road"),
            Street::new(RoadClass::Main, [(60.4, -179.999), (60.4, 179.999)]),
        ]);
        let y = (mercator(AT).1 * f64::from(1u32 << 14)) as u32;
        for x in [0, (1 << 14) - 1] {
            let chart = plan.chart(TileId { z: 14, x, y });
            assert_eq!((chart.features.len(), chart.streets.len()), (2, 1), "at {x}");
        }
        assert!(plan.chart(TileId { z: 14, x: 8000, y }).features.is_empty());
    }

    /// `cargo test -p sokkel-gpui-maps --release --lib how_long_a_tile -- --ignored --nocapture`
    #[test]
    #[ignore = "measures and checks nothing"]
    fn how_long_a_tile_of_a_city_takes() {
        let pieces = (-80..80).flat_map(|a| (-80..80).map(move |b| (f64::from(a), f64::from(b))));
        let pieces = pieces.flat_map(|(a, b)| {
            let along = Street::new(RoadClass::Street, [step(a, b), step(a + 1.0, b)]);
            let across = Street::new(RoadClass::Street, [step(a, b), step(a, b + 1.0)]);
            [along.name(format!("Street {b}")), across.name(format!("Lane {a}"))]
        });
        let plan = plan(pieces);
        let look = crate::streets::Look::new(&sokkel_gpui::Tokens::resolve(&Default::default(), false, false), 2.0);
        for z in [11, 11, 12, 14] {
            let (id, began) = (tile(z), std::time::Instant::now());
            let chart = plan.chart(id);
            let read = began.elapsed();
            crate::streets::drawn(&chart, id, tile(z + 1), &look);
            let drawn = began.elapsed() - read;
            println!(
                "depth {z}: {} streets in {read:.1?}, a picture in {drawn:.1?}",
                chart.features.len()
            );
        }
    }

    #[test]
    fn what_is_no_line_is_left_out() {
        let bad = [
            Street::new(RoadClass::Main, []),
            Street::new(RoadClass::Main, [AT]),
            Street::new(RoadClass::Main, [AT, (f64::NAN, 5.0)]),
        ];
        assert!(plan(bad).held.roads.is_empty());
        let blank = Street::new(RoadClass::Main, [AT, step(1.0, 0.0)]).name(" \n");
        assert!(plan([blank]).held.named.is_empty());
        let (one, other) = (plan([]), plan([]));
        assert_ne!(one.key(), other.key());
        assert_eq!(one.key(), one.clone().credit(Credit::new("Larkspur")).key());
    }
}
