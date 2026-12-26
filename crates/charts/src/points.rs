//! The points of a scatter. They are read from the rows one time, and their positions are
//! calculated one time for a size. Of the points at the same place, only the visible ones are
//! drawn.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::data::extent;
use crate::kept::{Shelf, kept, labels, numbers};
use crate::pen::{Pos2, Rect, Vec2, pos2, vec2};
use crate::spec::ChartSpec;

/// So many points are each drawn, as they lie over each other.
const EACH: usize = 2_000;
/// Of more, the last few on a place: each lets three tenths of those under it through, so what lies
/// under three is not seen.
const DEEP: u8 = 3;
/// And at most about so many in all: past them, places a little apart count as one.
const MOST: usize = 10_000;
/// How far apart those are at most, a good half of a point.
const FAR: f32 = 4.0;
/// How far a point's edge reaches past its rim.
const EDGE: f32 = 0.5;
/// For how many sizes the places are kept: the chart's own and its small picture beside it.
const SIZES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Point {
    pub group: usize,
    pub x: f64,
    pub y: f64,
    /// The figure it is sized by, and how wide that makes it.
    pub value: f64,
    pub size: f32,
}

/// What the points are read by, beside the rows.
#[derive(PartialEq)]
struct By {
    x: String,
    y: String,
    value: Option<String>,
    series: Option<String>,
    series_order: Option<Vec<String>>,
    hidden: Vec<String>,
}

pub(crate) struct Points {
    pub points: Vec<Point>,
    /// The least and the most along each axis.
    pub x: (f64, f64),
    pub y: (f64, f64),
    placed: RefCell<Vec<Rc<Placed>>>,
}

/// The field the points are placed in: its box, what its axes run from and to, and how many pixels
/// of the screen one of ours has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Field {
    pub plot: Rect,
    pub x: (f64, f64),
    pub y: (f64, f64),
    pub scale: f32,
}

pub(crate) struct Placed {
    size: Vec2,
    /// How far the field's corner, its lower left, is into a pixel of the screen.
    shift: Vec2,
    field: Field,
    /// How far along and up from there each point stands.
    pub places: Vec<Vec2>,
    /// The points that are drawn, in their order.
    pub drawn: Vec<usize>,
}

thread_local! {
    static POINTS: Shelf<By, Points> = const { RefCell::new(Vec::new()) };
}

impl Points {
    /// The points of `spec`'s rows whose group is one of `groups` and shown.
    pub fn of(spec: &ChartSpec, groups: &[String]) -> Option<Rc<Self>> {
        let (x, y) = (spec.x.as_ref()?, spec.y.first()?);
        let by = || By {
            x: x.clone(),
            y: y.clone(),
            value: spec.value.clone(),
            series: spec.series.clone(),
            series_order: spec.series_order.clone(),
            hidden: spec.hidden.clone(),
        };
        let now = by();
        Some(kept(
            &POINTS,
            &spec.rows,
            |by| *by == now,
            || (by(), Self::read(spec, x, y, groups)),
        ))
    }

