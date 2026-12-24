//! A drawn clip: two walkers crossing each other on a street and a vehicle passing in front of
//! them, and what a finder saw in it, sampled four times a second.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{Hsla, RenderImage, Rgba};
use image::{Frame, RgbaImage};
use sokkel_gpui::detections::{DetectionTiming, detection_spans};
use sokkel_gpui::{Detection, DetectionSample, Tokens, TrackAffiliation};
use sokkel_gpui_media::TimelineSpan;

const WIDTH: f32 = 640.0;
const HEIGHT: f32 = 360.0;
const STEP: f64 = 0.25;
pub const LENGTH: f64 = 12.0;

fn walker_a(t: f64) -> [f32; 4] {
    [40.0 + 40.0 * t as f32, 150.0, 26.0, 88.0]
}

fn walker_b(t: f64) -> [f32; 4] {
    [560.0 - 30.0 * t as f32, 171.0, 24.0, 81.0]
}

fn vehicle(t: f64) -> [f32; 4] {
    [-110.0 + 90.0 * t as f32, 228.0, 110.0, 56.0]
}

fn sampled(from: f64, to: f64, at: fn(f64) -> [f32; 4]) -> Vec<DetectionSample> {
    let steps = (from / STEP) as usize..=(to / STEP) as usize;
    let sample = |step: usize| {
        let t = step as f64 * STEP;
        let [x, y, w, h] = at(t);
        let sure = 0.93 - 0.08 * (t * 1.7).sin().abs();
        DetectionSample::new(t, x / WIDTH, y / HEIGHT, w / WIDTH, h / HEIGHT).confidence(sure as f32)
    };
    steps.map(sample).collect()
}

/// The second walker is hidden behind the vehicle for a second, where the finder loses it.
pub fn seen() -> Vec<Detection> {
    let mut hidden = sampled(0.0, 11.75, walker_b);
    hidden.retain(|sample| sample.t < 4.6 || sample.t > 5.9);
    vec![
        Detection::new("p-17", sampled(0.0, 11.75, walker_a)).label("person"),
        Detection::new("p-23", hidden)
            .label("person")
            .affiliation(TrackAffiliation::Unknown),
        Detection::new("v-4", sampled(1.25, 7.0, vehicle))
            .label("vehicle")
            .affiliation(TrackAffiliation::Neutral),
    ]
}

/// The clip's stretches, the unknown walker's raised as alerts.
pub fn spans() -> Vec<TimelineSpan> {
    let spans = detection_spans(&seen(), DetectionTiming::default()).into_iter();
    let raised = spans.map(|span| {
        let alert = span.affiliation == Some(TrackAffiliation::Unknown);
        TimelineSpan { alert, ..span.into() }
    });
    raised.collect()
}

thread_local! {
    static FRAMES: RefCell<HashMap<(u64, u32), Arc<RenderImage>>> = RefCell::default();
}

/// The clip's frame at a time, painted pixel by pixel.
pub fn frame(t: &Tokens, time: f64) -> Arc<RenderImage> {
    let ground = u32::from(Rgba::from(t.color("terminal")));
    FRAMES.with_borrow_mut(|frames| {
        frames
            .entry((time.to_bits(), ground))
            .or_insert_with(|| Arc::new(paint(t, time)))
            .clone()
    })
}

fn paint(t: &Tokens, time: f64) -> RenderImage {
    let muted = t.color("terminal-muted");
    let shapes: [([f32; 4], f32, Hsla); 6] = [
        ([0.0, 0.0, WIDTH, HEIGHT], 0.0, t.color("terminal")),
        ([0.0, 210.0, WIDTH, 90.0], 0.0, t.color("terminal-faint").opacity(0.5)),
        ([0.0, 240.0, WIDTH, 4.0], 0.0, muted.opacity(0.4)),
        (walker_a(time), 6.0, muted),
        (walker_b(time), 6.0, muted),
        (vehicle(time), 8.0, t.color("terminal-foreground")),
    ];
    let shapes = shapes.map(|(shape, radius, color)| (shape, radius, Rgba::from(color)));
    let image = RgbaImage::from_fn(WIDTH as u32, HEIGHT as u32, |px, py| {
        let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
        let mut pixel = [0.0; 3];
        for ([left, top, w, h], radius, color) in &shapes {
            // how far inside the rounded box the pixel's middle is
            let dx = (x - left - w / 2.0).abs() - w / 2.0 + radius;
            let dy = (y - top - h / 2.0).abs() - h / 2.0 + radius;
            let outside = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius;
            let share = (0.5 - outside).clamp(0.0, 1.0) * color.a;
            for (channel, ink) in pixel.iter_mut().zip([color.b, color.g, color.r]) {
                *channel += (ink - *channel) * share;
            }
        }
        let [b, g, r] = pixel.map(|channel| (channel * 255.0).round() as u8);
        image::Rgba([b, g, r, 255])
    });
    RenderImage::new(vec![Frame::new(image)])
}
