//! The view of a map, and the Web Mercator projection between the earth and the screen.

use std::f64::consts::PI;

use gpui::{Bounds, Edges, Pixels, Point, Size, point, px};

use crate::geodesy::{EARTH_RADIUS, across, normalize_bearing, run_on};
use crate::{MapBounds, Position};

/// The world's width at zoom 0; each zoom is twice the one before.
pub(crate) const WORLD: f64 = 512.0;
pub(crate) const MAX_ZOOM: f64 = 22.0;
/// Where Mercator's square world ends.
const EDGE: f64 = 85.051_129;

/// The center of the map, its zoom, and the direction that is up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub center: Position,
    pub zoom: f64,
    /// The bearing that is up, in degrees from north.
    pub bearing: f64,
}

impl Camera {
    pub fn new(center: Position, zoom: f64) -> Self {
        Self {
            center,
            zoom,
            bearing: 0.0,
        }
    }

    pub fn bearing(mut self, bearing: f64) -> Self {
        self.bearing = normalize_bearing(bearing);
        self
    }

    /// Whether it looks anywhere at all.
    pub(crate) fn is_finite(&self) -> bool {
        [self.center.0, self.center.1, self.zoom, self.bearing]
            .iter()
            .all(|one| one.is_finite())
    }

    /// The view that fits `bounds` with a space of `pad` around them, with north up and a maximum
    /// zoom of `most`. If the east is less than the west, the bounds go across the date line.
    pub fn framing(bounds: MapBounds, size: Size<Pixels>, pad: f32, most: f64) -> Self {
        Self::framing_in(bounds, size, Edges::all(px(pad)), most)
    }

    /// [`Camera::framing`] with room of its own on every side.
    pub(crate) fn framing_in(bounds: MapBounds, size: Size<Pixels>, pad: Edges<Pixels>, most: f64) -> Self {
        let [west, south, east, north] = bounds;
        let (left, bottom) = mercator((south, west));
        let (right, top) = mercator((north, west + across(west, east)));
        let room = |side: Pixels, held: Pixels| (side - held).to_f64().max(1.0);
        let zoom = (room(size.width, pad.left + pad.right) / ((right - left).max(1e-9) * WORLD))
            .min(room(size.height, pad.top + pad.bottom) / ((bottom - top).max(1e-9) * WORLD))
            .log2()
            .clamp(0.0, most.clamp(0.0, MAX_ZOOM));
        let off = |before: Pixels, after: Pixels| (before - after).to_f64() / 2.0 / (WORLD * zoom.exp2());
        let x = (left + right) / 2.0 - off(pad.left, pad.right);
        let y = (top + bottom) / 2.0 - off(pad.top, pad.bottom);
        Self::new(unmercator((x, y)), zoom)
    }

    /// The nearest view that shows nothing beyond the world's top and bottom, or of a globe one that is
    /// not lost in space.
    pub(crate) fn held(self, size: Size<Pixels>, round: bool) -> Self {
        if round {
            let lat = self.center.0.clamp(-EDGE, EDGE);
            let least = zoom_of(SMALLEST_GLOBE * shorter(size), lat);
            return Self {
                center: (lat, run_on(0.0, self.center.1)),
                zoom: self.zoom.clamp(least, MAX_ZOOM),
                ..self
            };
        }
        let height = size.height.to_f64().max(1.0);
        let zoom = self.zoom.clamp((height / WORLD).log2().max(0.0), MAX_ZOOM);
        let half = (height / 2.0 / (WORLD * zoom.exp2())).min(0.5);
        let (x, y) = mercator(self.center);
        let inside = y.clamp(half, 1.0 - half);
        let center = if inside == y {
            (self.center.0, run_on(0.0, self.center.1))
        } else {
            unmercator((x.rem_euclid(1.0), inside))
        };
        Self { center, zoom, ..self }
    }

    /// `share` of the way to another view, the middle moving no faster on the screen as the map
    /// comes in or backs out.
    pub(crate) fn toward(self, to: Self, share: f64) -> Self {
        let zoom = self.zoom + (to.zoom - self.zoom) * share;
        let whole = (to.zoom - self.zoom).exp2();
        let base = if whole > 1.0 { whole.min(2.0) } else { whole.max(0.5) };
        let part = share * base.powf(1.0 - share);
        let (x, y) = mercator(self.center);
        let (to_x, to_y) = mercator((to.center.0, run_on(self.center.1, to.center.1)));
        let turn = run_on(0.0, to.bearing - self.bearing);
        Self {
            center: unmercator((x + (to_x - x) * part, y + (to_y - y) * part)),
            zoom,
            bearing: normalize_bearing(self.bearing + turn * share),
        }
    }
}

/// A position on the world's square, 0 to 1 from the west and from the north.
pub(crate) fn mercator((lat, lon): Position) -> (f64, f64) {
    let lat = lat.clamp(-EDGE, EDGE).to_radians();
    (
        (lon + 180.0) / 360.0,
        (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / PI) / 2.0,
    )
}

pub(crate) fn unmercator((x, y): (f64, f64)) -> Position {
    ((PI * (1.0 - 2.0 * y)).sinh().atan().to_degrees(), x * 360.0 - 180.0)
}

