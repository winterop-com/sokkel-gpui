//! Where a map looks from, and the Web Mercator projection between the earth and the screen.

use std::f64::consts::PI;

use gpui::{Bounds, Pixels, Point, Size, point, px};

use crate::geodesy::{EARTH_RADIUS, across, normalize_bearing, run_on};
use crate::{MapBounds, Position};

/// The world's width at zoom 0; each zoom is twice the one before.
pub(crate) const WORLD: f64 = 512.0;
pub(crate) const MAX_ZOOM: f64 = 22.0;
/// Where Mercator's square world ends.
const EDGE: f64 = 85.051_129;

/// What the middle of the map shows, how far in, and which way is up.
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

    /// The view that frames `bounds` with `pad` around them, north up and no deeper than `most`. An
    /// east less than the west lies across the date line.
    pub fn framing(bounds: MapBounds, size: Size<Pixels>, pad: f32, most: f64) -> Self {
        let [west, south, east, north] = bounds;
        let (left, bottom) = mercator((south, west));
        let (right, top) = mercator((north, west + across(west, east)));
        let room = |side: Pixels| (side.to_f64() - f64::from(pad) * 2.0).max(1.0);
        let zoom = (room(size.width) / ((right - left).max(1e-9) * WORLD))
            .min(room(size.height) / ((bottom - top).max(1e-9) * WORLD))
            .log2()
            .clamp(0.0, most.clamp(0.0, MAX_ZOOM));
        Self::new(unmercator(((left + right) / 2.0, (top + bottom) / 2.0)), zoom)
    }

    /// The nearest view that shows nothing beyond the world's top and bottom.
    pub(crate) fn held(self, size: Size<Pixels>) -> Self {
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

/// A view laid on a place on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projection {
    pub camera: Camera,
    /// The map's box on the screen.
    pub bounds: Bounds<Pixels>,
    scale: f64,
    middle: (f64, f64),
    sin: f64,
    cos: f64,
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
        }
    }

    /// Where a position stands on the screen, on the turn of the world nearest the middle.
    pub fn at(&self, (lat, lon): Position) -> Point<Pixels> {
        self.world(mercator((lat, run_on(self.camera.center.1, lon))))
    }

    /// Where the points of one shape stand, on the turn of the world that holds `near`, so a shape
    /// across the date line stays whole.
    pub fn at_near(&self, (lat, lon): Position, near: f64) -> Point<Pixels> {
        let near = run_on(self.camera.center.1, near);
        self.world(mercator((lat, run_on(near, lon))))
    }

    /// Where a point of the world's square stands on the screen.
    pub(crate) fn world(&self, (x, y): (f64, f64)) -> Point<Pixels> {
        let (dx, dy) = ((x - self.middle.0) * self.scale, (y - self.middle.1) * self.scale);
        let turned = (dx * self.cos + dy * self.sin, dy * self.cos - dx * self.sin);
        self.bounds.center() + point(px(turned.0 as f32), px(turned.1 as f32))
    }

    pub(crate) fn unworld(&self, at: Point<Pixels>) -> (f64, f64) {
        let off = at - self.bounds.center();
        let (dx, dy) = (off.x.to_f64(), off.y.to_f64());
        (
            self.middle.0 + (dx * self.cos - dy * self.sin) / self.scale,
            self.middle.1 + (dx * self.sin + dy * self.cos) / self.scale,
        )
    }

    /// The position under a point on the screen.
    pub fn position(&self, at: Point<Pixels>) -> Position {
        let (x, y) = self.unworld(at);
        let (lat, lon) = unmercator((x, y.clamp(0.0, 1.0)));
        (lat, run_on(0.0, lon))
    }

    /// Whether a point on the screen lies on the map.
    pub fn shows(&self, at: Point<Pixels>) -> bool {
        self.bounds.contains(&at)
    }

    /// Meters a pixel spans in the middle of the map.
    pub fn meters_per_pixel(&self) -> f64 {
        2.0 * PI * EARTH_RADIUS * self.camera.center.0.to_radians().cos() / self.scale
    }

    /// Where another view's box lies in this one, were both turned alike.
    pub(crate) fn place_of(&self, other: &Self) -> Bounds<Pixels> {
        let (x, y) = other.unworld(other.bounds.center());
        let middle = self.world((x + (self.middle.0 - x).round(), y));
        let size = other.bounds.size.map(|side| side * (self.scale / other.scale) as f32);
        Bounds::new(middle - point(size.width / 2.0, size.height / 2.0), size)
    }

    /// The least part of the world's square that holds the view, however it is turned.
    pub(crate) fn world_box(&self) -> [f64; 4] {
        let b = self.bounds;
        [b.origin, b.top_right(), b.bottom_left(), b.bottom_right()]
            .into_iter()
            .map(|corner| self.unworld(corner))
            .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |[l, t, r, u], (x, y)| {
                [l.min(x), t.min(y), r.max(x), u.max(y)]
            })
    }

    /// The bounds the view shows.
    pub fn view(&self) -> MapBounds {
        let [left, top, right, bottom] = self.world_box();
        let (north, west) = unmercator((left, top.max(0.0)));
        let (south, east) = unmercator((right, bottom.min(1.0)));
        [west, south, east, north]
    }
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
    fn at(self, t: f64) -> f64 {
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
        let fiji = Camera::framing([177.0, -20.0, -178.0, -12.0], room().size, 24.0, 22.0).held(room().size);
        assert!((fiji.center.1 - 179.5).abs() < 1e-9 && fiji.zoom > 5.0);
    }

    #[test]
    fn the_world_fills_the_view_from_top_to_bottom() {
        let held = Camera::new((89.0, 190.0), 0.0).held(room().size);
        let map = Projection::new(held, room());
        let [_, top, _, bottom] = map.world_box();
        assert!(top >= -1e-9 && bottom <= 1.0 + 1e-9);
        assert!((held.center.1 + 170.0).abs() < 1e-9);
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
