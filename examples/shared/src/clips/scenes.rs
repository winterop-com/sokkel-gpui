//! The pictures the clips are made of, as sokkel-ui's `examples/shared/clips/scenes.ts` draws them.
//! Each clip names its scene, its hues and its seed, so no two look alike. The numbers, the seeded
//! randomness and the order things are drawn in are the web's.

use std::f64::consts::TAU;
use std::sync::Arc;

use gpui::RenderImage;
use image::{Frame, RgbaImage};
use tiny_skia::Color;

use super::canvas::{Canvas, Hand, Shape, color, down, hsl, hsla, linear, radial, white};

/// The scenes a clip can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SceneKind {
    Sea,
    Lighthouse,
    Train,
    Peaks,
    Aurora,
    Rain,
    Tide,
    Islands,
    Fields,
}

impl SceneKind {
    pub const ALL: [SceneKind; 9] = [
        Self::Sea,
        Self::Lighthouse,
        Self::Train,
        Self::Peaks,
        Self::Aurora,
        Self::Rain,
        Self::Tide,
        Self::Islands,
        Self::Fields,
    ];
}

/// What a clip draws.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneSpec {
    pub kind: SceneKind,
    /// Two hues, in degrees on the color wheel.
    pub hue: f64,
    pub accent: f64,
    pub seed: u32,
    /// The words on its title card.
    pub title: String,
    pub channel: String,
    /// Seconds.
    pub duration: f64,
}

/// A small seeded random source: the same numbers for the same seed, as the web's `seeded` gives.
#[derive(Clone, Debug)]
pub struct Seeded(u32);

impl Seeded {
    pub fn new(seed: u32) -> Self {
        Self(seed)
    }

    /// The next number, from 0 up to 1.
    pub fn draw(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let state = self.0;
        let mut mixed = (state ^ (state >> 15)).wrapping_mul(1 | state);
        mixed = mixed.wrapping_add((mixed ^ (mixed >> 7)).wrapping_mul(61 | mixed)) ^ mixed;
        f64::from(mixed ^ (mixed >> 14)) / 4_294_967_296.0
    }
}

/// How long the title card stands at the start, in seconds, fading over its last.
const CARD: f64 = 3.0;

/// The clip's frame at second `t`, `width` by `height` pixels: its scene, the channel and the time in
/// its corners and, with `card`, the title card over the first seconds.
pub fn paint(spec: &SceneSpec, t: f64, (width, height): (u32, u32), card: bool) -> RgbaImage {
    let mut canvas = Canvas::new(width, height);
    let c = &mut canvas;
    match spec.kind {
        SceneKind::Sea => sea(c, spec, t),
        SceneKind::Lighthouse => lighthouse(c, spec, t),
        SceneKind::Train => train(c, spec, t),
        SceneKind::Peaks => peaks(c, spec, t),
        SceneKind::Aurora => aurora(c, spec, t),
        SceneKind::Rain => rain(c, spec, t),
        SceneKind::Tide => tide(c, spec, t),
        SceneKind::Islands => islands(c, spec, t),
        SceneKind::Fields => fields(c, spec, t),
    }
    corners(c, spec, t);
    if card && t < CARD {
        title(c, spec, (CARD - t).min(1.0));
    }
    let (width, height) = (canvas.w as u32, canvas.h as u32);
    RgbaImage::from_raw(width, height, canvas.pixels()).expect("a pixel for each place")
}

/// [`paint`] as gpui draws a picture. One is kept on the graphics card until the app drops it by
/// [`gpui::App::drop_image`], as a player does with the frame before.
pub fn frame(spec: &SceneSpec, t: f64, size: (u32, u32), card: bool) -> Arc<RenderImage> {
    let mut image = paint(spec, t, size, card);
    // gpui takes blue first
    image.pixels_mut().for_each(|pixel| pixel.0.swap(0, 2));
    Arc::new(RenderImage::new(vec![Frame::new(image)]))
}

