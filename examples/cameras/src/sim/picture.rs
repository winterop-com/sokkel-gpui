//! One picture of a camera's view at a moment, as the web's `drawPicture` paints it on a canvas:
//! the sky, then the water with its far shore, swell and quay, or the ground with its buildings,
//! road and path; what moves through it, farthest first; and a little grain, as a camera has.
//!
//! These are the picture's own colors, what the camera sees and not the interface, so they are the
//! scene's and not tokens.

use image::RgbaImage;
use tidevann_shared::clips::Seeded;
use tidevann_shared::clips::canvas::{Canvas, Shape, color, down, hsl, hsla};
use tiny_skia::Color;

use super::world::{BUILDINGS, CameraSpec, HORIZON, Label, SceneKind, Seen, View, WIDE, daylight, seen_at};

/// `#rrggbb`, as see-through as `alpha` says.
fn hex(written: &str, alpha: f64) -> Color {
    let part = |at: usize| f64::from(u8::from_str_radix(&written[at..at + 2], 16).unwrap_or(0)) / 255.0;
    color(part(1), part(3), part(5), alpha)
}

/// The numbers from 0 up to the panorama's width, a step at a time, as the web's loops add them up.
fn across(from: f64, step: f64) -> impl Iterator<Item = f64> {
    std::iter::successors(Some(from), move |x| Some(x + step)).take_while(|x| *x <= WIDE)
}

/// The view a picture is painted through: from the panorama to the picture's pixels.
struct Lens {
    view: View,
    w: f64,
    h: f64,
}

impl Lens {
    fn x(&self, x: f64) -> f64 {
        (x - self.view.x) * self.wide()
    }

    fn y(&self, y: f64) -> f64 {
        (y - self.view.y) * self.tall()
    }

    /// The pixels one of the panorama's units takes, across and down.
    fn wide(&self) -> f64 {
        self.view.zoom * self.w
    }

    fn tall(&self) -> f64 {
        self.view.zoom * self.h
    }

    /// A band across the whole picture, from one height to another.
    fn band(&self, c: &mut Canvas, from: f64, to: f64, fill: Color) {
        c.rect(0.0, self.y(from), self.w, self.y(to) - self.y(from), fill);
    }

    /// A box by the panorama's units.
    fn piece(&self, c: &mut Canvas, (x, y): (f64, f64), (w, h): (f64, f64), fill: Color) {
        c.rect(self.x(x), self.y(y), w * self.wide(), h * self.tall(), fill);
    }
}

/// A camera's view at second `t`, `width` by `height` pixels.
pub fn paint(camera: &CameraSpec, view: View, t: f64, (width, height): (u32, u32)) -> RgbaImage {
    let mut canvas = Canvas::new(width, height);
    let c = &mut canvas;
    let lens = Lens { view, w: c.w, h: c.h };
    let light = daylight(t);
    let sky = [
        (0.0, hsl(210.0, 45.0, 20.0 + 50.0 * light)),
        (1.0, hsl(205.0, 35.0, 35.0 + 45.0 * light)),
    ];
    // down to where the land or the water lies over it
    let foot = (lens.y(HORIZON).ceil() + 1.0).clamp(0.0, lens.h);
    c.rect(0.0, 0.0, lens.w, foot, down(lens.y(0.0), lens.y(HORIZON), &sky));
    match camera.kind {
        SceneKind::Water => water(c, &lens, camera, light, t),
        SceneKind::Land => land(c, &lens, camera, light),
    }
    let mut seen = seen_at(camera.id, t);
    seen.sort_by(|a, b| a.foot[1].total_cmp(&b.foot[1]));
    for one in &seen {
        mover(c, &lens, one, light, t);
    }
    // a little grain, as a camera has
    let mut random = Seeded::new((t * 8.0).floor().rem_euclid(4_294_967_296.0) as u32);
    for _ in 0..80 {
        let (x, y) = (random.draw() * lens.w, random.draw() * lens.h);
        c.rect(x, y, 2.0, 2.0, color(0.0, 0.0, 0.0, 0.05));
    }
    canvas.image()
}

