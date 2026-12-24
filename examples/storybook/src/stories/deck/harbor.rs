//! The harbor at dusk, drawn once as an app loads a photograph: the sky going from night to the glow
//! over the horizon, the sun low on it, the sea, the breakwater with its lighthouse and two boats.

use std::sync::{Arc, OnceLock};

use gpui::{ImageSource, RenderImage};
use image::{Frame, Rgba, RgbaImage};

pub const HARBOR: &str = "The harbor at dusk, a breakwater and two boats";

const WIDTH: u32 = 960;
const HEIGHT: u32 = 540;
const HORIZON: f32 = HEIGHT as f32 * 0.62;
const SUN: (f32, f32) = (WIDTH as f32 * 0.68, HORIZON - 22.0);

type Ink = [f32; 3];

pub fn harbor() -> ImageSource {
    static PICTURE: OnceLock<Arc<RenderImage>> = OnceLock::new();
    PICTURE
        .get_or_init(|| Arc::new(RenderImage::new(vec![Frame::new(paint())])))
        .clone()
        .into()
}

fn mix(from: Ink, to: Ink, share: f32) -> Ink {
    let share = share.clamp(0.0, 1.0);
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * share)
}

fn water_and_sky(x: f32, y: f32) -> Ink {
    if y < HORIZON {
        let up = y / HORIZON;
        if (x - SUN.0).hypot(y - SUN.1) < 26.0 {
            [255.0, 214.0, 150.0]
        } else if up < 0.6 {
            mix([22.0, 32.0, 68.0], [92.0, 72.0, 120.0], up / 0.6)
        } else {
            mix([92.0, 72.0, 120.0], [236.0, 146.0, 92.0], (up - 0.6) / 0.4)
        }
    } else {
        let near = (y - HORIZON) / (HEIGHT as f32 - HORIZON);
        let glints = (x - SUN.0).abs() < 40.0 * (1.0 - near) + 6.0 && (y as u32 / 3).is_multiple_of(3);
        if glints {
            [232.0, 160.0, 104.0]
        } else {
            mix([60.0, 58.0, 96.0], [14.0, 20.0, 38.0], near)
        }
    }
}

fn paint() -> RgbaImage {
    const DARK: Ink = [12.0, 14.0, 24.0];
    let pier = WIDTH as f32 * 0.38;
    let mut shapes = vec![
        ([0.0, HORIZON + 8.0, WIDTH as f32 * 0.42, 18.0], DARK),
        ([pier, HORIZON - 70.0, 22.0, 80.0], DARK),
        ([pier - 6.0, HORIZON - 82.0, 34.0, 12.0], DARK),
        ([pier + 4.0, HORIZON - 78.0, 14.0, 6.0], [255.0, 230.0, 160.0]),
    ];
    for (x, size) in [(0.56, 1.0), (0.82, 0.7)] {
        let (x, y) = (WIDTH as f32 * x, HORIZON + 48.0 * size);
        shapes.push(([x, y, 70.0 * size, 10.0 * size], DARK));
        shapes.push(([x + 30.0 * size, y - 46.0 * size, 3.0 * size, 46.0 * size], DARK));
    }
    RgbaImage::from_fn(WIDTH, HEIGHT, |x, y| {
        let (x, y) = (x as f32, y as f32);
        let covers = |[left, top, width, height]: [f32; 4]| {
            (left..left + width).contains(&x) && (top..top + height).contains(&y)
        };
        let shape = shapes.iter().rev().find(|(place, _)| covers(*place));
        let [r, g, b] = shape.map_or_else(|| water_and_sky(x, y), |(_, ink)| *ink);
        // gpui's own pictures hold blue first
        Rgba([b as u8, g as u8, r as u8, 255])
    })
}