/// How much of the map's shorter side the radius of a globe shown whole takes, and of one as far out as
/// it goes.
const WHOLE_GLOBE: f64 = 0.36;
const SMALLEST_GLOBE: f64 = 0.16;
/// How far the eye stands from a globe's nearest point, in heights of the map: the web's field of view
/// of 36.87 degrees.
const EYE: f64 = 1.5;
/// The zoom a globe is flat from, one zoom after it begins to flatten.
const FLAT_FROM: f64 = 12.0;
/// The longest stretch drawn straight on a globe, on the world's square: two degrees.
const FACET: f64 = 1.0 / 180.0;

fn shorter(size: Size<Pixels>) -> f64 {
    size.width.min(size.height).to_f64().max(1.0)
}

/// The zoom at which the earth is a ball of this radius, in pixels, seen from over a latitude.
fn zoom_of(radius: f64, lat: f64) -> f64 {
    (radius * 2.0 * PI * lat.to_radians().cos() / WORLD).log2()
}

/// The zoom that shows the globe whole.
pub(crate) fn whole_globe(size: Size<Pixels>, lat: f64) -> f64 {
    let (rim, away) = (WHOLE_GLOBE * shorter(size), EYE * size.height.to_f64().max(1.0));
    zoom_of((rim * rim + rim * rim.hypot(away)) / away, lat)
}

/// The earth as a ball under the eye.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ball {
    /// How far the flat map has rolled up into it, 0 to 1.
    share: f64,
    /// In pixels, as is how far the eye stands from its nearest point.
    radius: f64,
    away: f64,
    /// The sine and the cosine of the latitude under the eye.
    sin: f64,
    cos: f64,
    /// How far toward the eye its rim stands, in radii from the middle; what is further back is hidden.
    rim: f64,
}

impl Ball {
    /// Where a point stands from the middle of the map, and how far toward the eye, in radii: `turn` is
    /// how far east of the middle it is, in radians, and `north` the sine of its latitude.
    fn at(&self, turn: f64, north: f64) -> ((f64, f64), f64) {
        let level = (1.0 - north * north).max(0.0).sqrt();
        let (east, ahead) = (level * turn.sin(), level * turn.cos());
        let (up, toward) = (self.cos * north - self.sin * ahead, self.sin * north + self.cos * ahead);
        // what is behind the rim is pushed out to it, so a shape that goes behind ends there
        let (east, up, near) = if toward < self.rim {
            let out = (1.0 - self.rim * self.rim).sqrt() / east.hypot(up).max(1e-12);
            (east * out, up * out, self.rim)
        } else {
            (east, up, toward)
        };
        let scale = self.radius * self.away / (self.away + self.radius * (1.0 - near));
        ((east * scale, -up * scale), toward)
    }

    /// How far east of the middle, in radians, and the sine of the latitude of what lies under a point
    /// `(dx, dy)` from the middle; what is nearest it on the rim when nothing does.
    fn under(&self, dx: f64, dy: f64) -> (f64, f64) {
        let (u, v) = (dx / self.away, -dy / self.away);
        let (k, depth) = (u * u + v * v, 1.0 / self.rim);
        let left = k * k * depth * depth - (k + 1.0) * (k * depth * depth - 1.0);
        let (east, up, toward) = if left > 0.0 {
            let toward = (k * depth + left.sqrt()) / (k + 1.0);
            (u * (depth - toward), v * (depth - toward), toward)
        } else {
            let out = (1.0 - self.rim * self.rim).sqrt() / u.hypot(v).max(1e-12);
            (u * out, v * out, self.rim)
        };
        let north = self.cos * up + self.sin * toward;
        let ahead = self.cos * toward - self.sin * up;
        (east.atan2(ahead), north.clamp(-1.0, 1.0))
    }

    /// The radius it is seen at.
    fn seen(&self) -> f64 {
        self.radius * self.away / (self.away + self.radius * (1.0 - self.rim)) * (1.0 - self.rim * self.rim).sqrt()
    }

    /// Whether what stands so far toward the eye shows. The back comes off as the map rolls up.
    fn shows(&self, toward: f64) -> bool {
        toward > self.rim * self.share - (1.0 - self.share)
    }
}

/// The height on the world's square of a latitude given by its sine.
fn height_of(north: f64) -> f64 {
    let north = north.clamp(-0.999_999_9, 0.999_999_9);
    0.5 - north.atanh() / (2.0 * PI)
}

/// The pitch of the map at each zoom. Up to `from`, the view is from directly above. From `to`, the
/// pitch is `pitch` degrees. Between them, it changes smoothly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZoomPitch {
    pub from: f64,
    pub to: f64,
    /// The maximum is 60, so that the horizon does not show on the map.
    pub pitch: f64,
}

impl Default for ZoomPitch {
    fn default() -> Self {
        Self {
            from: 10.0,
            to: 14.0,
            pitch: 45.0,
        }
    }
}