fn corners(c: &mut Canvas, spec: &SceneSpec, t: f64) {
    let (w, h) = (c.w, c.h);
    let size = (h * 0.03).round();
    let ink = white(0.55);
    let clock = format!("{}:{:02}", (t / 60.0).floor(), (t % 60.0).floor());
    let left = |text: &str, hand: Hand| w - hand.width(text, size) - w * 0.03;
    let (channel, time) = (left(&spec.channel, Hand::Sans), left(&clock, Hand::Mono));
    c.text((channel, h - h * 0.045), &spec.channel, Hand::Sans, size, ink);
    c.text((time, h * 0.07), &clock, Hand::Mono, size, ink);
}

fn title(c: &mut Canvas, spec: &SceneSpec, alpha: f64) {
    let (w, h) = (c.w, c.h);
    c.rect(0.0, h * 0.34, w, h * 0.32, color(0.0, 0.0, 0.0, 0.45 * alpha));
    let size = (h * 0.06).round();
    let mut lines = wrap(&spec.title, size, w * 0.84);
    lines.truncate(2);
    for (nth, line) in lines.iter().enumerate() {
        let at = (w * 0.08, h * 0.45 + nth as f64 * h * 0.08);
        c.text(at, line, Hand::Sans, size, white(alpha));
    }
    let under = (w * 0.08, h * 0.45 + lines.len() as f64 * h * 0.08 + h * 0.01);
    c.text(
        under,
        &spec.channel,
        Hand::Sans,
        (h * 0.035).round(),
        white(0.8 * alpha),
    );
}