/// The water, the far shore, the swell's lines and the quay along the bottom.
fn water(c: &mut Canvas, lens: &Lens, camera: &CameraSpec, light: f64, t: f64) {
    lens.band(c, HORIZON, 1.0, hsl(200.0, 35.0, 14.0 + 28.0 * light));
    let hill = |x: f64| HORIZON - 0.02 - 0.03 * (x * 3.0 + f64::from(camera.seed)).sin().abs();
    let far = lens.y(HORIZON);
    let shore = std::iter::once((lens.x(0.0), far))
        .chain(across(0.0, 0.1).map(|x| (lens.x(x), lens.y(hill(x)))))
        .chain([(lens.x(WIDE), far)]);
    c.fill(Shape::closed(shore), hsl(150.0, 15.0, 12.0 + 22.0 * light));
    let width = (lens.tall() * 0.002).max(1.0);
    for line in 0..9 {
        let line = f64::from(line);
        let y = HORIZON + 0.04 + line * 0.045;
        let swell = |x: f64| y + (x * 9.0 + t * 0.8 + line).sin() * 0.004;
        let points = across(0.0, 0.05).map(|x| (lens.x(x), lens.y(swell(x))));
        c.stroke(Shape::open(points), width, hsla(200.0, 30.0, 30.0 + 30.0 * light, 0.35));
    }
    lens.band(c, 0.8, 1.0, hsl(30.0, 8.0, 22.0 + 30.0 * light));
    for x in across(0.05, 0.25) {
        lens.piece(c, (x, 0.79), (0.012, 0.03), hsl(30.0, 8.0, 14.0 + 20.0 * light));
    }
}

/// The ground and its buildings, the road with its middle line, and the path beside it.
fn land(c: &mut Canvas, lens: &Lens, camera: &CameraSpec, light: f64) {
    lens.band(c, HORIZON, 1.0, hsl(95.0, 18.0, 14.0 + 26.0 * light));
    let seen = 0.5 + 0.5 * light;
    for building in BUILDINGS.get(camera.id).into_iter().flatten() {
        let top = HORIZON - building.h;
        let wall = hex(building.color, seen);
        lens.piece(c, (building.x, top), (building.w, building.h), wall);
        // lit windows after dark
        if light < 0.6 {
            let end = building.x + building.w - 0.02;
            let mut x = building.x + 0.015;
            while x < end {
                lens.piece(c, (x, top + 0.03), (0.008, 0.015), hex("#f3d27a", seen));
                x += 0.03;
            }
        }
    }
    lens.band(c, 0.6, 0.82, hsl(220.0, 6.0, 14.0 + 22.0 * light));
    for x in across(0.0, 0.08) {
        lens.piece(c, (x, 0.705), (0.04, 0.006), hsl(48.0, 70.0, 40.0 + 30.0 * light));
    }
    lens.band(c, 0.84, 1.0, hsl(35.0, 10.0, 26.0 + 30.0 * light));
}

/// A vessel, a vehicle or a person, in its box.
fn mover(c: &mut Canvas, lens: &Lens, one: &Seen, light: f64, t: f64) {
    let (x, y) = (lens.x(one.x * WIDE), lens.y(one.y));
    let (w, h) = (one.w * WIDE * lens.wide(), one.h * lens.tall());
    let body = hex(one.color, 1.0);
    // a part of it, by shares of its box
    let part = |c: &mut Canvas, left: f64, top: f64, wide: f64, tall: f64, fill: Color| {
        c.rect(x + w * left, y + h * top, w * wide, h * tall, fill);
    };
    let spot = |left: f64, top: f64| (x + w * left, y + h * top);
    match one.label {
        Label::Vessel => {
            let hull = [spot(0.0, 0.55), spot(1.0, 0.55), spot(0.88, 1.0), spot(0.1, 1.0)];
            c.fill(Shape::closed(hull), body);
            part(c, 0.3, 0.15, 0.35, 0.4, hex("#eceae4", 1.0));
            part(c, 0.45, 0.0, 0.05, 0.2, hex("#3a3f46", 1.0));
        }
        Label::Vehicle => {
            part(c, 0.0, 0.3, 1.0, 0.5, body);
            part(c, 0.2, 0.0, 0.55, 0.35, body);
            for at in [0.22, 0.78] {
                c.fill(Shape::circle(spot(at, 0.82), h * 0.17), hex("#16181c", 1.0));
            }
            if light < 0.6 {
                part(c, -0.02, 0.4, 0.06, 0.12, hex("#fff4c2", 1.0));
            }
        }
        Label::Person => {
            let step = (t * 6.0 + one.foot[0] * 40.0).sin() * 0.1;
            part(c, 0.15, 0.22, 0.7, 0.45, body);
            c.fill(Shape::circle(spot(0.5, 0.11), w * 0.38), hex("#e6c7a8", 1.0));
            for leg in [0.2 + step, 0.55 - step] {
                part(c, leg, 0.66, 0.25, 0.34, hex("#2b2f36", 1.0));
            }
        }
    }
}