impl ZoomPitch {
    /// The pitch at a zoom, in degrees.
    pub fn at(self, zoom: f64) -> f64 {
        let share = if self.to > self.from {
            ((zoom - self.from) / (self.to - self.from)).clamp(0.0, 1.0)
        } else if zoom >= self.to {
            1.0
        } else {
            0.0
        };
        let pitch = if self.pitch.is_finite() {
            self.pitch.clamp(0.0, 60.0)
        } else {
            0.0
        };
        pitch * Ease::InOut.at(share)
    }
}

/// A flat map seen from a slant: its foot nearer the eye than its head.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lean {
    sin: f64,
    cos: f64,
    /// How far the eye stands from the middle of the map, in pixels.
    away: f64,
}

impl Lean {
    /// How far down the ground is drawn: past it lies what is beside the eye and behind it.
    fn foot(&self) -> f64 {
        self.away * 0.9 / self.sin
    }

    /// Where a step on the ground from the middle of the map is seen, itself in pixels.
    fn seen(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let near = self.away / (self.away - y.min(self.foot()) * self.sin);
        (x * near, y.min(self.foot()) * self.cos * near)
    }

    /// The step on the ground that is seen there.
    fn ground(&self, (x, y): (f64, f64)) -> (f64, f64) {
        // over the horizon there is no ground: what is far under it stands for it
        let down = y * self.away / (self.away * self.cos + y * self.sin).max(self.away * 0.05);
        (x * (self.away - down * self.sin) / self.away, down)
    }
}

/// A view at a place on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projection {
    pub camera: Camera,
    /// The box of the map on the screen.
    pub bounds: Bounds<Pixels>,
    scale: f64,
    middle: (f64, f64),
    sin: f64,
    cos: f64,
    ball: Option<Ball>,
    lean: Option<Lean>,
}

impl Projection {
    pub fn new(camera: Camera, bounds: Bounds<Pixels>) -> Self {
        let (sin, cos) = camera.bearing.to_radians().sin_cos();
        Self {
            camera,
            bounds,
            scale: WORLD * camera.zoom.exp2(),
            middle: mercator(camera.center),
            sin,
            cos,
            ball: None,
            lean: None,
        }
    }

    /// The same view of the earth as a globe. `share` is how much of the change from the flat map
    /// is complete. At a high zoom, the map is always flat.
    pub fn round(mut self, share: f64) -> Self {
        let share = share.clamp(0.0, 1.0) * (FLAT_FROM - self.camera.zoom).clamp(0.0, 1.0);
        let (sin, cos) = self.camera.center.0.clamp(-EDGE, EDGE).to_radians().sin_cos();
        let radius = self.scale / (2.0 * PI * cos);
        let away = EYE * self.bounds.size.height.to_f64().max(1.0);
        self.ball = (share > 0.0).then_some(Ball {
            share,
            radius,
            away,
            sin,
            cos,
            rim: radius / (away + radius),
        });
        self
    }

    /// The same view with a pitch of `pitch` degrees. A globe has no pitch: its view is from
    /// directly above.
    pub fn leaning(mut self, pitch: f64) -> Self {
        let pitch = pitch * (1.0 - self.roundness());
        let (sin, cos) = pitch.to_radians().sin_cos();
        let away = EYE * self.bounds.size.height.to_f64().max(1.0);
        self.lean = (pitch > 0.0).then_some(Lean { sin, cos, away });
        self
    }

    /// Whether it leans.
    pub(crate) fn leans(&self) -> bool {
        self.lean.is_some()
    }

    /// The same view in a box round the same middle, larger or smaller.
    pub(crate) fn in_box(self, bounds: Bounds<Pixels>) -> Self {
        Self { bounds, ..self }
    }

    /// How much the map is a globe, from 0 to 1.
    pub fn roundness(&self) -> f64 {
        self.ball.map_or(0.0, |ball| ball.share)
    }

    /// The radius the globe is seen at round the middle of the map, when it is one.
    pub(crate) fn globe(&self) -> Option<f32> {
        self.ball.map(|ball| ball.seen() as f32)
    }

    /// Whether a point on the screen lies on the earth and not past a globe's rim.
    pub(crate) fn on_earth(&self, at: Point<Pixels>) -> bool {
        self.globe()
            .is_none_or(|radius| (at - self.bounds.center()).magnitude() < f64::from(radius))
    }

    /// Whether a point of the world's square shows.
    pub(crate) fn sees_world(&self, at: (f64, f64)) -> bool {
        self.laid(at).1
    }

    /// Whether a position shows. A position on the far side of a globe does not show.
    pub fn sees(&self, (lat, lon): Position) -> bool {
        (self.ball.is_none() && self.lean.is_none()) || {
            self.laid(mercator((lat, run_on(self.camera.center.1, lon)))).1
        }
    }

    /// The point of a position on the screen, on the copy of the world nearest to the center.
    pub fn at(&self, (lat, lon): Position) -> Point<Pixels> {
        self.world(mercator((lat, run_on(self.camera.center.1, lon))))
    }

    /// The point of a position of one shape, on the copy of the world that contains the longitude
    /// `near`. Thus a shape across the date line is not cut.
    pub fn at_near(&self, (lat, lon): Position, near: f64) -> Point<Pixels> {
        let near = run_on(self.camera.center.1, near);
        self.world(mercator((lat, run_on(near, lon))))
    }