/// `text` in lines no wider than `width`, a longer word on one of its own.
fn wrap(text: &str, size: f64, width: f64) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ') {
        match lines.last_mut() {
            Some(line) if Hand::Sans.width(&format!("{line} {word}"), size) <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

fn sky(c: &mut Canvas, top: Color, foot: Color, until: f64) {
    let (w, h) = (c.w, c.h * until);
    c.rect(0.0, 0.0, w, h, down(0.0, h, &[(0.0, top), (1.0, foot)]));
}

/// A band of water or hills whose top edge is a sum of slow waves, filled down to the foot.
fn wave(c: &mut Canvas, base: f64, height: f64, length: f64, shift: f64, fill: Color) {
    let (w, h) = (c.w, c.h);
    let edge = (0..=((w + 8.0) / 8.0) as usize).map(|step| {
        let x = step as f64 * 8.0;
        let slow = ((x / length) * TAU + shift).sin() * height;
        let quick = ((x / (length * 0.37)) * TAU - shift * 1.7).sin() * height * 0.3;
        (x, base + slow + quick)
    });
    c.fill(Shape::closed([(0.0, h)].into_iter().chain(edge).chain([(w, h)])), fill);
}

fn stars(c: &mut Canvas, seed: u32, t: f64, count: usize, until: f64) {
    let mut random = Seeded::new(seed);
    for _ in 0..count {
        let x = random.draw() * c.w;
        let y = random.draw() * c.h * until;
        let pace = 0.6 + random.draw() * 1.4;
        let twinkle = 0.45 + 0.55 * (t * pace + random.draw() * 6.0).sin().abs();
        let size = if random.draw() < 0.1 { 2.2 } else { 1.2 };
        let side = size * (c.w / 1280.0) + 0.6;
        c.rect(x, y, side, side, white(twinkle * 0.85));
    }
}

fn boat(c: &mut Canvas, at: (f64, f64), scale: f64, tilt: f64, fill: Color) {
    let hull = [(-40.0, 0.0), (40.0, 0.0), (28.0, 14.0), (-30.0, 14.0)];
    let mast = [(-2.0, -46.0), (2.0, -46.0), (2.0, 0.0), (-2.0, 0.0)];
    let sail = [(4.0, -44.0), (34.0, -6.0), (4.0, -6.0)];
    for part in [&hull[..], &mast, &sail] {
        c.fill_turned(Shape::closed(part.iter().copied()), fill, at, tilt, scale);
    }
}

fn sea(c: &mut Canvas, spec: &SceneSpec, t: f64) {
    let (w, h, hue, accent) = (c.w, c.h, spec.hue, spec.accent);
    let progress = t / spec.duration;
    let (top, foot) = (
        hsl(hue, 55.0, 22.0 + progress * 20.0),
        hsl(accent, 75.0, 62.0 + progress * 8.0),
    );
    sky(c, top, foot, 0.62);
    let sun_y = h * (0.62 - progress * 0.32);
    let reach = h * 0.22;
    let sun = [
        (0.0, hsl(accent + 20.0, 95.0, 88.0)),
        (0.25, hsla(accent + 10.0, 90.0, 70.0, 0.9)),
        (1.0, hsla(accent, 90.0, 60.0, 0.0)),
    ];
    let glow = radial((w * 0.68, sun_y), reach, &sun);
    c.rect(w * 0.68 - reach, sun_y - reach, h * 0.44, h * 0.44, glow);
    let water = [(0.0, hsl(hue, 50.0, 38.0)), (1.0, hsl(hue, 60.0, 14.0))];
    c.rect(0.0, h * 0.6, w, h * 0.4, down(h * 0.6, h, &water));
    // the sun's path on the water
    for nth in 0..14 {
        let nth = f64::from(nth);
        let width = (w * 0.05 + nth * w * 0.01) * (0.6 + 0.4 * (t * 2.0 + nth).sin());
        let ink = hsla(accent + 15.0, 90.0, 80.0, 0.35 - nth * 0.02);
        c.rect(
            w * 0.68 - width / 2.0,
            h * 0.63 + nth * h * 0.025,
            width,
            h * 0.006,
            ink,
        );
    }
    wave(c, h * 0.7, h * 0.012, w * 0.5, t * 0.8, hsla(hue, 45.0, 30.0, 0.7));
    let at = (w * (0.1 + progress * 0.5), h * 0.72 + (t * 1.6).sin() * h * 0.008);
    boat(c, at, w / 1280.0, (t * 1.6 + 1.0).sin() * 0.05, hsl(hue, 40.0, 10.0));
    wave(
        c,
        h * 0.78,
        h * 0.018,
        w * 0.42,
        t * 1.2 + 2.0,
        hsla(hue, 50.0, 24.0, 0.85),
    );
    wave(
        c,
        h * 0.88,
        h * 0.024,
        w * 0.33,
        t * 1.6 + 4.0,
        hsla(hue, 55.0, 17.0, 0.95),
    );
}

fn lighthouse(c: &mut Canvas, spec: &SceneSpec, t: f64) {
    let (w, h, hue, accent) = (c.w, c.h, spec.hue, spec.accent);
    sky(c, hsl(hue, 60.0, 6.0), hsl(hue, 50.0, 24.0), 0.75);
    stars(c, spec.seed, t, 140, 0.7);
    c.fill(
        Shape::circle((w * 0.18, h * 0.2), h * 0.05),
        hsla(accent, 30.0, 92.0, 0.9),
    );
    let mut headland = Shape::open([(w * 0.55, h)]);
    headland.bend((w * 0.62, h * 0.66), (w * 0.78, h * 0.64));
    headland.on((w, h * 0.62));
    headland.on((w, h));
    c.fill(headland, hsl(hue, 40.0, 8.0));
    let tower = w * 0.76;
    let walls = [
        (tower - w * 0.022, h * 0.65),
        (tower + w * 0.022, h * 0.65),
        (tower + w * 0.013, h * 0.36),
        (tower - w * 0.013, h * 0.36),
    ];
    c.fill(Shape::closed(walls), hsl(0.0, 0.0, 88.0));
    for band in 0..3 {
        let y = h * (0.42 + f64::from(band) * 0.08);
        c.rect(tower - w * 0.02, y, w * 0.04, h * 0.025, hsl(accent, 70.0, 45.0));
    }
    // the beam turning
    let angle = t * 1.1;
    let lamp = (tower, h * 0.34);
    let reach = w * 0.9;
    let end = lamp.0 + reach * angle.cos();
    let spread = reach * 0.12 * (angle.sin() + 0.2).abs();
    let light = [
        (0.0, hsla(accent + 20.0, 100.0, 85.0, 0.75)),
        (1.0, hsla(accent + 20.0, 100.0, 85.0, 0.0)),
    ];
    let beam = Shape::closed([lamp, (end, lamp.1 - spread), (end, lamp.1 + spread)]);
    c.fill(beam, linear(lamp, (end, lamp.1), &light));
    c.fill(Shape::circle(lamp, h * 0.018), hsl(accent + 20.0, 100.0, 85.0));
    wave(c, h * 0.82, h * 0.016, w * 0.4, t * 1.3, hsla(hue, 50.0, 12.0, 0.95));
    wave(c, h * 0.9, h * 0.02, w * 0.3, t * 1.8 + 3.0, hsl(hue, 55.0, 7.0));
}

fn ridge(c: &mut Canvas, seed: u32, base: f64, height: f64, fill: Color, offset: f64) {
    let (w, h) = (c.w, c.h);
    let mut random = Seeded::new(seed);
    let points: Vec<f64> = (0..14).map(|_| random.draw()).collect();
    let mut shape = vec![(0.0, h)];
    let step = w / 12.0;
    let mut x = -w;
    while x <= w * 2.0 {
        let nth = ((x + offset) / step).rem_euclid(14.0).floor() as usize % 14;
        shape.push((x, base - points[nth] * height));
        x += step;
    }
    shape.push((w, h));
    c.fill(Shape::closed(shape), fill);
}

fn train(c: &mut Canvas, spec: &SceneSpec, t: f64) {
    let (w, h, hue, accent) = (c.w, c.h, spec.hue, spec.accent);
    sky(c, hsl(hue, 55.0, 40.0), hsl(accent, 80.0, 72.0), 0.7);
    let sun = Shape::circle((w * 0.3, h * 0.38), h * 0.08);
    c.fill(sun, hsla(accent + 10.0, 90.0, 85.0, 0.9));
    ridge(c, spec.seed, h * 0.55, h * 0.18, hsl(hue, 25.0, 50.0), t * w / 60.0);
    let near = spec.seed.wrapping_add(1);
    ridge(c, near, h * 0.64, h * 0.12, hsl(accent, 35.0, 42.0), t * w / 25.0);
    c.rect(0.0, h * 0.7, w, h * 0.3, hsl(accent, 40.0, 30.0));
    c.rect(0.0, h * 0.715, w, h * 0.008, hsl(hue, 20.0, 18.0));
    let length = w * 0.75;
    let lap = 14.0;
    let x = ((t % lap) / lap) * (w + length * 1.4) - length * 1.2;
    for car in 0..6 {
        let left = x + f64::from(car) * (length / 6.0);
        let body = match car {
            5 => hsl(hue, 50.0, 30.0),
            _ => hsl(hue + 180.0, 25.0, 82.0),
        };
        c.rect(left, h * 0.655, length / 6.0 - w * 0.006, h * 0.058, body);
        for pane in 0..4 {
            let pane = left + (f64::from(pane) + 0.5) * (length / 26.0);
            c.rect(
                pane,
                h * 0.668,
                length / 40.0,
                h * 0.014,
                hsla(accent + 20.0, 90.0, 70.0, 0.9),
            );
        }
    }
    // poles rushing by in front, and the wires between them
    let spacing = w * 0.3;
    let shift = (t * w * 0.45) % spacing;
    let mut wires = Shape::new();
    for pole in -1..5 {
        let left = f64::from(pole) * spacing - shift;
        c.rect(left, h * 0.42, w * 0.008, h * 0.58, hsl(hue, 30.0, 14.0));
        c.rect(left - w * 0.02, h * 0.45, w * 0.048, h * 0.008, hsl(hue, 30.0, 14.0));
        wires.through([(left, h * 0.455)]);
        wires.bend((left + spacing / 2.0, h * 0.5), (left + spacing, h * 0.455));
    }
    c.stroke(wires, (h / 400.0).max(1.0), hsla(hue, 30.0, 14.0, 0.7));
}

fn peaks(c: &mut Canvas, spec: &SceneSpec, t: f64) {
    let (w, h, hue) = (c.w, c.h, spec.hue);
    let progress = t / spec.duration;
    let top = hsl(hue + progress * 40.0, 50.0, 30.0 + progress * 10.0);
    sky(c, top, hsl(spec.accent, 60.0, 75.0), 0.8);
    let seed = |by: u32| spec.seed.wrapping_add(by);
    ridge(c, seed(0), h * 0.5, h * 0.3, hsl(hue, 20.0, 70.0), t * 4.0);
    ridge(c, seed(7), h * 0.66, h * 0.25, hsl(hue, 25.0, 45.0), t * 9.0);
    ridge(c, seed(13), h * 0.84, h * 0.2, hsl(hue, 30.0, 22.0), t * 18.0);
    // snow falling
    let mut random = Seeded::new(seed(99));
    for flake in 0..160 {
        let speed = 0.04 + random.draw() * 0.08;
        let (from_x, from_y) = (random.draw(), random.draw());
        let size = (1.0 + random.draw() * 2.5) * (w / 1280.0);
        let y = ((from_y + t * speed) % 1.0) * h;
        let x = ((from_x + (t * 0.8 + f64::from(flake)).sin() * 0.01 + t * 0.006) % 1.0) * w;
        c.fill(Shape::circle((x, y), size), white(0.85));
    }
}

fn aurora(c: &mut Canvas, spec: &SceneSpec, t: f64) {
    let (w, h, hue, accent) = (c.w, c.h, spec.hue, spec.accent);
    sky(c, hsl(hue, 60.0, 5.0), hsl(hue, 45.0, 16.0), 0.7);
    stars(c, spec.seed, t, 180, 0.65);
    // curtains swaying
    let step = (w / 200.0).round().max(4.0);
    for curtain in 0..3 {
        let nth = f64::from(curtain);
        let tone = accent + nth * 25.0;
        let mut x = 0.0;
        while x < w {
            let sway = (x / (w * 0.18) + t * (0.3 + nth * 0.1) + nth).sin() * h * 0.06;
            let top = h * (0.12 + nth * 0.06) + sway;
            let bright = 0.18 + 0.14 * (x / (w * 0.05) + t * 1.4 + nth * 2.0).sin();
            let clear = hsla(tone, 90.0, 60.0, 0.0);
            let band = [(0.0, clear), (0.7, hsla(tone, 90.0, 60.0, bright)), (1.0, clear)];
            c.rect(x, top, step, h * 0.32, down(top, top + h * 0.32, &band));
            x += step;
        }
    }
    // the fjord's walls and their mirror in still water
    let walls = [
        (0.0, 0.68),
        (0.15, 0.48),
        (0.32, 0.62),
        (0.42, 0.68),
        (0.62, 0.68),
        (0.8, 0.5),
        (1.0, 0.58),
        (1.0, 0.68),
    ];
    c.fill(Shape::closed(walls.map(|(x, y)| (w * x, h * y))), hsl(hue, 40.0, 6.0));
    let water = [(0.0, hsl(accent, 45.0, 18.0)), (1.0, hsl(hue, 50.0, 4.0))];
    c.rect(0.0, h * 0.68, w, h * 0.32, down(h * 0.68, h, &water));
    for line in 0..9 {
        let line = f64::from(line);
        let (x, y) = (w * 0.1 + (t + line).sin() * w * 0.02, h * (0.72 + line * 0.03));
        c.rect(x, y, w * 0.8, h * 0.004, hsla(accent, 80.0, 60.0, 0.08));
    }
}

fn rain(c: &mut Canvas, spec: &SceneSpec, t: f64) {
    let (w, h, hue, accent) = (c.w, c.h, spec.hue, spec.accent);
    sky(c, hsl(hue, 35.0, 8.0), hsl(hue, 30.0, 22.0), 1.0);
    let mut random = Seeded::new(spec.seed);
    // the skyline, its windows going on and off
    let mut x = 0.0;
    while x < w {
        let width = w * (0.05 + random.draw() * 0.07);
        let height = h * (0.25 + random.draw() * 0.4);
        let top = h * 0.8 - height;
        c.rect(x, top, width, height, hsl(hue, 20.0, 10.0 + random.draw() * 6.0));
        let (rows, columns) = (height / (h * 0.04) - 1.0, width / (w * 0.016) - 1.0);
        for row in (0..).map(f64::from).take_while(|row| *row < rows) {
            for column in (0..).map(f64::from).take_while(|column| *column < columns) {
                let lit = (row * 12.9 + column * 78.2 + x + (t / 3.0).floor() * 0.7).sin() > 0.35;
                if lit {
                    let left = x + w * 0.006 + column * w * 0.016;
                    let pane = top + h * 0.015 + row * h * 0.04;
                    c.rect(left, pane, w * 0.007, h * 0.018, hsla(accent, 80.0, 70.0, 0.8));
                }
            }
        }
        x += width + w * 0.008;
    }
    let street = [(0.0, hsl(hue, 25.0, 14.0)), (1.0, hsl(hue, 30.0, 6.0))];
    c.rect(0.0, h * 0.8, w, h * 0.2, down(h * 0.8, h, &street));
    for glow in 0..8 {
        let glow = f64::from(glow);
        let ink = hsla(accent, 80.0, 65.0, 0.06 + 0.03 * (t * 2.0 + glow).sin());
        c.rect(glow * w * 0.13, h * 0.82, w * 0.05, h * 0.18, ink);
    }
    let mut drops = Shape::new();
    for _ in 0..220 {
        let speed = 0.9 + random.draw() * 0.6;
        let x = random.draw() * w;
        let y = ((random.draw() + t * speed) % 1.0) * h;
        drops.through([(x, y), (x - w * 0.004, y + h * 0.035)]);
    }
    let ink = color(200.0 / 255.0, 220.0 / 255.0, 1.0, 0.35);
    c.stroke(drops, (w / 1280.0).max(1.0), ink);
}

/// The water at an hour of the day the clip shows, from 0 (low water) to 1 (high water).
fn level_at(hours: f64) -> f64 {
    0.5 + 0.42 * ((hours / 12.42) * TAU).sin() + 0.06 * ((hours / 6.2) * TAU).sin()
}

fn tide(c: &mut Canvas, spec: &SceneSpec, t: f64) {
    let (w, h, hue, accent) = (c.w, c.h, spec.hue, spec.accent);
    sky(c, hsl(hue, 35.0, 14.0), hsl(hue, 40.0, 8.0), 1.0);
    let (left, right, top, foot) = (w * 0.08, w * 0.92, h * 0.16, h * 0.78);
    let at = |hours: f64| left + (right - left) * hours / 24.0;
    for hour in (0..=24).step_by(3) {
        let x = at(hour.into());
        let line = Shape::open([(x, top), (x, foot)]);
        c.stroke(line, (w / 1280.0).max(1.0), hsla(hue, 25.0, 40.0, 0.5));
        let place = (x - w * 0.02, foot + h * 0.05);
        let ink = hsla(hue, 20.0, 70.0, 0.8);
        c.text(place, &format!("{hour:02}:00"), Hand::Mono, (h * 0.03).round(), ink);
    }
    let now = (t / spec.duration) * 24.0;
    let height = |hours: f64| foot - level_at(hours) * (foot - top);
    let steps = (now / 0.1 + 1e-9).floor().max(0.0) as usize;
    let curve: Vec<_> = (0..=steps)
        .map(|step| step as f64 * 0.1)
        .map(|hours| (at(hours), height(hours)))
        .collect();
    let body = [(left, foot)].into_iter().chain(curve.iter().copied());
    let body = Shape::closed(body.chain([(at(now), foot)]));
    let fill = [
        (0.0, hsla(accent, 70.0, 55.0, 0.55)),
        (1.0, hsla(accent, 70.0, 35.0, 0.1)),
    ];
    c.fill(body, down(top, foot, &fill));
    c.stroke(Shape::open(curve), (w / 500.0).max(2.0), hsl(accent, 80.0, 70.0));
    let ink = hsl(accent, 90.0, 80.0);
    c.fill(Shape::circle((at(now), height(now)), h * 0.014), ink);
    let level = level_at(now);
    let words = format!("{:.2} m", level * 4.2);
    c.text((left, top - h * 0.04), &words, Hand::Sans, (h * 0.045).round(), ink);
    // the harbor wall with the water against it
    let water = hsla(hue, 50.0, 30.0, 0.9);
    wave(c, h * (0.98 - level * 0.08), h * 0.008, w * 0.3, t * 1.4, water);
}

fn islands(c: &mut Canvas, spec: &SceneSpec, t: f64) {
    let (w, h, hue, accent) = (c.w, c.h, spec.hue, spec.accent);
    let water = [(0.0, hsl(hue, 55.0, 42.0)), (1.0, hsl(hue, 60.0, 22.0))];
    c.rect(0.0, 0.0, w, h, radial((w * 0.5, h * 0.5), w * 0.7, &water));
    let mut random = Seeded::new(spec.seed);
    let mut places = Vec::new();
    for _ in 0..6 {
        let x = w * (0.12 + random.draw() * 0.76);
        let y = h * (0.15 + random.draw() * 0.7);
        let radius = h * (0.05 + random.draw() * 0.08);
        places.push((x, y));
        let bumps: Vec<f64> = (0..10).map(|_| 0.7 + random.draw() * 0.5).collect();
        for (ring, fill) in [
            (1.25, hsla(hue - 10.0, 50.0, 62.0, 0.5)),
            (1.0, hsl(accent, 35.0, 58.0)),
            (0.6, hsl(accent + 20.0, 40.0, 42.0)),
        ] {
            let shore = bumps.iter().enumerate().map(|(step, bump)| {
                let angle = step as f64 / 10.0 * TAU;
                let reach = radius * ring * bump;
                (x + angle.cos() * reach, y + angle.sin() * reach * 0.8)
            });
            c.fill(Shape::closed(shore), fill);
        }
    }
    // the ferry going round the islands, its wake behind it
    let lap = spec.duration / 2.0;
    let along = ((t % lap) / lap) * places.len() as f64;
    let (from, to) = (
        places[along.floor() as usize % places.len()],
        places[(along.floor() as usize + 1) % places.len()],
    );
    let part = along % 1.0;
    let ferry = (from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part);
    let line = (w / 900.0).max(1.0);
    c.dashed(Shape::closed(places), line, white(0.5), w * 0.008);
    c.fill(Shape::circle(ferry, h * 0.014), hsl(accent + 30.0, 90.0, 85.0));
    for ring in 1..=3 {
        let radius = h * 0.014 + ((t * 20.0 + f64::from(ring) * 12.0) % 36.0) * (h / 720.0);
        c.stroke(Shape::circle(ferry, radius), line, white(0.25));
    }
}

fn turbine(c: &mut Canvas, (x, y): (f64, f64), size: f64, angle: f64, fill: Color) {
    c.rect(x - size * 0.03, y, size * 0.06, size * 1.4, fill);
    for blade in 1..=3 {
        let shape = [
            (0.0, 0.0),
            (size * 0.05, -size * 0.1),
            (0.0, -size * 0.75),
            (-size * 0.04, -size * 0.1),
        ];
        let angle = angle + f64::from(blade) * TAU / 3.0;
        c.fill_turned(Shape::closed(shape), fill, (x, y), angle, 1.0);
    }
}

fn fields(c: &mut Canvas, spec: &SceneSpec, t: f64) {
    let (w, h, accent) = (c.w, c.h, spec.accent);
    sky(c, hsl(spec.hue, 60.0, 55.0), hsl(spec.hue, 50.0, 82.0), 0.7);
    let mut random = Seeded::new(spec.seed);
    for cloud in 0..5 {
        let drift = random.draw() + t * 0.01 * (1.0 + f64::from(cloud) * 0.2);
        let x = (drift % 1.3) * w - w * 0.15;
        let y = h * (0.1 + random.draw() * 0.25);
        for puff in 0..4 {
            let nth = f64::from(puff);
            let at = (x + nth * w * 0.03, y + nth.sin() * h * 0.01);
            let radius = h * (0.03 + f64::from(puff % 2) * 0.015);
            c.fill(Shape::circle(at, radius), white(0.75));
        }
    }
    wave(c, h * 0.6, h * 0.04, w * 0.9, 0.5, hsl(accent, 35.0, 50.0));
    for nth in 0..4 {
        let along = f64::from(nth);
        let at = (w * (0.2 + along * 0.2), h * (0.42 + f64::from(nth % 2) * 0.05));
        turbine(c, at, h * 0.16, t * (1.2 + along * 0.15) + along, hsl(0.0, 0.0, 96.0));
    }
    wave(c, h * 0.72, h * 0.05, w * 0.7, 2.0, hsl(accent, 45.0, 38.0));
    wave(c, h * 0.86, h * 0.04, w * 0.5, 4.0, hsl(accent + 10.0, 50.0, 26.0));
    // grass moving in the wind along the near hill
    let mut grass = Shape::new();
    for blade in 0..140 {
        let blade = f64::from(blade);
        let (x, y) = (blade / 140.0 * w, h * 0.9 + blade.sin() * h * 0.02);
        let bent = x + (t * 2.0 + blade * 0.3).sin() * w * 0.006;
        grass.through([(x, y), (bent, y - h * 0.04)]);
    }
    c.stroke(grass, (w / 1000.0).max(1.0), hsl(accent + 15.0, 55.0, 20.0));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(kind: SceneKind) -> SceneSpec {
        SceneSpec {
            kind,
            hue: 212.0,
            accent: 32.0,
            seed: 11,
            title: "A Day at the Harbor".into(),
            channel: "Tidevann".into(),
            duration: 60.0,
        }
    }

    #[test]
    fn seeded_is_the_webs() {
        // the first numbers of the web's `seeded(11)`, `seeded(348)` and `seeded(4294967295)`
        let mut one = Seeded::new(11);
        assert_eq!([one.draw(), one.draw()], [0.5115870486479253, 0.5299464082345366]);
        assert_eq!(Seeded::new(348).draw(), 0.9318338285665959);
        assert_eq!(Seeded::new(u32::MAX).draw(), 0.8964226141106337);
    }

    #[test]
    fn a_frame_is_the_same_every_time_and_moves_on() {
        for kind in SceneKind::ALL {
            let at = |t: f64| paint(&spec(kind), t, (160, 90), true);
            assert_eq!(at(12.0), at(12.0));
            assert_ne!(at(12.0), at(17.5), "{kind:?} stands still");
            assert!(
                at(12.0).pixels().all(|pixel| pixel.0[3] == 255),
                "{kind:?} is seen through"
            );
        }
    }

    #[test]
    fn a_title_wraps_at_its_words() {
        let lines = wrap("The tide goes out and the boats lie down", 20.0, 150.0);
        assert!(lines.len() > 1);
        assert_eq!(lines.join(" "), "The tide goes out and the boats lie down");
        assert!(lines.iter().all(|line| Hand::Sans.width(line, 20.0) <= 150.0));
        assert_eq!(wrap("Nightly-export-of-everything", 20.0, 10.0).len(), 1);
    }
}