    fn read(spec: &ChartSpec, x: &str, y: &str, groups: &[String]) -> Self {
        let rows = &spec.rows;
        let (xs, ys) = (numbers(rows, x), numbers(rows, y));
        let values = spec.value.as_ref().map(|field| numbers(rows, field));
        let figure = |at: usize| {
            values
                .as_ref()
                .map(|values| Some(values[at]).filter(|v| !v.is_nan()).unwrap_or(0.0))
        };
        let every: Vec<f64> = (0..rows.len()).filter_map(figure).collect();
        let biggest = extent(&every).map_or(1.0, |(_, most)| most).max(1.0);
        // each label's group, none for one the legend hides: the axes fit what is left
        let series = spec.series.as_ref().map(|field| labels(rows, field));
        let shown = |group: &usize| spec.shown(&groups[*group]);
        let places = crate::data::places(groups);
        let group_of: Vec<Option<usize>> = match &series {
            Some(labels) => {
                let names = labels.names.iter();
                names
                    .map(|name| places.get(name.as_str()).copied().filter(shown))
                    .collect()
            }
            None => vec![Some(0).filter(shown)],
        };
        let points = (0..rows.len()).filter_map(|at| {
            let group = group_of[series.as_ref().map_or(0, |labels| labels.of[at] as usize)]?;
            let (x, y) = (xs[at], ys[at]);
            if x.is_nan() || y.is_nan() {
                return None;
            }
            let value = figure(at);
            Some(Point {
                group,
                x,
                y,
                value: value.unwrap_or(0.0),
                size: value.map_or(7.0, |value| 6.0 + 18.0 * (value.max(0.0) / biggest).sqrt() as f32),
            })
        });
        let points: Vec<Point> = points.collect();
        let along = |of: fn(&Point) -> f64| {
            let all: Vec<f64> = points.iter().map(of).collect();
            extent(&all).unwrap_or((0.0, 1.0))
        };
        Self {
            x: along(|point| point.x),
            y: along(|point| point.y),
            points,
            placed: RefCell::default(),
        }
    }

    /// The point under the pointer or at most 3 from it, the nearest one and of those the first,
    /// whether it is drawn or lies under others.
    pub fn nearest(&self, placed: &Placed, plot: Rect, pointer: Pos2) -> Option<usize> {
        let near = |at: usize| {
            let away = pointer.distance(placed.center(plot, at));
            (away <= self.points[at].size / 2.0 + 3.0).then_some((away, at))
        };
        let near = (0..self.points.len()).filter_map(near);
        let nearest = near.reduce(|best, one| if one.0 < best.0 { one } else { best });
        nearest.map(|(_, at)| at)
    }

    /// Where the points stand in `field`, and the marks that draw them.
    pub fn placed(&self, field: Field) -> Rc<Placed> {
        let plot = field.plot;
        let size = vec2(plot.width(), plot.height());
        let into = |at: f32| (at * field.scale - (at * field.scale).floor()) / field.scale;
        let shift = vec2(into(plot.left()), into(plot.bottom()));
        let same = |one: &Rc<Placed>| {
            let was = &one.field;
            one.size == size && one.shift == shift && (was.x, was.y, was.scale) == (field.x, field.y, field.scale)
        };
        let mut placed = self.placed.borrow_mut();
        if let Some(at) = placed.iter().position(same) {
            let one = placed.remove(at);
            placed.push(one.clone());
            return one;
        }
        let along = |value: f64, (from, to): (f64, f64)| ((value - from) / (to - from)) as f32;
        let place = |point: &Point| vec2(along(point.x, field.x) * size.x, along(point.y, field.y) * size.y);
        let places: Vec<Vec2> = self.points.iter().map(place).collect();
        let drawn = seen(&self.points, &places, shift, field.scale);
        let one = Rc::new(Placed {
            size,
            shift,
            field,
            places,
            drawn,
        });
        if placed.len() == SIZES {
            placed.remove(0);
        }
        placed.push(one.clone());
        one
    }
}

impl Placed {
    /// Where a point stands on the chart.
    pub fn center(&self, plot: Rect, at: usize) -> Pos2 {
        let place = self.places[at];
        pos2(plot.left() + place.x, plot.bottom() - place.y)
    }
}

