//! Street route (sokkel-ui `StreetRoute`): art for the brand pane of a sign-in screen. It draws a few streets of a city
//! from a seed. One bright route along them flows to its end.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, App, Bounds, ContentMask, Edges, Hsla, LineCap, LineJoin, PathBuilder, PathStyle,
    Pixels, Point, StrokeOptions, Window, canvas, div, fill, point, prelude::*, px, quad, size,
};

use super::flow_lines::{HIGH, WIDE, dashes, seeded};
use crate::tokens;

/// How many streets run on past each edge, beyond those counted.
const BEYOND: usize = 3;
/// How far a street is drawn past the art's edges, so none ends inside the box.
const REACH: f32 = 400.0;
const DASH: (f32, f32) = (14.0, 10.0);
/// The end pin's size, against a pin 35 tall.
const PIN: f32 = 1.5;
/// How many times the dashes and the marker run in one round of the drawing, which both begin anew.
const FLOWS: f32 = 35.0;
const TRAVELS: f32 = 8.0;
const ROUND: Duration = Duration::from_secs(56);

/// One street straight across: an avenue as x = at + slope * y, a cross street as y = at + slope * x.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Street {
    at: f64,
    slope: f64,
}

#[derive(Debug, PartialEq)]
struct City {
    avenues: Vec<Street>,
    streets: Vec<Street>,
    /// Side streets, one block long.
    sides: Vec<[Point<f32>; 2]>,
    /// The route's corners from its start to its end.
    route: Vec<Point<f32>>,
}

fn crossing(avenue: Street, street: Street) -> Point<f32> {
    let x = (avenue.at + avenue.slope * street.at) / (1.0 - avenue.slope * street.slope);
    point(x as f32, (street.at + street.slope * x) as f32)
}

/// The street halfway between two, along the first.
fn between(streets: &[Street], first: usize) -> Street {
    Street {
        at: (streets[first].at + streets[first + 1].at) / 2.0,
        slope: streets[first].slope,
    }
}

/// Avenues at a slight angle and streets about square to them, and a route from low on the left to
/// high on the right. The numbers are drawn in sokkel-ui's order, so a seed is the same city there.
fn city(seed: u32, avenues: usize, streets: usize) -> City {
    let mut random = seeded(seed);
    let tilt = (random() - 0.5) * 0.3;
    // those counted fill the middle, where the route runs, so a box that crops the art keeps it whole
    let mut spread = |count: usize, long: f32, across: f32, tilt: f64| -> Vec<Street> {
        let (count, long, across) = (count.max(3), f64::from(long), f64::from(across));
        let step = long * 0.7 / (count - 1) as f64;
        (0..count + 2 * BEYOND)
            .map(|nth| {
                let nth = nth as f64 - BEYOND as f64;
                let middle = long * 0.15 + step * nth + (random() - 0.5) * step * 0.35;
                let slope = tilt + (random() - 0.5) * 0.06;
                Street {
                    at: middle - slope * across / 2.0,
                    slope,
                }
            })
            .collect()
    };
    let avenues = spread(avenues, WIDE, HIGH, tilt);
    let streets = spread(streets, HIGH, WIDE, -tilt);
    let nth = |roll: f64, count: usize| (roll * count as f64) as usize;
    let mut sides = Vec::new();
    for pair in avenues.windows(2) {
        if random() < 0.4 {
            continue;
        }
        let side = between(&streets, nth(random(), streets.len() - 1));
        sides.push([crossing(pair[0], side), crossing(pair[1], side)]);
    }
    for pair in streets.windows(2) {
        if random() < 0.5 {
            continue;
        }
        let side = between(&avenues, nth(random(), avenues.len() - 1));
        sides.push([crossing(side, pair[0]), crossing(side, pair[1])]);
    }
    let first = (BEYOND + 1, streets.len() - 2 - BEYOND);
    let last = (avenues.len() - 2 - BEYOND, BEYOND + 1);
    let mut part = |whole: usize| if whole > 1 { 1 + nth(random(), whole - 1) } else { whole };
    let turn = first.0 + part(last.0 - first.0);
    let climb = first.1 - part(first.1 - last.1);
    let mut corners = if random() < 0.5 {
        vec![first, (turn, first.1), (turn, climb), (last.0, climb), last]
    } else {
        vec![first, (first.0, climb), (turn, climb), (turn, last.1), last]
    };
    corners.dedup();
    let route = corners
        .into_iter()
        .map(|(avenue, street)| crossing(avenues[avenue], streets[street]))
        .collect();
    City {
        avenues,
        streets,
        sides,
        route,
    }
}

/// The art fills its container, centered and cut at the edges. Its bright route flows, and a marker moves along it,
/// unless the user asked for less motion.
#[derive(IntoElement)]
pub struct StreetRoute {
    seed: u32,
    avenues: usize,
    streets: usize,
    rings: usize,
    lit: bool,
    flow: bool,
    color: Option<Hsla>,
}

