//! Level bars (sokkel-ui `LevelBars`): art for the brand pane of a sign-in screen. It is a row of bars whose heights
//! come from a seed. The bars around the highest one are bright, and each bar slowly changes its height.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, App, Bounds, Hsla, Pixels, Window, canvas, div, fill, point, prelude::*, px, size,
};
use gpui_base::animation::cubic_bezier;

use super::flow_lines::{HIGH, seeded};
use crate::tokens;

const BAR: f32 = 8.0;
const GAP: f32 = 4.0;
/// The time in which a bar becomes lower and high again.
const BREATH: Duration = Duration::from_millis(3200);
/// The share of its height that a bar loses halfway.
const LOSES: f32 = 0.38;

/// The heights of the bars, from 0 to 1: a few soft peaks with some noise. The highest is 1. The numbers are drawn in
/// sokkel-ui's order, so a seed is the same row there.
fn heights(count: usize, seed: u32) -> Vec<f64> {
    let mut random = seeded(seed);
    let wide = count as f64;
    let peaks = [(); 3].map(|()| {
        let (at, width) = (random() * wide, 3.0 + random() * (wide / 8.0));
        (at, width, 0.45 + random() * 0.55)
    });
    let raw = (0..count).map(|index| {
        let under = |(at, width, height): &(f64, f64, f64)| height * (-((index as f64 - at) / width).powi(2)).exp();
        0.08 + peaks.iter().map(under).sum::<f64>() + random() * 0.14
    });
    let raw: Vec<f64> = raw.collect();
    let top = raw.iter().copied().fold(f64::MIN, f64::max);
    raw.into_iter().map(|height| (height / top).max(0.05)).collect()
}

struct Bar {
    height: f32,
    lit: bool,
    /// How much of its breath is over at the start.
    ahead: f32,
}

fn bars(count: usize, lit: usize, seed: u32) -> Vec<Bar> {
    let heights = heights(count, seed);
    let peak = heights.iter().position(|height| *height == 1.0).unwrap_or_default();
    let start = peak.saturating_sub(lit / 2).min(count.saturating_sub(lit));
    let mut random = seeded(seed.wrapping_add(1));
    let bar = |(index, height): (usize, f64)| Bar {
        height: height as f32,
        lit: (start..start + lit).contains(&index),
        ahead: random() as f32,
    };
    heights.into_iter().enumerate().map(bar).collect()
}

/// A row of bars on the bottom of its container, as large as the container permits. With reduced motion, the bars stand
/// still at their full height.
#[derive(IntoElement)]
pub struct LevelBars {
    seed: u32,
    count: usize,
    lit: usize,
    breathe: bool,
    color: Option<Hsla>,
}

impl LevelBars {
    pub fn new() -> Self {
        Self {
            seed: 7,
            count: 56,
            lit: 9,
            breathe: true,
            color: None,
        }
    }

    /// The seed of the heights. The same seed always gives the same row.
    pub fn seed(mut self, seed: u32) -> Self {
        self.seed = seed;
        self
    }

    /// The number of bars.
    pub fn count(mut self, count: usize) -> Self {
        self.count = count;
        self
    }

    /// The number of bright bars around the highest one. With 0, no bar is bright.
    pub fn lit(mut self, count: usize) -> Self {
        self.lit = count;
        self
    }

    /// Whether the bars slowly change their heights.
    pub fn breathe(mut self, breathe: bool) -> Self {
        self.breathe = breathe;
        self
    }

    /// The color of the bright bars, in place of the theme's primary color.
    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = Some(color.into());
        self
    }
}

impl Default for LevelBars {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for LevelBars {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let bars = Rc::new(bars(self.count, self.lit, self.seed));
        let (ink, quiet) = (self.color.unwrap_or_else(|| t.color("primary")), t.color("muted"));
        let ease = Rc::new(cubic_bezier(0.42, 0.0, 0.58, 1.0));
        let art = move |share: Option<f32>| {
            let (bars, ease) = (bars.clone(), ease.clone());
            let stands = move |bar: &Bar| {
                let Some(share) = share else { return bar.height };
                // down in the first half and up in the second, each eased
                let half = (share + bar.ahead).fract() * 2.0;
                let down = if half < 1.0 { ease(half) } else { 1.0 - ease(half - 1.0) };
                bar.height * (1.0 - LOSES * down)
            };
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| paint(bounds, &bars, (ink, quiet), stands, window),
            )
            .size_full()
        };
        let room = div().size_full();
        // still, a bar has its full height and not that of its place in the breath
        if !self.breathe || cx.reduce_motion() {
            return room.child(art(None)).into_any_element();
        }
        let breath = Animation::new(BREATH).repeat().with_max_fps(crate::parts::MOTION_FPS);
        room.with_animation("breathe", breath, move |room, share| room.child(art(Some(share))))
            .into_any_element()
    }
}

fn paint(
    bounds: Bounds<Pixels>,
    bars: &[Bar],
    (ink, quiet): (Hsla, Hsla),
    stands: impl Fn(&Bar) -> f32,
    window: &mut Window,
) {
    if bars.is_empty() {
        return;
    }
    let wide = bars.len() as f32 * (BAR + GAP) - GAP;
    let scale = (f32::from(bounds.size.width) / wide).min(f32::from(bounds.size.height) / HIGH);
    let left = bounds.center().x - px(wide * scale / 2.0);
    for (index, bar) in bars.iter().enumerate() {
        let high = px(stands(bar) * HIGH * scale);
        let at = point(left + px(index as f32 * (BAR + GAP) * scale), bounds.bottom() - high);
        let area = Bounds::new(at, size(px(BAR * scale), high));
        window.paint_quad(fill(area, if bar.lit { ink } else { quiet }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_is_the_same_row_as_in_sokkel_ui() {
        // the first heights, the highest bar, and the first starts in seconds, from sokkel-ui's own code
        let webs = [
            (7, [1.0, 0.9642, 0.8366, 0.7110], 0, [0.5001, 2.0006, 0.9621]),
            (12, [0.2073, 0.0954, 0.2377, 0.1423], 37, [1.8122, 1.1524, 0.2259]),
            (21, [0.1180, 0.0666, 0.0798, 0.1038], 23, [1.9900, 0.7575, 0.7206]),
        ];
        for (seed, first, peak, starts) in webs {
            let row = bars(56, 9, seed);
            for (bar, height) in row.iter().zip(first) {
                assert!((bar.height - height).abs() < 1e-4, "{} for {height}", bar.height);
            }
            assert_eq!(row.iter().position(|bar| bar.height == 1.0), Some(peak));
            for (bar, start) in row.iter().zip(starts) {
                assert!((bar.ahead * BREATH.as_secs_f32() - start).abs() < 1e-3);
            }
        }
    }

    #[test]
    fn the_bright_bars_are_around_the_highest_and_inside_the_row() {
        for seed in 0..60 {
            for (count, lit) in [(56, 9), (12, 5), (4, 9), (56, 0), (1, 1)] {
                let row = bars(count, lit, seed);
                assert_eq!(row.iter().filter(|bar| bar.lit).count(), lit.min(count));
                let highest = row.iter().find(|bar| bar.height == 1.0).expect("one is the highest");
                assert_eq!(highest.lit, lit > 0);
            }
        }
        assert!(bars(0, 9, 7).is_empty());
    }
}
