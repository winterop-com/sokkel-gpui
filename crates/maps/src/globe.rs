//! What stands round and over the earth when a map is a globe: space with its stars, the light on the
//! rim, and the ball itself.

use std::sync::OnceLock;

use gpui::{Bounds, Pixels, Point, point, px};
use sokkel_gpui::Tokens;

use crate::Projection;
use crate::paint::{Brush, circle, disc, halo, shape};

/// One star of a square of sky that repeats, in shares of its side but for the radius.
struct Star {
    x: f32,
    y: f32,
    radius: f32,
    light: f32,
}

/// A layer of stars: the side of its square, and the stars on it. The near one is brighter and moves
/// faster under the globe.
type Sky = (f32, Vec<Star>);

const SEED: u32 = 0x5_eed5;

/// The same stars every time, as many and as bright as the web's.
fn skies() -> &'static [Sky; 2] {
    static SKIES: OnceLock<[Sky; 2]> = OnceLock::new();
    SKIES.get_or_init(|| {
        [
            sky(1024, 60, (0.7, 1.6), (0.5, 0.95)),
            sky(512, 130, (0.4, 1.0), (0.15, 0.55)),
        ]
    })
}

fn sky(side: u32, count: usize, radius: (f32, f32), light: (f32, f32)) -> Sky {
    let mut state = SEED ^ side;
    let mut random = || {
        state = state.wrapping_add(0x6d2b_79f5);
        let mut t = (state ^ (state >> 15)).wrapping_mul(1 | state);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        (t ^ (t >> 14)) as f32 / u32::MAX as f32
    };
    let stars = (0..count).map(|_| {
        // most are small and faint
        let large = random().powi(2);
        Star {
            x: random(),
            y: random(),
            radius: radius.0 + (radius.1 - radius.0) * large,
            light: light.0 + (light.1 - light.0) * random(),
        }
    });
    (side as f32, stars.collect())
}

/// A value read off a line through some points, level past its ends.
fn along(stops: &[(f64, f64)], at: f64) -> f64 {
    let after = stops.iter().position(|(x, _)| *x >= at);
    match after {
        Some(0) => stops[0].1,
        Some(i) => {
            let ((x0, y0), (x1, y1)) = (stops[i - 1], stops[i]);
            y0 + (y1 - y0) * (at - x0) / (x1 - x0)
        }
        None => stops[stops.len() - 1].1,
    }
}

/// Whether the earth fills the view, and nothing round it shows.
fn fills(map: &Projection) -> bool {
    let b = map.bounds;
    [b.origin, b.top_right(), b.bottom_left(), b.bottom_right()]
        .into_iter()
        .all(|corner| map.on_earth(corner))
}

/// Draws space and the ball in the card's color, which the ground is then drawn on.
pub(crate) fn paint_space(map: &Projection, t: &Tokens, brush: &mut Brush) {
    let Some(radius) = map.globe() else {
        return;
    };
    let (view, share) = (map.bounds, map.roundness() as f32);
    let card = t.color("card");
    if share >= 1.0 && fills(map) || map.camera.zoom >= 11.0 {
        brush.fill(view, 0.0, card);
        return;
    }
    brush.fill(view, 0.0, t.color_at("globe-space", share));
    let starlight = ((4.5 - map.camera.zoom) / 2.5).clamp(0.0, 1.0) as f32 * share;
    if starlight > 0.0 {
        paint_stars(map, starlight, t, brush);
    }
    let middle = view.center();
    let half = view.size.width.as_f32().hypot(view.size.height.as_f32()) / 2.0;
    if radius < half {
        let light = share.powi(4);
        for (spread, blur, strength) in [(0.05, 0.5, 0.16), (0.012, 0.11, 0.62)] {
            let color = t.color_at("chart-2", strength * light);
            // CSS says twice what gpui takes
            halo(middle, radius * (1.0 + spread), radius * blur / 2.0, color, brush);
        }
    }
    if share >= 1.0 {
        disc(middle, radius, card, brush);
        return;
    }
    // on its way, the edges of the flat world close round it
    let (west, top) = (map.camera.center.1 / 360.0, 0.0);
    let corners = [(west, top), (west + 1.0, top), (west + 1.0, 1.0), (west, 1.0)];
    if let Some(world) = shape([map.world_ring(&corners).as_slice()], view) {
        brush.sketch(world, card);
    }
}

fn paint_stars(map: &Projection, light: f32, t: &Tokens, brush: &mut Brush) {
    let (view, (lat, lon)) = (map.bounds, map.camera.center);
    for (side, stars) in skies() {
        let drift = |by: f64| (by * f64::from(*side) / 360.0) as f32;
        let from = (drift(-lon), drift(lat));
        for star in stars {
            let first = |at: f32, from: f32| (at * side + from).rem_euclid(*side);
            let mut y = first(star.y, from.1);
            while y < view.size.height.as_f32() {
                let mut x = first(star.x, from.0);
                while x < view.size.width.as_f32() {
                    let at = view.origin + point(px(x), px(y));
                    if !map.on_earth(at) {
                        disc(at, star.radius, t.color_at("globe-star", star.light * light), brush);
                    }
                    x += side;
                }
                y += side;
            }
        }
    }
}

/// The air over the globe's rim, thinner the closer the map is.
pub(crate) fn paint_air(map: &Projection, t: &Tokens, brush: &mut Brush) {
    const RINGS: usize = 14;
    let Some(radius) = map.globe().filter(|_| !fills(map)) else {
        return;
    };
    let blend = along(&[(0.0, 0.9), (3.0, 0.75), (5.0, 0.35), (7.0, 0.0)], map.camera.zoom) as f32;
    let light = blend * (map.roundness() as f32).powi(4) * 0.34;
    if light <= 0.0 {
        return;
    }
    let deep = radius * 0.16 / RINGS as f32;
    let at = |ring: usize| light * (1.0 - (ring as f32 + 0.5) / RINGS as f32).max(0.0).powi(3);
    for ring in 0..RINGS {
        // each reaches out to the rim, so no line shows between two, and adds what the next leaves off
        let wide = deep * (ring + 1) as f32;
        let color = t.color_at("chart-2", at(ring) - at(ring + 1));
        circle(map.bounds.center(), radius - wide / 2.0, wide, color, brush);
    }
}

/// How much of a point of a picture lies on the globe, soft at its rim.
pub(crate) fn cover(middle: Point<Pixels>, radius: f32, at: Point<Pixels>) -> f32 {
    (radius - (at - middle).magnitude() as f32 + 0.5).clamp(0.0, 1.0)
}

/// The box round the globe that is in view.
pub(crate) fn globe_box(map: &Projection, radius: f32) -> Bounds<Pixels> {
    if !radius.is_finite() {
        return map.bounds;
    }
    crate::paint::around(map.bounds.center(), radius + 1.0).intersect(&map.bounds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sky_is_the_same_every_time() {
        let [near, far] = skies();
        assert_eq!((near.1.len(), far.1.len()), (60, 130));
        assert!(near.1.iter().all(|star| (0.7..=1.6).contains(&star.radius)));
        let again = sky(1024, 60, (0.7, 1.6), (0.5, 0.95));
        assert_eq!(again.1[7].x, near.1[7].x);
    }

    #[test]
    fn a_line_is_level_past_its_ends() {
        let stops = [(0.0, 0.9), (3.0, 0.75), (5.0, 0.35)];
        assert_eq!(along(&stops, -1.0), 0.9);
        assert!((along(&stops, 4.0) - 0.55).abs() < 1e-9);
        assert_eq!(along(&stops, 9.0), 0.35);
    }
}