    /// Where a point of the world's square stands on the screen.
    pub(crate) fn world(&self, at: (f64, f64)) -> Point<Pixels> {
        self.laid(at).0
    }

    /// As [`Self::world`], and whether it shows.
    fn laid(&self, (x, y): (f64, f64)) -> (Point<Pixels>, bool) {
        let (mut dx, mut dy) = ((x - self.middle.0) * self.scale, (y - self.middle.1) * self.scale);
        let mut shows = true;
        if let Some(ball) = &self.ball {
            let ((bx, by), toward) = ball.at((x - self.middle.0) * 2.0 * PI, (PI * (1.0 - 2.0 * y)).tanh());
            (dx, dy) = (dx + (bx - dx) * ball.share, dy + (by - dy) * ball.share);
            shows = ball.shows(toward);
        }
        let turned = self.turned(dx, dy);
        let shows = shows && self.lean.is_none_or(|lean| turned.1 < lean.foot());
        (self.placed(turned), shows)
    }

    /// A step from the middle of a map with north up, as the map is turned.
    fn turned(&self, dx: f64, dy: f64) -> (f64, f64) {
        (dx * self.cos + dy * self.sin, dy * self.cos - dx * self.sin)
    }

    /// Where a step from the middle of the turned map is seen on the screen.
    fn placed(&self, step: (f64, f64)) -> Point<Pixels> {
        let (x, y) = self.lean.map_or(step, |lean| lean.seen(step));
        self.bounds.center() + point(px(x as f32), px(y as f32))
    }

    /// Where a line on the world's square, or a ring when it is `closed`, stands on a map that leans:
    /// the parts of it that are not behind the eye. A ring is one part, along the foot where it was cut.
    fn cut(&self, lean: Lean, line: &[(f64, f64)], closed: bool) -> Vec<Vec<Point<Pixels>>> {
        let foot = lean.foot();
        let first = line.first().filter(|_| closed);
        let steps = line.iter().chain(first).map(|(x, y)| {
            let (dx, dy) = ((x - self.middle.0) * self.scale, (y - self.middle.1) * self.scale);
            self.turned(dx, dy)
        });
        let mut parts = vec![Vec::new()];
        let mut last: Option<(f64, f64)> = None;
        for step in steps {
            let shows = step.1 <= foot;
            if let Some(from) = last.filter(|from| (from.1 <= foot) != shows) {
                let share = (foot - from.1) / (step.1 - from.1);
                let at = self.placed((from.0 + (step.0 - from.0) * share, foot));
                if shows && !closed {
                    parts.push(Vec::new());
                }
                parts.last_mut().expect("a part").push(at);
            }
            if shows {
                parts.last_mut().expect("a part").push(self.placed(step));
            }
            last = Some(step);
        }
        if closed {
            parts[0].pop_if(|_| last.is_some_and(|last| last.1 <= foot));
        }
        parts.retain(|part| part.len() > 1);
        parts
    }

    /// A step on the screen as one on a map with north up.
    fn unturned(&self, by: Point<Pixels>) -> (f64, f64) {
        let step = (by.x.to_f64(), by.y.to_f64());
        let (dx, dy) = self.lean.map_or(step, |lean| lean.ground(step));
        (dx * self.cos - dy * self.sin, dx * self.sin + dy * self.cos)
    }

    /// The point of the world's square under one on the screen; past a globe's rim, the nearest on it.
    pub(crate) fn unworld(&self, at: Point<Pixels>) -> (f64, f64) {
        let (dx, dy) = self.unturned(at - self.bounds.center());
        let (x, y) = (self.middle.0 + dx / self.scale, self.middle.1 + dy / self.scale);
        let Some(ball) = &self.ball else {
            return (x, y);
        };
        let (turn, north) = ball.under(dx, dy);
        let (bx, by) = (self.middle.0 + turn / (2.0 * PI), height_of(north));
        (x + (bx - x) * ball.share, y + (by - y) * ball.share)
    }

    /// The view after the map is pulled `by` across the screen. A globe keeps its size as it rolls.
    pub(crate) fn pulled(&self, by: Point<Pixels>) -> Camera {
        self.dragged(self.bounds.center(), self.bounds.center() + by)
    }

    /// The view after what lies under one point of the screen is pulled to another.
    pub(crate) fn dragged(&self, from: Point<Pixels>, to: Point<Pixels>) -> Camera {
        let (camera, by) = (self.camera, to - from);
        if self.lean.is_some() {
            return self.brought(self.unworld(from), to);
        }
        let Some(ball) = &self.ball else {
            let center = self.position(self.bounds.center() - by);
            return Camera { center, ..camera };
        };
        let (dx, dy) = self.unturned(by);
        let lat = (camera.center.0 + (dy / ball.radius).to_degrees()).clamp(-EDGE, EDGE);
        // near a pole a whole turn is a short way
        let level = lat.to_radians().cos().max(0.2);
        let lon = camera.center.1 - (dx / ball.radius / level).to_degrees();
        let size = lat.to_radians().cos() / ball.cos;
        Camera {
            center: (lat, run_on(0.0, lon)),
            zoom: camera.zoom + size.log2() * ball.share,
            ..camera
        }
    }