impl StreetRoute {
    pub fn new() -> Self {
        Self {
            seed: 5,
            avenues: 6,
            streets: 5,
            rings: 3,
            lit: true,
            flow: true,
            color: None,
        }
    }

    /// The seed of the city and the route. The same seed always gives the same result.
    pub fn seed(mut self, seed: u32) -> Self {
        self.seed = seed;
        self
    }

    /// The number of long avenues across the city. The minimum is three.
    pub fn avenues(mut self, count: usize) -> Self {
        self.avenues = count;
        self
    }

    /// The number of streets almost at right angles to the avenues. The minimum is three.
    pub fn streets(mut self, count: usize) -> Self {
        self.streets = count;
        self
    }

    /// The number of faint rings around the end of the route.
    pub fn rings(mut self, count: usize) -> Self {
        self.rings = count;
        self
    }

    /// Whether the route shows. With false, only its two ends show on the streets.
    pub fn lit(mut self, lit: bool) -> Self {
        self.lit = lit;
        self
    }

    /// Whether the route flows, with a marker that moves along it.
    pub fn flow(mut self, flow: bool) -> Self {
        self.flow = flow;
        self
    }

    /// The color of the route, in place of the theme's primary color.
    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = Some(color.into());
        self
    }
}

impl Default for StreetRoute {
    fn default() -> Self {
        Self::new()
    }
}

struct Drawing {
    city: City,
    rings: usize,
    lit: bool,
    flow: bool,
    line: Hsla,
    card: Hsla,
    ink: Hsla,
}

impl RenderOnce for StreetRoute {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let drawing = Rc::new(Drawing {
            city: city(self.seed, self.avenues, self.streets),
            rings: self.rings,
            lit: self.lit,
            flow: self.flow && self.lit,
            line: t.color("border"),
            card: t.color("card"),
            ink: self.color.unwrap_or_else(|| t.color("primary")),
        });
        let flows = drawing.flow;
        let art = move |share: f32| {
            let drawing = drawing.clone();
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| drawing.paint(bounds, share, window),
            )
            .size_full()
        };
        let room = div().size_full();
        if !flows {
            return room.child(art(0.0)).into_any_element();
        }
        let flow = Animation::new(ROUND).repeat().with_max_fps(crate::parts::MOTION_FPS);
        room.with_animation("flow", flow, move |room, share| room.child(art(share)))
            .into_any_element()
    }
}

/// The place a share of the way along a line.
fn along(line: &[Point<f32>], share: f32) -> Point<f32> {
    let long = |pair: &[Point<f32>]| (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y);
    let mut left = line.windows(2).map(long).sum::<f32>() * share;
    for pair in line.windows(2) {
        let length = long(pair);
        if left <= length {
            return pair[0] + (pair[1] - pair[0]) * (left / length.max(f32::EPSILON));
        }
        left -= length;
    }
    line[line.len() - 1]
}

impl Drawing {
    fn paint(&self, bounds: Bounds<Pixels>, share: f32, window: &mut Window) {
        Pen::fill(bounds, window, |pen, window| self.draw(pen, share, window));
    }

    fn draw(&self, pen: &Pen, share: f32, window: &mut Window) {
        let City {
            avenues,
            streets,
            sides,
            route,
        } = &self.city;
        let on = |street: &Street, along: f32| street.at as f32 + street.slope as f32 * along;
        for avenue in avenues {
            let ends = [-REACH, HIGH + REACH].map(|y| point(on(avenue, y), y));
            pen.line(&ends, 4.0, self.line, window);
        }
        for street in streets {
            let ends = [-REACH, WIDE + REACH].map(|x| point(x, on(street, x)));
            pen.line(&ends, 2.5, self.line, window);
        }
        for side in sides {
            pen.line(side, 1.5, self.line.opacity(0.7), window);
        }
        let (start, end) = (route[0], route[route.len() - 1]);
        if self.lit {
            for ring in 0..self.rings {
                pen.ring(end, 44.0 + ring as f32 * 48.0, 1.5, self.ink.opacity(0.3), window);
            }
            pen.line(route, 20.0, self.ink.opacity(0.15), window);
            pen.line(route, 5.0, self.ink.opacity(0.5), window);
        }
        if self.flow {
            let period = DASH.0 + DASH.1;
            for dash in dashes(route, DASH, (share * FLOWS).fract() * period) {
                pen.line(&dash, 5.0, self.ink, window);
            }
            let marker = along(route, (share * TRAVELS).fract());
            pen.disc(marker, 10.0, self.ink, window);
            pen.disc(marker, 4.5, self.card, window);
        }
        let mark = if self.lit { self.ink } else { self.line };
        pen.disc(start, 12.0, mark, window);
        pen.disc(start, 8.0, self.card, window);
        pen.pin(end, mark, window);
        pen.disc(end - point(0.0, 24.0 * PIN), 4.5 * PIN, self.card, window);
    }
}

/// Draws in the art's own box, which `scale` and `corner` lay on the screen.
pub(super) struct Pen {
    corner: Point<Pixels>,
    scale: f32,
}

