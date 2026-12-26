//! The key to a threshold scale (sokkel-ui's `ThresholdLegend`). It is the same scale that sets the
//! color of a stat tile, a gauge or a bar gauge.

use std::rc::Rc;

use gpui::{App, Div, ElementId, Hsla, Role, SharedString, Window, div, prelude::*, px, relative};
use sokkel_gpui::{PaintExt, TextExt, TextRole, Tokens, Weight, col, locale, row, tokens, word};

use crate::data::format_value_in;
use crate::radial::step_at;
use crate::{ChartStep, Format, token_color};

/// The color token of a reading on a scale. It is that of its step, or that of the first step when
/// there is no reading.
pub fn threshold_color(value: Option<f64>, steps: &[ChartStep]) -> Option<&str> {
    steps.get(step_at(value, steps))?.color.as_deref()
}

/// A message with its quoted braces bare, as the legend fills them itself: an apostrophe quotes only
/// before a brace, and two stand for one, as ICU reads them.
fn unquoted(message: &str) -> String {
    let mut out = String::with_capacity(message.len());
    let mut chars = message.chars().peekable();
    let mut quoting = false;
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('\'', Some('\'')) => {
                chars.next();
                out.push(c);
            }
            ('\'', _) if quoting => quoting = false,
            ('\'', Some('{' | '}')) => quoting = true,
            _ => out.push(c),
        }
    }
    out
}

/// The ranges a scale's bands cover, in words. A scale of one step covers everything and says
/// nothing.
fn bands(steps: &[ChartStep], write: impl Fn(f64) -> String, cx: &App) -> Vec<SharedString> {
    let fill = |id: &str, values: &[(&str, f64)]| {
        let mut words = unquoted(&word(cx, id));
        for (name, value) in values {
            words = words.replace(&format!("{{{name}}}"), &write(*value));
        }
        SharedString::from(words)
    };
    (0..steps.len())
        .map(|at| {
            let from = steps[at].value.filter(|_| at > 0);
            let to = steps.get(at + 1).and_then(|step| step.value);
            match (from, to) {
                (None, None) => SharedString::default(),
                (None, Some(to)) => fill("thresholdLegend.below", &[("value", to)]),
                (Some(from), None) => fill("thresholdLegend.atLeast", &[("value", from)]),
                (Some(from), Some(to)) => fill("thresholdLegend.range", &[("from", from), ("to", to)]),
            }
        })
        .collect()
}

#[derive(IntoElement)]
pub struct ThresholdLegend {
    id: ElementId,
    steps: Vec<ChartStep>,
    title: Option<SharedString>,
    bar: bool,
    unit: String,
    decimals: Option<usize>,
    format: Option<Format>,
    missing: Option<Option<SharedString>>,
}

impl ThresholdLegend {
    /// A key with a band for each step. A step with a `label` shows it as its name.
    pub fn new(id: impl Into<ElementId>, steps: impl IntoIterator<Item = ChartStep>) -> Self {
        Self {
            id: id.into(),
            steps: steps.into_iter().collect(),
            title: None,
            bar: false,
            unit: String::new(),
            decimals: None,
            format: None,
            missing: None,
        }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Puts the bands in one strip, with the values below the points where they meet.
    pub fn bar(mut self) -> Self {
        self.bar = true;
        self
    }

    pub fn unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = unit.into();
        self
    }

    pub fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = Some(decimals);
        self
    }

    /// Writes every value, with its unit.
    pub fn format(mut self, format: impl Fn(f64) -> String + 'static) -> Self {
        self.format = Some(Rc::new(format));
        self
    }

    /// Adds the look of a missing value.
    pub fn no_data(mut self) -> Self {
        self.missing = Some(None);
        self
    }

    /// Adds the look of a missing value, with the app's own words.
    pub fn no_data_words(mut self, words: impl Into<SharedString>) -> Self {
        self.missing = Some(Some(words.into()));
        self
    }
}

/// A band's square, or a hatched one for a missing value.
fn swatch(color: Option<Hsla>, t: &Tokens) -> Div {
    let paint = t.paint("time-series-panel.base.rest.thresholdSwatch");
    let hatch = gpui::pattern_slash(t.color("muted"), 2.0, 2.0);
    div()
        .square(px(12.0))
        .rounded(t.radius("mini"))
        .bg(color.map_or(hatch, gpui::Background::from))
        .when_some(paint.ring, |el, (ink, width)| el.border(width).border_color(ink))
}