    /// The view of a flat map moved so that a point of the world's square lies under one of the screen.
    pub(crate) fn brought(&self, place: (f64, f64), at: Point<Pixels>) -> Camera {
        let under = self.unworld(at);
        let middle = (self.middle.0 + place.0 - under.0, self.middle.1 + place.1 - under.1);
        let (lat, lon) = unmercator((middle.0, middle.1.clamp(0.0, 1.0)));
        Camera {
            center: (lat, run_on(0.0, lon)),
            ..self.camera
        }
    }

    /// A line on the screen, in the parts of it that show: one across a globe bends with it and ends
    /// at its rim. Its points are on the turn of the world that holds `near`.
    pub(crate) fn line(&self, line: &[Position], near: f64) -> Vec<Vec<Point<Pixels>>> {
        let near = run_on(self.camera.center.1, near);
        let on_square = line.iter().map(|&(lat, lon)| mercator((lat, run_on(near, lon))));
        if self.ball.is_none() && self.lean.is_none() {
            return vec![on_square.map(|at| self.world(at)).collect()];
        }
        let on_square: Vec<_> = on_square.collect();
        self.seen_parts(&on_square)
    }

    /// The parts of a line on the world's square that a globe shows.
    pub(crate) fn seen_parts(&self, line: &[(f64, f64)]) -> Vec<Vec<Point<Pixels>>> {
        if let Some(lean) = self.lean {
            return self.cut(lean, line, false);
        }
        let mut parts: Vec<Vec<Point<Pixels>>> = Vec::new();
        let mut last: Option<((f64, f64), bool)> = None;
        for at in faceted(line) {
            let (place, shows) = self.laid(at);
            match last {
                Some((from, true)) if !shows => {
                    if let Some(part) = parts.last_mut() {
                        part.push(self.rim_between(from, at));
                    }
                }
                Some((from, false)) if shows => parts.push(vec![self.rim_between(at, from), place]),
                None if shows => parts.push(vec![place]),
                _ if shows => parts.last_mut().expect("a part under way").push(place),
                _ => {}
            }
            last = Some((at, shows));
        }
        parts.retain(|part| part.len() > 1);
        parts
    }

    /// Where the way from a point that shows to one that does not leaves the globe.
    fn rim_between(&self, shown: (f64, f64), hidden: (f64, f64)) -> Point<Pixels> {
        let (mut near, mut far) = (shown, hidden);
        for _ in 0..8 {
            let middle = ((near.0 + far.0) / 2.0, (near.1 + far.1) / 2.0);
            if self.laid(middle).1 {
                near = middle;
            } else {
                far = middle;
            }
        }
        self.world(near)
    }

    /// A ring on the screen, to be filled: one that goes behind a globe follows its rim there. Empty
    /// when none of it shows.
    pub(crate) fn ring(&self, ring: &[Position], near: f64) -> Vec<Point<Pixels>> {
        let near = run_on(self.camera.center.1, near);
        let on_square: Vec<_> = ring
            .iter()
            .map(|&(lat, lon)| mercator((lat, run_on(near, lon))))
            .collect();
        self.world_ring(&on_square)
    }

    /// As [`Self::ring`], for one on the world's square.
    pub(crate) fn world_ring(&self, ring: &[(f64, f64)]) -> Vec<Point<Pixels>> {
        if let Some(lean) = self.lean {
            return self.cut(lean, ring, true).into_iter().next().unwrap_or_default();
        }
        let Some(ball) = &self.ball else {
            return ring.iter().map(|&at| self.world(at)).collect();
        };
        let mut whole = ring.to_vec();
        whole.extend(ring.first().copied());
        let laid: Vec<_> = faceted(&whole).into_iter().map(|at| self.laid(at)).collect();
        if !laid.iter().any(|(_, shows)| *shows) {
            return Vec::new();
        }
        if ball.share < 1.0 {
            return laid.into_iter().map(|(at, _)| at).collect();
        }
        let (middle, radius) = (self.bounds.center(), ball.seen());
        let angle = |at: Point<Pixels>| (at.y - middle.y).to_f64().atan2((at.x - middle.x).to_f64());
        let mut points = Vec::with_capacity(laid.len());
        let mut last: Option<(Point<Pixels>, bool)> = None;
        for (at, shows) in laid {
            // two points behind it stand apart on the rim: the way between them is along it
            if let (Some((from, false)), false) = (last, shows) {
                let (start, turn) = (angle(from), angle(at) - angle(from));
                let turn = turn - (turn / (2.0 * PI)).round() * 2.0 * PI;
                let steps = (turn.abs() / 0.05).ceil() as usize;
                points.extend((1..steps).map(|step| {
                    let (sin, cos) = (start + turn * step as f64 / steps as f64).sin_cos();
                    middle + point(px((cos * radius) as f32), px((sin * radius) as f32))
                }));
            }
            points.push(at);
            last = Some((at, shows));
        }
        points
    }

    /// The position at a point on the screen.
    pub fn position(&self, at: Point<Pixels>) -> Position {
        let (x, y) = self.unworld(at);
        let (lat, lon) = unmercator((x, y.clamp(0.0, 1.0)));
        (lat, run_on(0.0, lon))
    }