/// The points to draw: each, or, of many, the last ones of a size on the same pixels.
fn seen(points: &[Point], places: &[Vec2], shift: Vec2, scale: f32) -> Vec<usize> {
    if points.len() <= EACH {
        return (0..points.len()).collect();
    }
    let mut step = 1.0 / scale;
    loop {
        let mut deep: HashMap<(i32, i32, i32), u8> = HashMap::new();
        let mut seen = Vec::new();
        for (nth, (point, place)) in points.iter().zip(places).enumerate().rev() {
            let radius = point.size / 2.0 + EDGE;
            let on = |at: f32| ((at - radius) / step).round() as i32;
            let wide = (point.size / step).round() as i32;
            let over = deep
                .entry((on(shift.x + place.x), on(shift.y - place.y), wide))
                .or_default();
            if *over < DEEP {
                *over += 1;
                seen.push(nth);
            }
        }
        if seen.len() <= MOST || step >= FAR {
            seen.reverse();
            return seen;
        }
        step *= 2.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Cell, Row};
    use crate::kept::KEPT_FROM;

    fn spec(points: impl Iterator<Item = (f64, f64)>) -> ChartSpec {
        let row = |(x, y)| Row::of([("x", Cell::Number(x)), ("y", Cell::Number(y))]);
        let rows: Rc<[Row]> = points.map(row).collect();
        let mut spec = ChartSpec::new(rows);
        spec.x = Some("x".to_owned());
        spec.y = vec!["y".to_owned()];
        spec
    }

    fn field(left: f32) -> Field {
        Field {
            plot: Rect::from_min_max(pos2(left, 10.0), pos2(left + 400.0, 210.0)),
            x: (0.0, 100.0),
            y: (0.0, 100.0),
            scale: 2.0,
        }
    }

    #[test]
    fn points_are_kept_until_the_rows_the_options_or_the_size_change() {
        let mut spec = spec((0..KEPT_FROM).map(|at| (at as f64 % 100.0, at as f64 % 7.0)));
        let all = ["All".to_owned()];
        let read = Points::of(&spec, &all).expect("both fields are named");
        assert!(Rc::ptr_eq(&read, &Points::of(&spec.clone(), &all).unwrap()));
        let placed = read.placed(field(5.0));
        assert!(Rc::ptr_eq(&placed, &read.placed(field(8.0))), "moved by whole pixels");
        assert!(!Rc::ptr_eq(&placed, &read.placed(field(8.2))));
        assert_eq!(placed.drawn.len(), KEPT_FROM, "few are drawn each");
        spec.hidden = all.to_vec();
        assert!(Points::of(&spec, &all).unwrap().points.is_empty());
    }

    #[test]
    fn of_many_points_those_seen_are_drawn() {
        let all = ["All".to_owned()];
        let spots = |spots: usize| {
            let spec = spec((0..60_000).map(|at| ((at % spots) as f64 / 10.0 % 100.0, (at % spots) as f64 / 1_000.0)));
            Points::of(&spec, &all).unwrap().placed(field(0.0))
        };
        let few = spots(100);
        // the spots stand 0.4 apart, less than a pixel of the screen
        assert!((180..=300).contains(&few.drawn.len()), "{}", few.drawn.len());
        assert_eq!(few.drawn.last(), Some(&59_999), "the last lies on top");
        let many = spots(60_000);
        assert!(many.drawn.len() <= MOST, "{}", many.drawn.len());
        assert_eq!(many.places.len(), 60_000, "each is still found");
    }

    #[test]
    fn the_pointer_finds_a_point_whether_it_is_drawn_or_not() {
        let spec = spec((0..5_000).map(|at| if at == 7 { (80.0, 25.0) } else { (20.0, 50.0) }));
        let read = Points::of(&spec, &["All".to_owned()]).unwrap();
        let plot = field(0.0).plot;
        let placed = read.placed(field(0.0));
        let near = |x, y| read.nearest(&placed, plot, pos2(x, y));
        assert_eq!(near(322.0, 160.0), Some(7));
        assert_eq!((near(80.0, 110.0), placed.drawn.contains(&0)), (Some(0), false));
        assert_eq!(near(200.0, 110.0), None);
    }

    #[test]
    fn figures_out_of_all_measure_have_a_place_or_none() {
        let far = [f64::MAX, f64::MIN, f64::INFINITY, f64::NAN, 1e-300];
        let spec = spec((0..3_000).map(|at| (far[at % 5], far[at / 5 % 5])));
        let read = Points::of(&spec, &["All".to_owned()]).unwrap();
        assert!(
            !read
                .placed(Field {
                    x: read.x,
                    y: read.y,
                    ..field(0.0)
                })
                .drawn
                .is_empty()
        );
    }
}
