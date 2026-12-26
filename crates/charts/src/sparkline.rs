//! Sparkline (sokkel-ui `Sparkline`): the history of a number as a line, with a dot at the current
//! value. It is small enough for a row or beside a reading.

use gpui::{
    App, Hsla, PathBuilder, Pixels, Role, SharedString, Window, canvas, linear_color_stop, linear_gradient, point,
    prelude::*, px, size,
};
use sokkel_gpui::{dot, probe, tokens};

/// Its lowest and highest values as shares of the way down, for a line that keeps `inset` of its
/// box free at the head and the foot; what is no finite number is passed over.
fn trend(values: &[f64], inset: f32) -> Vec<(f32, f32)> {
    let values: Vec<f64> = values.iter().copied().filter(|value| value.is_finite()).collect();
    let low = values.iter().copied().fold(f64::INFINITY, f64::min);
    let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    // the largest figures lie further apart than a number holds
    let part = if (high - low).is_finite() { 1.0 } else { 0.5 };
    let (low, high) = (low * part, high * part);
    let span = if high > low { high - low } else { 1.0 };
    let last = values.len().saturating_sub(1).max(1) as f32;
    let rows = values.iter().enumerate();
    rows.map(|(at, value)| {
        let up = ((value * part - low) / span) as f32;
        (at as f32 / last, 1.0 - inset - (1.0 - 2.0 * inset) * up)
    })
    .collect()
}

/// A sparkline with a fixed size. An area fills its container.
#[derive(IntoElement)]
pub struct Sparkline {
    values: Vec<f64>,
    label: Option<SharedString>,
    ink: Option<Hsla>,
    size: gpui::Size<Pixels>,
}

impl Sparkline {
    pub fn new(values: impl IntoIterator<Item = f64>) -> Self {
        Self {
            values: values.into_iter().collect(),
            label: None,
            ink: None,
            size: size(px(120.0), px(28.0)),
        }
    }

    /// The accessible name: a description of the content, for a screen reader.
    pub fn label(mut self, words: impl Into<SharedString>) -> Self {
        self.label = Some(words.into());
        self
    }

    /// The color of the line. The default is the primary color.
    pub fn ink(mut self, ink: impl Into<Option<Hsla>>) -> Self {
        self.ink = ink.into();
        self
    }

    pub fn size(mut self, width: impl Into<Pixels>, height: impl Into<Pixels>) -> Self {
        self.size = size(width.into(), height.into());
        self
    }
}

impl RenderOnce for Sparkline {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let ink = self.ink.unwrap_or_else(|| tokens(window, cx).color("primary"));
        // room for the dot and the line's own weight at the ends
        let edge = px(2.0);
        let inner = self.size - size(edge * 2.0, edge * 2.0);
        let points = trend(&self.values, 0.0);
        let last = points.last().map(|(x, y)| {
            let side = px(4.5);
            dot(side, ink)
                .absolute()
                .left(edge + inner.width * *x - side / 2.0)
                .top(edge + inner.height * *y - side / 2.0)
        });
        let line = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                stroke(&points, bounds, px(1.5), ink, window);
            },
        )
        .absolute()
        .inset(edge);
        gpui::div()
            .id("sparkline")
            .role(Role::Image)
            .when_some(self.label, |spark, label| {
                spark.aria_label(label.clone()).child(probe(label))
            })
            .relative()
            .flex_none()
            .w(self.size.width)
            .h(self.size.height)
            .child(line)
            .children(last)
    }
}

fn stroke(points: &[(f32, f32)], bounds: gpui::Bounds<Pixels>, width: Pixels, ink: Hsla, window: &mut Window) {
    let at = |(x, y): (f32, f32)| bounds.origin + point(bounds.size.width * x, bounds.size.height * y);
    let [first, rest @ ..] = points else {
        return;
    };
    let mut line = PathBuilder::stroke(width);
    line.move_to(at(*first));
    rest.iter().for_each(|one| line.line_to(at(*one)));
    if let Ok(line) = line.build() {
        window.paint_path(line, ink);
    }
}

/// A trend as a faint area that fills its box, a tenth of it free over the highest value and under
/// the lowest.
pub(crate) fn spark_area(values: &[f64], ink: Hsla) -> impl IntoElement + Styled + use<> {
    let points = if values.len() < 2 {
        Vec::new()
    } else {
        trend(values, 0.1)
    };
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            if points.is_empty() {
                return;
            }
            let at = |(x, y): (f32, f32)| bounds.origin + point(bounds.size.width * x, bounds.size.height * y);
            let mut area = PathBuilder::fill();
            area.move_to(at((0.0, 1.0)));
            points.iter().for_each(|one| area.line_to(at(*one)));
            area.line_to(at((1.0, 1.0)));
            area.close();
            let fade = linear_gradient(
                180.0,
                linear_color_stop(ink.opacity(0.32), 0.0),
                linear_color_stop(ink.opacity(0.04), 1.0),
            );
            if let Ok(area) = area.build() {
                window.paint_path(area, fade);
            }
            stroke(&points, bounds, px(1.25), ink.opacity(0.7), window);
        },
    )
}

#[cfg(test)]
mod tests {
    use super::trend;

    #[test]
    fn a_trend_spans_its_box() {
        assert_eq!(trend(&[1.0, 3.0, 2.0], 0.0), [(0.0, 1.0), (0.5, 0.0), (1.0, 0.5)]);
        assert_eq!(trend(&[4.0, 4.0], 0.0), [(0.0, 1.0), (1.0, 1.0)]);
        assert_eq!(trend(&[4.0], 0.0), [(0.0, 1.0)]);
        assert_eq!(trend(&[4.0, f64::NAN, 6.0], 0.0), [(0.0, 1.0), (1.0, 0.0)]);
        assert_eq!(trend(&[f64::MAX, -f64::MAX], 0.0), [(0.0, 0.0), (1.0, 1.0)]);
    }
}