    /// Whether a point on the screen is on the map.
    pub fn shows(&self, at: Point<Pixels>) -> bool {
        self.bounds.contains(&at)
    }

    /// Degrees of longitude a pixel spans in the middle of the map.
    pub(crate) fn degrees_per_pixel(&self) -> f64 {
        360.0 / self.scale
    }

    /// The number of meters in one pixel at the center of the map.
    pub fn meters_per_pixel(&self) -> f64 {
        2.0 * PI * EARTH_RADIUS * self.camera.center.0.to_radians().cos() / self.scale
    }

    /// Where another view's box lies in this one, were both turned alike.
    pub(crate) fn place_of(&self, other: &Self) -> Bounds<Pixels> {
        if let (Some(here), Some(there)) = (self.globe(), other.globe()) {
            // a globe rolls in its place
            let size = other.bounds.size.map(|side| side * (here / there));
            return Bounds::centered_at(self.bounds.center(), size);
        }
        let (x, y) = other.unworld(other.bounds.center());
        let middle = self.world((x + (self.middle.0 - x).round(), y));
        let size = other.bounds.size.map(|side| side * (self.scale / other.scale) as f32);
        Bounds::new(middle - point(size.width / 2.0, size.height / 2.0), size)
    }

    /// The least part of the world's square that holds the view, however it is turned.
    pub(crate) fn world_box(&self) -> [f64; 4] {
        let b = self.bounds;
        let corners = [b.origin, b.top_right(), b.bottom_right(), b.bottom_left()];
        let around = |points: &mut dyn Iterator<Item = Point<Pixels>>| {
            points
                .map(|at| self.unworld(at))
                .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |[l, t, r, u], (x, y)| {
                    [l.min(x), t.min(y), r.max(x), u.max(y)]
                })
        };
        if self.ball.is_none() {
            return around(&mut corners.into_iter());
        }
        // what a globe shows bends out between the corners, and round a pole it is every longitude
        let sides = (0..4).flat_map(|side| {
            let (from, to) = (corners[side], corners[(side + 1) % 4]);
            (0..16).map(move |step| from + (to - from) * (step as f32 / 16.0))
        });
        let [mut left, mut top, mut right, mut bottom] = around(&mut sides.into_iter());
        for (y, edge) in [(0.0, &mut top), (1.0, &mut bottom)] {
            let (place, shows) = self.laid((self.middle.0, y));
            if shows && b.contains(&place) {
                *edge = y;
                (left, right) = (self.middle.0 - 0.5, self.middle.0 + 0.5);
            }
        }
        [left, top, right, bottom]
    }

    /// The bounds of the view.
    pub fn view(&self) -> MapBounds {
        let [left, top, right, bottom] = self.world_box();
        let (north, west) = unmercator((left, top.max(0.0)));
        let (south, east) = unmercator((right, bottom.min(1.0)));
        [west, south, east, north]
    }
}

/// A line on the world's square with points added where two stand far apart, so it bends on a globe.
fn faceted(line: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut points: Vec<(f64, f64)> = line.first().copied().into_iter().collect();
    for pair in line.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let steps = (dx.abs().max(dy.abs()) / FACET).ceil().max(1.0);
        points.extend((1..steps as usize).map(|step| {
            let share = step as f64 / steps;
            (from.0 + dx * share, from.1 + dy * share)
        }));
        points.push(to);
    }
    points
}

/// How a move eases.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Ease {
    /// Slow at both ends.
    InOut,
    /// Fast at first, slowing to its end, as a moving track glides.
    Out,
}

impl Ease {
    pub fn at(self, t: f64) -> f64 {
        match self {
            Ease::InOut => t * t * (3.0 - 2.0 * t),
            Ease::Out => 1.0 - (1.0 - t) * (1.0 - t),
        }
    }
}

/// A move of the camera under way.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Flight {
    pub from: Camera,
    pub to: Camera,
    pub seconds: f64,
    pub ease: Ease,
    /// When it began, on the map's clock.
    pub began: f64,
}

