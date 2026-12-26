//! Waveform (sokkel-ui's `Waveform` primitive): the loudness of a sound from start to end, as still
//! bars around a middle line. For a sound with seek, use an `AudioScrubber`.

use std::rc::Rc;

use gpui::{App, Bounds, Hsla, IntoElement, Pixels, Window, canvas, fill, point, prelude::*, px, size};

/// How much of the height the loudest bar takes.
const LOUDEST: f32 = 0.8;

/// A waveform that fills its box, in the text color around it.
#[derive(IntoElement)]
pub struct Waveform {
    levels: Rc<[f32]>,
    bar: f32,
    gap: f32,
    fade: f32,
    shade: bool,
}

impl Waveform {
    /// A waveform from `levels`, each from 0 to 1. It draws as many bars as fit.
    pub fn new(levels: impl Into<Rc<[f32]>>) -> Self {
        Self {
            levels: levels.into(),
            bar: 4.0,
            gap: 2.0,
            fade: 24.0,
            shade: true,
        }
    }

    /// The width of a bar, and the distance to the next one.
    pub fn bars(mut self, width: f32, gap: f32) -> Self {
        (self.bar, self.gap) = (width, gap);
        self
    }

    /// Removes the fade at both ends.
    pub fn no_fade(mut self) -> Self {
        self.fade = 0.0;
        self
    }

    /// Gives every bar the full text color. Without it, a quieter bar is fainter.
    pub fn flat(mut self) -> Self {
        self.shade = false;
        self
    }

    /// The bars in a box `width` wide and `height` tall: where each stands, and how much of the ink
    /// it takes.
    fn drawn(&self, width: f32, height: f32) -> Vec<(Bounds<Pixels>, f32)> {
        let step = self.bar + self.gap;
        let count = (width / step).floor().max(0.0) as usize;
        let fade = self.fade.min(width * 0.2);
        (0..count)
            .map(|nth| {
                let level = self.levels.get(nth * self.levels.len() / count).copied();
                let level = level.unwrap_or(0.0).clamp(0.0, 1.0);
                let tall = (level * height * LOUDEST).max(4.0);
                let x = nth as f32 * step;
                let middle = x + self.bar / 2.0;
                let ends = if fade > 0.0 {
                    (middle.min(width - middle) / fade).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let ink = if self.shade { 0.3 + level * 0.7 } else { 1.0 };
                let at = point(px(x), px((height - tall) / 2.0));
                (Bounds::new(at, size(px(self.bar), px(tall))), ink * ends)
            })
            .collect()
    }
}

impl RenderOnce for Waveform {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        canvas(
            |_, _, _| {},
            move |room, _, window, _| {
                let ink: Hsla = window.text_style().color;
                let radius = px(2.0_f32.min(self.bar / 2.0));
                for (bar, share) in self.drawn(room.size.width.into(), room.size.height.into()) {
                    window.paint_quad(fill(bar + room.origin, ink.opacity(share)).corner_radii(radius));
                }
            },
        )
        .size_full()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_many_bars_as_fit_each_from_its_place_in_the_sound() {
        let wave = Waveform::new([0.0, 0.5, 1.0]).bars(2.0, 1.0).no_fade();
        let bars = wave.drawn(18.0, 100.0);
        let tall: Vec<f32> = bars.iter().map(|(bar, _)| bar.size.height.into()).collect();
        assert_eq!(tall, [4.0, 4.0, 40.0, 40.0, 80.0, 80.0]);
        assert_eq!(bars[4].1, 1.0);
        assert!((bars[0].1 - 0.3).abs() < 1e-6);
        assert!(wave.drawn(0.0, 100.0).is_empty());
        assert_eq!(Waveform::new([]).drawn(60.0, 20.0).len(), 10);
    }

    #[test]
    fn the_ends_fade_and_the_middle_stands() {
        let bars = Waveform::new([1.0]).drawn(300.0, 50.0);
        assert!(bars[0].1 < 0.1 && bars[bars.len() - 1].1 < 0.2);
        assert_eq!(bars[bars.len() / 2].1, 1.0);
    }
}
