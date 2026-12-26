//! Usage line (sokkel-ui `UsageLine`): the cost and the speed of an answer.

use gpui::{App, Role, SharedString, Window, div, prelude::*, px};

use crate::numbers::to_fixed;
use crate::{TextExt, TextRole, phrase, row, tokens, word};

/// One muted line below an answer. It shows the tokens in and out, the time to the first token, the rate and the total
/// time. The numbers have the color of the text, and their units are muted.
///
/// The line leaves out a value that the app does not give. Thus it can start with only the count, and add the other
/// values when the answer ends.
#[derive(Clone, Debug, Default, PartialEq, IntoElement)]
pub struct UsageLine {
    input: Option<f64>,
    output: f64,
    first_token: Option<f64>,
    rate: Option<f64>,
    latency: Option<f64>,
    live: bool,
    note: Option<SharedString>,
}

impl UsageLine {
    /// The number of tokens that the model wrote.
    pub fn new(output: f64) -> Self {
        Self {
            output,
            ..Default::default()
        }
    }

    /// The number of tokens in the prompt.
    pub fn input(mut self, tokens: f64) -> Self {
        self.input = Some(tokens);
        self
    }

    /// The milliseconds from the request to the first token.
    pub fn first_token(mut self, ms: impl Into<Option<f64>>) -> Self {
        self.first_token = ms.into();
        self
    }

    /// The number of tokens in a second, counted from the first token.
    pub fn rate(mut self, per_second: impl Into<Option<f64>>) -> Self {
        self.rate = per_second.into();
        self
    }

    /// The milliseconds for the full answer, or up to now.
    pub fn latency(mut self, ms: impl Into<Option<f64>>) -> Self {
        self.latency = ms.into();
        self
    }

    /// The answer is still in progress. Words after the count show that it is the count up to now.
    pub fn live(mut self, live: bool) -> Self {
        self.live = live;
        self
    }

    /// A last muted fact, such as why the answer ended: `max tokens`.
    pub fn note(mut self, note: impl Into<Option<SharedString>>) -> Self {
        self.note = note.into();
        self
    }
}

fn to_places(value: f64, digits: usize) -> f64 {
    to_fixed(value, digits).parse().unwrap_or(value)
}

/// A time as the line says it: whole milliseconds under a second, then seconds, to two places
/// under ten and one above.
fn time(ms: f64) -> (f64, &'static str) {
    if ms < 1000.0 {
        return (ms.round(), "ms");
    }
    let seconds = ms / 1000.0;
    (to_places(seconds, if seconds < 10.0 { 2 } else { 1 }), "s")
}

/// A rate as the line says it: whole from a hundred up, else to one place.
fn speed(per_second: f64) -> f64 {
    to_places(per_second, usize::from(per_second < 100.0))
}

impl RenderOnce for UsageLine {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let ink = t.color("foreground");
        let count = |tokens: f64| phrase(cx, "usageLine.count", &[("tokens", tokens.into())]);
        let took = |ms: f64| {
            let (value, unit) = time(ms);
            phrase(cx, "usageLine.time", &[("value", value.into()), ("unit", unit.into())])
        };
        // a figure with the words before and after it
        let fact = |before: Option<SharedString>, figure: SharedString, after: Option<SharedString>| {
            row()
                .flex_none()
                .gap(px(7.0))
                .children(before)
                .child(div().text_color(ink).child(figure))
                .children(after)
        };
        let mut output = word(cx, "usageLine.output");
        if self.live {
            output = format!("{output} {}", word(cx, "usageLine.soFar")).into();
        }
        row()
            .id("usage")
            .role(Role::Paragraph)
            .aria_label(word(cx, "usageLine.label"))
            .flex_wrap()
            .gap_x(px(12.0))
            .gap_y(px(2.0))
            .code_role(&t, TextRole::Xs)
            .tabular()
            .text_color(t.color("muted-foreground"))
            .children(
                self.input
                    .map(|tokens| fact(None, count(tokens), Some(word(cx, "usageLine.input")))),
            )
            .child(fact(None, count(self.output), Some(output)))
            .children(
                self.first_token
                    .map(|ms| fact(Some(word(cx, "usageLine.firstToken")), took(ms), None)),
            )
            .children(self.rate.map(|rate| {
                let said = phrase(cx, "usageLine.speed", &[("rate", speed(rate).into())]);
                fact(None, said, Some(word(cx, "usageLine.rate")))
            }))
            .children(self.latency.map(|ms| fact(None, took(ms), None)))
            .children(self.note)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_rates_are_rounded_as_the_web_rounds_them() {
        assert_eq!(time(240.4), (240.0, "ms"));
        assert_eq!(time(1000.0), (1.0, "s"));
        assert_eq!(time(9_876.0), (9.88, "s"));
        assert_eq!(time(12_340.0), (12.3, "s"));
        assert_eq!(speed(31.44), 31.4);
        assert_eq!(speed(121.5), 122.0);
    }
}