impl Flight {
    /// The view now, and whether it has landed.
    pub fn at(&self, now: f64, still: bool) -> (Camera, bool) {
        let t = if still || self.seconds <= 0.0 {
            1.0
        } else {
            ((now - self.began) / self.seconds).clamp(0.0, 1.0)
        };
        if t >= 1.0 {
            return (self.to, true);
        }
        (self.from.toward(self.to, self.ease.at(t)), false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    const HARBOR: Position = (60.4, 5.27);

    fn room() -> Bounds<Pixels> {
        Bounds::new(point(px(20.0), px(10.0)), size(px(800.0), px(600.0)))
    }

    fn near(a: Point<Pixels>, b: Point<Pixels>) -> bool {
        (a.x - b.x).abs() < px(0.01) && (a.y - b.y).abs() < px(0.01)
    }

    #[test]
    fn a_point_comes_back_from_the_screen_however_the_map_is_turned() {
        for bearing in [0.0, 47.0, 270.0] {
            let map = Projection::new(Camera::new(HARBOR, 7.5).bearing(bearing), room());
            assert!(near(map.at(HARBOR), room().center()));
            let there = point(px(300.0), px(450.0));
            assert!(near(map.at(map.position(there)), there));
        }
    }

    #[test]
    fn an_older_view_lies_where_it_was_looked_at() {
        let was = Projection::new(Camera::new((0.0, 179.9), 4.0).bearing(30.0), room());
        let now = Projection::new(Camera::new((2.0, -179.0), 5.0).bearing(30.0), room());
        let place = now.place_of(&was);
        assert_eq!(place.size, room().size.map(|side| side * 2.0));
        assert!(near(place.origin, now.at(was.position(room().origin))));
    }

    #[test]
    fn the_bearing_is_up() {
        let map = Projection::new(Camera::new((0.0, 0.0), 4.0).bearing(90.0), room());
        let east = map.at((0.0, 10.0));
        assert!((east.x - room().center().x).abs() < px(0.01) && east.y < room().center().y);
    }

    #[test]
    fn a_shape_across_the_date_line_stays_whole() {
        let map = Projection::new(Camera::new((0.0, 175.0), 4.0), room());
        assert!(map.at_near((0.0, -178.0), 179.0).x > map.at_near((0.0, 179.0), 179.0).x);
    }

    #[test]
    fn framing_shows_the_bounds_with_room_around() {
        let bounds = [4.0, 59.0, 7.0, 62.5];
        let map = Projection::new(Camera::framing(bounds, room().size, 24.0, 22.0), room());
        let (top, bottom) = (map.at((62.5, 4.0)), map.at((59.0, 7.0)));
        assert!((top.y - room().top() - px(24.0)).abs() < px(0.1));
        assert!((room().bottom() - bottom.y - px(24.0)).abs() < px(0.1));
        assert!(top.x >= room().left() + px(24.0) && bottom.x <= room().right() - px(24.0));
    }

    #[test]
    fn bounds_across_the_date_line_are_framed_there() {
        let fiji = Camera::framing([177.0, -20.0, -178.0, -12.0], room().size, 24.0, 22.0).held(room().size, false);
        assert!((fiji.center.1 - 179.5).abs() < 1e-9 && fiji.zoom > 5.0);
    }

    #[test]
    fn the_world_fills_the_view_from_top_to_bottom() {
        let held = Camera::new((89.0, 190.0), 0.0).held(room().size, false);
        let map = Projection::new(held, room());
        let [_, top, _, bottom] = map.world_box();
        assert!(top >= -1e-9 && bottom <= 1.0 + 1e-9);
        assert!((held.center.1 + 170.0).abs() < 1e-9);
    }

    #[test]
    fn a_map_leans_by_its_zoom() {
        let lean = ZoomPitch::default();
        assert_eq!([lean.at(9.0), lean.at(12.0), lean.at(15.0)], [0.0, 22.5, 45.0]);
        assert_eq!(ZoomPitch { to: 10.0, ..lean }.at(10.0), 45.0);
        assert_eq!(ZoomPitch { pitch: 89.0, ..lean }.at(20.0), 60.0);
        let flat = Projection::new(Camera::new(HARBOR, 14.0).bearing(30.0), room());
        assert_eq!(flat.leaning(0.0), flat);
        let map = flat.leaning(45.0);
        assert!(near(map.at(HARBOR), room().center()));
        for there in [point(px(30.0), px(20.0)), point(px(700.0), px(600.0))] {
            assert!(near(map.at(map.position(there)), there));
        }
        // the head of the map shows more of the ground than its foot
        let across = |y: f32| {
            let (from, to) = (
                map.unworld(point(px(20.0), px(y))),
                map.unworld(point(px(820.0), px(y))),
            );
            (from.0 - to.0).hypot(from.1 - to.1)
        };
        assert!(across(10.0) > 1.8 * across(610.0));
    }

    #[test]
    fn what_is_behind_the_eye_is_cut_off() {
        let map = Projection::new(Camera::new(HARBOR, 14.0), room()).leaning(45.0);
        let (lat, lon) = HARBOR;
        assert!(map.sees(HARBOR) && !map.sees((lat - 1.0, lon)) && map.sees((lat + 1.0, lon)));
        // a ring round all of it still fills the view
        let ring = [
            (lat - 1.0, lon - 1.0),
            (lat - 1.0, lon + 1.0),
            (lat + 1.0, lon + 1.0),
            (lat + 1.0, lon - 1.0),
        ];
        let seen = map.ring(&ring, lon);
        assert_eq!(seen.len(), 4);
        let foot = seen.iter().map(|at| at.y).fold(px(0.0), Pixels::max);
        assert!(foot > room().bottom());
        assert!(map.ring(&ring.map(|(lat, lon)| (lat - 3.0, lon)), lon).is_empty());
        // a line down through the middle ends below the map, straight under it
        let parts = map.line(&[(lat + 0.01, lon), (lat - 1.0, lon), (lat + 0.01, lon)], lon);
        assert_eq!(parts.len(), 2);
        assert!((parts[0][1].x - room().center().x).abs() < px(0.1) && parts[0][1].y > room().bottom());
    }

    #[test]
    fn a_leaning_map_is_dragged_by_the_place_under_the_hand() {
        let map = Projection::new(Camera::new(HARBOR, 14.0), room()).leaning(45.0);
        let (from, to) = (point(px(200.0), px(500.0)), point(px(500.0), px(100.0)));
        let place = map.position(from);
        let moved = Projection::new(map.dragged(from, to), room()).leaning(45.0);
        assert!(near(moved.at(place), to));
    }

    fn globe(center: Position, zoom: f64) -> Projection {
        Projection::new(Camera::new(center, zoom), room()).round(1.0)
    }

    #[test]
    fn a_globe_shows_one_side_of_the_earth() {
        let map = globe((20.0, 10.0), 1.0);
        assert!(near(map.at((20.0, 10.0)), room().center()));
        assert!(map.sees((50.0, 30.0)) && !map.sees((-20.0, -170.0)) && !map.sees((20.0, 110.0)));
        for at in [(55.0, 30.0), (-30.0, -20.0), (20.0, 60.0)] {
            let (lat, lon) = map.position(map.at(at));
            assert!(
                (lat - at.0).abs() < 1e-3 && (lon - at.1).abs() < 1e-3,
                "{at:?}: {lat} {lon}"
            );
        }
        let radius = map.globe().unwrap();
        let away = |at: Point<Pixels>| (at - room().center()).magnitude() as f32;
        assert!(
            (away(map.at((-20.0, -100.0))) - radius).abs() < 0.01,
            "pushed to the rim"
        );
        assert!(map.on_earth(room().center()) && !map.on_earth(room().origin));
    }

    #[test]
    fn a_globe_is_whole_at_its_own_zoom_and_flat_close_in() {
        let zoom = whole_globe(room().size, 50.0);
        assert!((globe((50.0, 0.0), zoom).globe().unwrap() - 216.0).abs() < 0.01);
        assert_eq!(globe(HARBOR, 13.0).globe(), None);
        let (round, flat) = (globe(HARBOR, 9.0), Projection::new(Camera::new(HARBOR, 9.0), room()));
        let beside = (HARBOR.0 + 0.2, HARBOR.1 + 0.3);
        assert!((round.at(beside) - flat.at(beside)).magnitude() < 3.0);
    }

    #[test]
    fn a_line_over_the_rim_ends_there() {
        let map = globe((0.0, 0.0), 1.0);
        let parts = map.line(&[(0.0, -10.0), (0.0, 120.0)], 0.0);
        assert_eq!(parts.len(), 1);
        let end = *parts[0].last().unwrap();
        let out = (end.x - room().center().x).as_f32();
        assert!((out - map.globe().unwrap()).abs() < 1.0);
        assert!(map.line(&[(0.0, 170.0), (0.0, 190.0)], 180.0).is_empty());
    }

    #[test]
    fn a_ring_behind_the_globe_follows_the_rim() {
        let map = globe((0.0, 0.0), 1.0);
        let ring = map.ring(&[(-40.0, 40.0), (40.0, 40.0), (40.0, 120.0), (-40.0, 120.0)], 80.0);
        let (middle, radius) = (room().center(), f64::from(map.globe().unwrap()));
        // between two points no further apart than a facet the way is never through the globe
        for pair in ring.windows(2) {
            assert!((pair[1] - pair[0]).magnitude() < radius * 0.12);
        }
        assert!(ring.iter().all(|at| (*at - middle).magnitude() <= radius + 0.01));
        assert!(map.ring(&[(-5.0, 175.0), (5.0, 175.0), (5.0, 185.0)], 180.0).is_empty());
    }

    #[test]
    fn a_globe_rolls_under_the_hand_and_keeps_its_size() {
        let map = globe((10.0, 0.0), 1.0);
        let next = Projection::new(map.pulled(point(px(30.0), px(40.0))), room()).round(1.0);
        assert!(next.camera.center.0 > 10.0 && next.camera.center.1 < 0.0);
        assert!((next.globe().unwrap() - map.globe().unwrap()).abs() < 0.01);
        let there = next.at((10.0, 0.0)) - room().center();
        assert!((there.x - px(30.0)).abs() < px(3.0) && (there.y - px(40.0)).abs() < px(3.0));
    }

    #[test]
    fn a_globe_over_a_pole_shows_every_longitude() {
        let [left, top, right, _] = globe((80.0, 20.0), 1.0).world_box();
        assert_eq!((right - left, top), (1.0, 0.0));
    }

    #[test]
    fn a_flight_eases_to_its_end_and_lands() {
        let flight = Flight {
            from: Camera::new((50.0, 0.0), 4.0),
            to: Camera::new((60.0, 10.0), 10.0).bearing(350.0),
            seconds: 1.0,
            ease: Ease::InOut,
            began: 5.0,
        };
        let (start, landed) = flight.at(5.0, false);
        assert!(!landed && (start.center.0 - 50.0).abs() < 1e-9 && start.zoom == 4.0);
        let (half, landed) = flight.at(5.5, false);
        assert!(!landed && (half.zoom - 7.0).abs() < 1e-9 && (half.bearing - 355.0).abs() < 1e-9);
        assert_eq!(flight.at(6.0, false), (flight.to, true));
        assert_eq!(
            flight.at(5.0, true),
            (flight.to, true),
            "with motion off it goes at once"
        );
    }
}
