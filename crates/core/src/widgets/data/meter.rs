//! Meter (sokkel-design `parts/meter`): how much of something there is on a known scale.

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::pieces::bar;
use crate::{PaintExt, TextExt, TextRole, Weight, col, numbers::locale_number, row, tokens};

/// Which end of the scale is the good one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MeterOptimum {
    /// For what fills up, a disk or a quota: a fuller bar reads worse.
    #[default]
    Low,
    /// For what should stay full, a battery.
    High,
}

/// How a value stands against its bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeterTone {
    /// Without bounds.
    None,
    Good,
    Warning,
    Critical,
}

impl MeterTone {
    fn key(self) -> &'static str {
        match self {
            Self::None => "rest",
            Self::Good => "good",
            Self::Warning => "warning",
            Self::Critical => "critical",
        }
    }
}

/// Good up to the good bound, warning up to the bad one, critical past it.
pub fn meter_tone(value: f64, low: Option<f64>, high: Option<f64>, optimum: MeterOptimum) -> MeterTone {
    let (Some(low), Some(high)) = (low.or(high), high.or(low)) else {
        return MeterTone::None;
    };
    match optimum {
        MeterOptimum::Low if value <= low => MeterTone::Good,
        MeterOptimum::Low if value <= high => MeterTone::Warning,
        MeterOptimum::High if value >= high => MeterTone::Good,
        MeterOptimum::High if value >= low => MeterTone::Warning,
        _ => MeterTone::Critical,
    }
}

#[derive(IntoElement)]
pub struct Meter {
    id: ElementId,
    value: f64,
    min: f64,
    max: f64,
    low: Option<f64>,
    high: Option<f64>,
    optimum: MeterOptimum,
    label: Option<SharedString>,
    said: Option<SharedString>,
    show_value: bool,
}

impl Meter {
    /// `value` on a scale from 0 to 100.
    pub fn new(id: impl Into<ElementId>, value: f64) -> Self {
        Self {
            id: id.into(),
            value,
            min: 0.0,
            max: 100.0,
            low: None,
            high: None,
            optimum: MeterOptimum::default(),
            label: None,
            said: None,
            show_value: true,
        }
    }

    pub fn range(mut self, min: f64, max: f64) -> Self {
        self.min = min;
        self.max = max;
        self
    }

    /// Where the scale stops being good, and where it turns critical.
    pub fn bounds(mut self, low: f64, high: f64) -> Self {
        self.low = Some(low);
        self.high = Some(high);
        self
    }

    pub fn optimum(mut self, optimum: MeterOptimum) -> Self {
        self.optimum = optimum;
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The value as the app writes it, "41 of 64 GB"; a whole percent of the scale without.
    pub fn value_text(mut self, said: impl Into<SharedString>) -> Self {
        self.said = Some(said.into());
        self
    }

    /// Draws the bar without its value.
    pub fn no_value(mut self) -> Self {
        self.show_value = false;
        self
    }

    fn share(&self) -> f64 {
        if self.value.is_finite() && self.max > self.min {
            ((self.value - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

impl RenderOnce for Meter {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let share = self.share();
        let tone = meter_tone(self.value, self.low, self.high, self.optimum);
        let paint = |piece: &str| {
            t.try_paint(&format!("meter.base.{}.{piece}", tone.key()))
                .unwrap_or_else(|| t.paint(&format!("meter.base.rest.{piece}")))
        };
        let said = self
            .said
            .unwrap_or_else(|| format!("{}%", locale_number((share * 100.0).round())).into());
        let name = self.label.clone().unwrap_or_else(|| said.clone());
        col()
            .id(self.id)
            .role(Role::Meter)
            .aria_label(name)
            .aria_value(said.clone())
            .aria_numeric_value(self.value)
            .aria_min_numeric_value(self.min)
            .aria_max_numeric_value(self.max)
            .w_full()
            .gap(px(6.0))
            .when(self.label.is_some() || self.show_value, |meter| {
                meter.child(
                    row()
                        .gap(px(12.0))
                        .children(
                            self.label
                                .map(|label| div().min_w_0().text_role(&t, TextRole::Action).child(label)),
                        )
                        .when(self.show_value, |line| {
                            line.child(
                                div()
                                    .ml_auto()
                                    .flex_none()
                                    .text_role(&t, TextRole::Sm)
                                    .when(tone == MeterTone::Critical, |v| v.weight(&t, Weight::Medium))
                                    .tabular()
                                    .paint(paint("value"))
                                    .child(said),
                            )
                        }),
                )
            })
            .child(bar(share as f32, px(6.0), paint("track"), paint("indicator")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_takes_the_tone_of_the_end_it_stands_at() {
        let tone = |value, optimum| meter_tone(value, Some(70.0), Some(90.0), optimum);
        assert_eq!(tone(70.0, MeterOptimum::Low), MeterTone::Good);
        assert_eq!(tone(85.0, MeterOptimum::Low), MeterTone::Warning);
        assert_eq!(tone(91.0, MeterOptimum::Low), MeterTone::Critical);
        assert_eq!(tone(95.0, MeterOptimum::High), MeterTone::Good);
        assert_eq!(tone(75.0, MeterOptimum::High), MeterTone::Warning);
        assert_eq!(tone(10.0, MeterOptimum::High), MeterTone::Critical);
        assert_eq!(meter_tone(10.0, None, None, MeterOptimum::Low), MeterTone::None);
        assert_eq!(
            meter_tone(10.0, Some(5.0), None, MeterOptimum::Low),
            MeterTone::Critical
        );
    }
}