impl RenderOnce for ThresholdLegend {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let muted = t.color("muted-foreground");
        let write = |value: f64| match &self.format {
            Some(format) => format(value),
            None => format!("{}{}", format_value_in(value, self.decimals, locale(cx)), self.unit),
        };
        let ranges = bands(&self.steps, write, cx);
        let missing = self
            .missing
            .map(|words| words.unwrap_or_else(|| word(cx, "thresholdLegend.noData")))
            .map(|words| {
                row()
                    .flex_none()
                    .gap(px(6.0))
                    .text_color(muted)
                    .child(swatch(None, &t))
                    .child(words)
            });
        let color = |step: &ChartStep| token_color(&t, step.color.as_deref().unwrap_or("muted-foreground"));
        let frame = col()
            .id(self.id)
            .role(Role::Figure)
            .min_w_0()
            .gap(px(4.0))
            .text_role(&t, TextRole::Help)
            .children(
                self.title
                    .clone()
                    .map(|title| div().weight(&t, Weight::Medium).child(title)),
            )
            .when_some(self.title, |el, title| el.aria_label(title));
        if !self.bar {
            return frame.child(
                row()
                    .flex_wrap()
                    .gap_x(px(16.0))
                    .gap_y(px(4.0))
                    .children(self.steps.iter().zip(&ranges).map(|(step, range)| {
                        row()
                            .min_w_0()
                            .gap(px(6.0))
                            .child(swatch(Some(color(step)), &t))
                            .children(step.label.clone())
                            .when(!range.is_empty(), |el| {
                                el.child(div().tabular().text_color(muted).child(range.clone()))
                            })
                    }))
                    .children(missing),
            );
        }
        let count = self.steps.len() as f32;
        let labels = self.steps.iter().any(|step| step.label.is_some());
        let joins = self.steps.iter().enumerate().skip(1).filter_map(|(at, step)| {
            // as wide as a band, so its words stand in the middle over the join
            Some(
                div()
                    .absolute()
                    .left(relative((at as f32 - 0.5) / count))
                    .w(relative(1.0 / count))
                    .text_center()
                    .tabular()
                    .text_color(muted)
                    .child(write(step.value?)),
            )
        });
        frame.child(
            div()
                .flex()
                .items_start()
                .min_w_0()
                .gap(px(12.0))
                .child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.0))
                        .child(
                            div()
                                .flex()
                                .gap(px(1.0))
                                .h(px(8.0))
                                .children(self.steps.iter().enumerate().map(|(at, step)| {
                                    let radius = t.radius("mini");
                                    div()
                                        .flex_1()
                                        .bg(color(step))
                                        .when(at == 0, |el| el.rounded_l(radius))
                                        .when(at + 1 == self.steps.len(), |el| el.rounded_r(radius))
                                })),
                        )
                        .child(div().relative().h(px(16.0)).children(joins))
                        .when(labels, |el| {
                            el.child(
                                div()
                                    .flex()
                                    .children(self.steps.iter().zip(&ranges).map(|(step, range)| {
                                        let words = step.label.clone().map_or_else(|| range.clone(), Into::into);
                                        div().flex_1().min_w_0().truncate().text_center().child(words)
                                    })),
                            )
                        }),
                )
                .children(missing),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_messages_own_apostrophes_stand() {
        assert_eq!(unquoted("'{'from'}' to '{'to'}'"), "{from} to {to}");
        assert_eq!(unquoted("d'au moins '{'value'}'"), "d'au moins {value}");
        assert_eq!(unquoted("d''au moins '{'value'}'"), "d'au moins {value}");
    }

    #[test]
    fn a_reading_takes_the_color_of_its_step() {
        let steps = [
            ChartStep::new(None).color("critical"),
            ChartStep::new(Some(90.0)).color("warning"),
            ChartStep::new(Some(97.0)).color("good"),
        ];
        let color = |value| threshold_color(value, &steps);
        assert_eq!(color(Some(12.0)), Some("critical"));
        assert_eq!(color(Some(90.0)), Some("warning"));
        assert_eq!(color(Some(99.0)), Some("good"));
        assert_eq!(color(None), Some("critical"));
        assert_eq!(threshold_color(Some(1.0), &[]), None);
    }
}