impl Pen {
    /// Draws an art that fills `bounds` to the edges. The part that does not fit is cut.
    pub(super) fn fill(bounds: Bounds<Pixels>, window: &mut Window, draw: impl FnOnce(&Self, &mut Window)) {
        let scale = (f32::from(bounds.size.width) / WIDE).max(f32::from(bounds.size.height) / HIGH);
        let corner = bounds.center() - point(px(WIDE * scale / 2.0), px(HIGH * scale / 2.0));
        let mask = ContentMask {
            bounds: bounds.intersect(&window.content_mask().bounds),
        };
        window.with_content_mask(Some(mask), |window| draw(&Self { corner, scale }, window));
    }

    fn at(&self, spot: Point<f32>) -> Point<Pixels> {
        self.corner + point(px(spot.x * self.scale), px(spot.y * self.scale))
    }

    pub(super) fn line(&self, points: &[Point<f32>], width: f32, ink: Hsla, window: &mut Window) {
        let options = StrokeOptions {
            line_width: width * self.scale,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..StrokeOptions::default()
        };
        let mut path = PathBuilder::fill().with_style(PathStyle::Stroke(options));
        path.move_to(self.at(points[0]));
        points[1..].iter().for_each(|to| path.line_to(self.at(*to)));
        // a loop has no two ends, one over the other
        if points.len() > 2 && points[0] == points[points.len() - 1] {
            path.close();
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, ink);
        }
    }

    fn around(&self, middle: Point<f32>, radius: f32) -> Bounds<Pixels> {
        let side = px(radius * 2.0 * self.scale);
        Bounds::new(self.at(middle - point(radius, radius)), size(side, side))
    }

    pub(super) fn disc(&self, middle: Point<f32>, radius: f32, ink: Hsla, window: &mut Window) {
        window.paint_quad(fill(self.around(middle, radius), ink).corner_radii(px(radius * self.scale)));
    }

    fn ring(&self, middle: Point<f32>, radius: f32, width: f32, ink: Hsla, window: &mut Window) {
        let outer = radius + width / 2.0;
        window.paint_quad(quad(
            self.around(middle, outer),
            px(outer * self.scale),
            gpui::transparent_black(),
            Edges::all(px(width * self.scale)),
            ink,
            Default::default(),
        ));
    }

    /// A map pin standing with its tip on `tip`.
    fn pin(&self, tip: Point<f32>, ink: Hsla, window: &mut Window) {
        let at = |x: f32, y: f32| self.at(tip + point(x, y) * PIN);
        let round = px(11.0 * PIN * self.scale);
        let mut path = PathBuilder::fill();
        path.move_to(at(0.0, 0.0));
        path.line_to(at(-9.5, -18.5));
        path.arc_to(point(round, round), px(0.0), true, true, at(9.5, -18.5));
        path.close();
        if let Ok(path) = path.build() {
            window.paint_path(path, ink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_is_the_same_city_as_in_sokkel_ui() {
        let webs = [
            (
                5,
                14,
                [
                    (207.9, 397.3),
                    (325.6, 392.2),
                    (318.0, 279.2),
                    (503.0, 265.5),
                    (496.8, 189.0),
                ],
            ),
            (
                11,
                15,
                [
                    (207.3, 372.8),
                    (207.0, 266.2),
                    (321.7, 267.4),
                    (321.8, 199.0),
                    (500.6, 196.2),
                ],
            ),
            (
                23,
                11,
                [
                    (183.9, 348.8),
                    (417.9, 374.7),
                    (425.5, 299.5),
                    (506.9, 310.5),
                    (517.0, 216.7),
                ],
            ),
        ];
        for (seed, sides, route) in webs {
            let ours = city(seed, 6, 5);
            assert_eq!(ours.sides.len(), sides);
            assert_eq!(ours.route.len(), route.len());
            for (at, (x, y)) in ours.route.iter().zip(route) {
                assert!((at.x - x).abs() < 0.06 && (at.y - y).abs() < 0.06, "{at:?} for {x} {y}");
            }
        }
    }

    #[test]
    fn a_route_climbs_to_the_right_inside_any_crop() {
        for seed in 0..60 {
            for (avenues, streets) in [(6, 5), (3, 3), (0, 0), (9, 8)] {
                let route = city(seed, avenues, streets).route;
                let (start, end) = (route[0], route[route.len() - 1]);
                assert!(end.x >= start.x && end.y <= start.y, "{seed}: {route:?}");
                for at in route {
                    assert!((0.15..0.85).contains(&(at.x / WIDE)) && (0.15..0.85).contains(&(at.y / HIGH)));
                }
            }
        }
    }

    #[test]
    fn a_marker_goes_from_one_end_to_the_other() {
        let line = [point(0.0, 0.0), point(30.0, 0.0), point(30.0, 10.0)];
        assert_eq!(along(&line, 0.0), line[0]);
        assert_eq!(along(&line, 0.5), point(20.0, 0.0));
        assert_eq!(along(&line, 0.875), point(30.0, 5.0));
        assert_eq!(along(&line, 1.0), line[2]);
    }
}
