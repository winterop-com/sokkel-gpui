//! Money field (sokkel-design `parts/money-field`): a sum typed in, held in minor units.

use std::rc::Rc;

use gpui::{App, ElementId, Entity, SharedString, Window, prelude::*};

use super::entry::{Entry, Typed, TypedField};
use super::number_field::{Steps, key_steps, number_issue};
use crate::{Field, Fielded, MoneyDisplay, MoneyFormat, Scrub, locale, money::within_places};

/// The value, the bounds and the step are whole minor units: 7250 NOK is written `72.50`.
#[derive(IntoElement)]
pub struct MoneyField {
    inner: TypedField<i64>,
    format: MoneyFormat,
    locale: Option<SharedString>,
    step: Option<i64>,
    stepper: bool,
    scrub: bool,
}

impl MoneyField {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, currency: impl Into<String>) -> Self {
        Self {
            // how sums are read and written is known once the locale is
            inner: TypedField::new(
                id,
                label,
                "numberField",
                |_| None,
                |_| String::new(),
                |value, other| value < other,
            ),
            format: MoneyFormat::new(currency),
            locale: None,
            step: None,
            stepper: false,
            scrub: false,
        }
    }

    /// The digits after the decimal mark: the currency's own when none are given.
    pub fn exponent(mut self, exponent: impl Into<Option<u32>>) -> Self {
        self.format = self.format.exponent(exponent.into());
        self
    }

    /// How the currency is named beside the number.
    pub fn display(mut self, display: MoneyDisplay) -> Self {
        self.format = self.format.display(display);
        self
    }

    /// The locale the sum is written and read in; the app's by default.
    pub fn locale(mut self, locale: impl Into<SharedString>) -> Self {
        self.locale = Some(locale.into());
        self
    }

    /// How far an arrow key moves the sum, in minor units: one whole unit by default.
    pub fn step(mut self, step: i64) -> Self {
        self.step = Some(step);
        self
    }

    /// Minus and plus buttons at the frame's end.
    pub fn stepper(mut self) -> Self {
        self.stepper = true;
        self
    }

    /// The label is a handle to drag, as [`crate::NumberField::scrub`].
    pub fn scrub(mut self) -> Self {
        self.scrub = true;
        self
    }
}

impl Fielded for MoneyField {
    fn field_mut(&mut self) -> &mut Field {
        &mut self.inner.field
    }
}

impl Typed for MoneyField {
    type Value = i64;

    fn typed_mut(&mut self) -> &mut TypedField<i64> {
        &mut self.inner
    }
}

impl RenderOnce for MoneyField {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut inner = self.inner;
        let tag = self.locale.as_ref().map_or(locale(cx), |tag| tag.as_ref());
        let format = self.format.locale(tag);
        let places = format.places();
        let unit = format.unit();
        match format.mark() {
            Some((mark, true)) => inner.prefix = Some(mark.into()),
            Some((mark, false)) => inner.suffix = Some(mark.into()),
            None => {}
        }
        let of = |act: fn(&MoneyFormat, i64) -> String| {
            let format = format.clone();
            Rc::new(move |sum: &i64| act(&format, *sum))
        };
        inner.write = of(MoneyFormat::number);
        inner.say = Some(of(MoneyFormat::write));
        let read = format.clone();
        inner.read = Rc::new(move |text| {
            let sum = read.read(text).filter(|sum| within_places(*sum, places))?;
            Some((sum * unit as f64).round() as i64)
        });
        inner.unreadable = Rc::new(move |text, cx| {
            let sample = if places == 0 { 1250 } else { unit * 1250 + unit / 2 };
            number_issue(format.read(text).is_some(), Some(places), format.number(sample), cx)
        });

        let steps = Steps {
            step: self.step.unwrap_or(unit) as f64,
            min: inner.min.map(|min| min as f64),
            max: inner.max.map(|max| max as f64),
        };
        let (id, size) = (inner.field.id.clone(), inner.size);
        if self.scrub && inner.takes() {
            let change = inner.change.clone();
            let value = inner.value.map(|value| value as f64);
            let scrub = Scrub::new(value, steps.range(), move |value, window, cx| {
                if let Some(change) = &change {
                    change(&Some(value.round() as i64), window, cx);
                }
            });
            inner.scrub(scrub, cx);
        }
        let by = move |entry: &Entity<Entry<i64>>, by: f64, window: &mut Window, cx: &mut App| {
            entry.update(cx, |entry, cx| {
                let next = steps.from(entry.value().map(|sum| *sum as f64), by);
                entry.set(Some(next.round() as i64), window, cx);
            });
        };
        let inner = inner.keys(move |event, entry, window, cx| {
            let steps = key_steps(event);
            if let Some(steps) = steps {
                by(entry, steps, window, cx);
            }
            steps.is_some()
        });
        if !self.stepper {
            return inner;
        }
        inner.end(move |entry, _, cx| {
            let value = entry.read(cx).value().map(|sum| *sum as f64);
            let entry = entry.clone();
            steps.stepper(
                &id,
                size,
                value,
                move |steps, window, cx| by(&entry, steps, window, cx),
                cx,
            )
        })
    }
}
