//! Number field (sokkel-design `parts/number-field`): a number that the user types, with its unit beside it. The arrow
//! keys, a stepper or a drag on its label also change it.

use std::rc::Rc;

use gpui::{App, ElementId, Entity, KeyDownEvent, SharedString, Window, prelude::*};

use super::entry::{Entry, FrameButton, Read, Typed, TypedField, Write};
use crate::numbers::{number_to, read_in};
use crate::{
    ControlSize, Field, Fielded, Issue, Scrub, ScrubRange, icons, locale, money::within_places, phrase, row, word,
};

/// A number as plain text, with a point before its decimals and without groups of digits.
pub fn write_number(value: f64) -> String {
    // the minus of nothing is not written
    format!("{}", if value == 0.0 { 0.0 } else { value })
}

/// The typed number, if it is finite. The text has digits with an optional sign, a point before the decimals and an
/// optional exponent. Spaces and underscores between the digits are ignored, and the minus sign (U+2212) is the same as
/// a hyphen.
pub fn read_number(text: &str) -> Option<f64> {
    let typed: String = text.chars().filter(|c| !c.is_whitespace() && *c != '_').collect();
    let typed = typed.replacen('\u{2212}', "-", 1);
    // `parse` also takes words such as `inf`
    if !typed
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E'))
    {
        return None;
    }
    typed.parse::<f64>().ok().filter(|value| value.is_finite())
}

/// The number that is `by` steps of `step` from `value`, within the limits. The steps start at `min` (or 0). A value
/// between two steps moves to the next step in that direction. If there is no value, it starts from 0.
pub fn step_number(value: Option<f64>, by: f64, step: f64, min: Option<f64>, max: Option<f64>) -> f64 {
    let clamp = |value: f64| {
        let value = min.map_or(value, |min| value.max(min));
        max.map_or(value, |max| value.min(max))
    };
    let Some(value) = value else {
        return clamp(0.0);
    };
    let origin = min.unwrap_or(0.0);
    let at = (value - origin) / step;
    let steps = if (at - at.round()).abs() < 1e-9 {
        at.round() + by
    } else if by > 0.0 {
        at.floor() + by
    } else {
        at.ceil() + by
    };
    let places = decimals(step).max(decimals(origin));
    let moved = format!("{:.places$}", origin + steps * step);
    clamp(moved.parse().unwrap_or(value))
}

/// How many decimals a number is written with.
pub(crate) fn decimals(value: f64) -> usize {
    let written = format!("{value}");
    written.find('.').map_or(0, |point| written.len() - point - 1)
}

#[derive(IntoElement)]
pub struct NumberField {
    inner: TypedField<f64>,
    step: f64,
    integer: bool,
    places: Option<u32>,
    stepper: bool,
    scrub: bool,
    localized: bool,
    read: Read<f64>,
    write: Write<f64>,
}

impl NumberField {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            inner: TypedField::new(
                id,
                label,
                "numberField",
                read_number,
                |value| write_number(*value),
                |value, other| value < other,
            ),
            step: 1.0,
            integer: false,
            places: None,
            stepper: false,
            scrub: false,
            localized: false,
            read: Rc::new(read_number),
            write: Rc::new(|value| write_number(*value)),
        }
    }

    /// The change of the number for an arrow key, for the stepper and for each pixel of a drag.
    pub fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }

    /// Accepts only whole numbers.
    pub fn integer(mut self) -> Self {
        self.integer = true;
        self
    }

    /// The maximum number of decimals. For no decimals, use [`NumberField::integer`].
    pub fn places(mut self, places: u32) -> Self {
        self.places = Some(places);
        self
    }

    /// Adds minus and plus buttons at the end of the frame.
    pub fn stepper(mut self) -> Self {
        self.stepper = true;
        self
    }

    /// Lets the user drag the label to change the number. If the field is bare in a [`crate::PropertyRow`], the user
    /// drags the label of the row.
    pub fn scrub(mut self) -> Self {
        self.scrub = true;
        self
    }

    /// Text that is no number leaves the value as it was, and is written over once left.
    pub(crate) fn keep(mut self) -> Self {
        self.inner.keep = true;
        self
    }

    /// Joined to a tag before it: no edge and no corners at its start.
    pub(crate) fn joined(mut self) -> Self {
        self.inner.joined = true;
        self
    }

    /// Text before the number, such as a currency.
    pub fn prefix(mut self, words: impl Into<SharedString>) -> Self {
        self.inner.prefix = Some(words.into());
        self
    }

    /// Text after the number, such as its unit.
    pub fn suffix(mut self, words: impl Into<SharedString>) -> Self {
        self.inner.suffix = Some(words.into());
        self
    }

    /// Writes and reads the number with the marks of the app's locale: `1 250,5` in nb-NO. Without this, the field has
    /// plain digits with a point in each locale. It replaces the functions of [`NumberField::format`].
    pub fn localized(mut self) -> Self {
        self.localized = true;
        self
    }

    /// The functions that write the number and read it from the typed text. The default is [`write_number`] and
    /// [`read_number`], plain digits with a point.
    ///
    /// For the marks of the app's locale, use [`NumberField::localized`]. For the marks of another locale or a fixed
    /// number of decimals, use [`crate::numbers::number_to`] and [`crate::numbers::read_in`].
    pub fn format(
        mut self,
        write: impl Fn(f64) -> String + 'static,
        read: impl Fn(&str) -> Option<f64> + 'static,
    ) -> Self {
        self.write = Rc::new(move |value| write(*value));
        self.read = Rc::new(read);
        self
    }
}

impl Fielded for NumberField {
    fn field_mut(&mut self) -> &mut Field {
        &mut self.inner.field
    }
}

impl Typed for NumberField {
    type Value = f64;

    fn typed_mut(&mut self) -> &mut TypedField<f64> {
        &mut self.inner
    }
}

/// The steps a key asks for: one for the arrows, ten with Shift or for the page keys.
pub(crate) fn key_steps(event: &KeyDownEvent) -> Option<f64> {
    let modifiers = event.keystroke.modifiers;
    if modifiers.alt || modifiers.platform || modifiers.control {
        return None;
    }
    let steps = match event.keystroke.key.as_str() {
        "up" => 1.0,
        "down" => -1.0,
        "pageup" => 10.0,
        "pagedown" => -10.0,
        _ => return None,
    };
    Some(if modifiers.shift { steps * 10.0 } else { steps })
}

/// How a value stands to its bounds and its grid of steps.
#[derive(Clone, Copy)]
pub(crate) struct Steps {
    pub step: f64,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

impl Steps {
    pub fn from(self, value: Option<f64>, by: f64) -> f64 {
        step_number(value, by, self.step, self.min, self.max)
    }

    pub fn range(self) -> ScrubRange {
        ScrubRange {
            step: self.step,
            min: self.min,
            max: self.max,
        }
    }

    /// The minus and the plus at a frame's end, each shut at its bound.
    pub fn stepper<F: Fn(f64, &mut Window, &mut App) + Clone + 'static>(
        self,
        id: &ElementId,
        size: ControlSize,
        value: Option<f64>,
        by: F,
        cx: &App,
    ) -> impl IntoElement + use<F> {
        let least = value.zip(self.min).is_some_and(|(value, min)| value <= min);
        let most = value.zip(self.max).is_some_and(|(value, max)| value >= max);
        let ways = [
            (icons::MINUS, "decrease", -1.0, least),
            (icons::PLUS, "increase", 1.0, most),
        ];
        row().flex_none().children(ways.map(|(icon, name, steps, stop)| {
            let by = by.clone();
            FrameButton::new((id.clone(), name), icon, word(cx, &format!("numberField.{name}")))
                .size(size)
                .skip()
                .shut(stop)
                .on_click(move |window, cx| by(steps, window, cx))
        }))
    }
}

/// What is wrong with text typed for a number that takes `places` decimals: that it is no number,
/// or that it has too many of them. `sample` shows how one is written.
pub(crate) fn number_issue(reads: bool, places: Option<u32>, sample: String, cx: &App) -> Issue {
    let words = match places {
        _ if !reads => word(cx, "numberField.unreadable"),
        Some(0) | None => word(cx, "numberField.whole"),
        Some(most) => phrase(cx, "numberField.places", &[("count", f64::from(most).into())]),
    };
    Issue::critical(words).detail(phrase(cx, "numberField.example", &[("sample", sample.into())]))
}

impl RenderOnce for NumberField {
    fn render(mut self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        if self.localized {
            let (writes, reads) = (locale(cx).to_owned(), locale(cx).to_owned());
            // 20 decimals, so that the text never has less than the value
            self = self.format(
                move |value| number_to(value, 0..=20, &writes),
                move |text| read_in(text, &reads),
            );
        }
        let mut inner = self.inner;
        let integer = self.integer || self.places == Some(0);
        let places = if integer { Some(0) } else { self.places };
        let (parse, write) = (self.read.clone(), self.write.clone());
        inner.read =
            Rc::new(move |text| parse(text).filter(|value| places.is_none_or(|most| within_places(*value, most))));
        inner.write = self.write;
        let read = self.read;
        inner.unreadable = Rc::new(move |text, cx| {
            let sample = write(&if places == Some(0) { 1250.0 } else { 1250.5 });
            number_issue(read(text).is_some(), places, sample, cx)
        });
        let steps = Steps {
            step: self.step,
            min: inner.min,
            max: inner.max,
        };
        let id = inner.field.id.clone();
        let size = inner.size;
        if self.scrub && inner.takes() {
            let change = inner.change.clone();
            let scrub = Scrub::new(inner.value, steps.range(), move |value, window, cx| {
                if let Some(change) = &change {
                    change(&Some(value), window, cx);
                }
            });
            inner.scrub(scrub, cx);
        }
        let by = move |entry: &Entity<Entry<f64>>, by: f64, window: &mut Window, cx: &mut App| {
            entry.update(cx, |entry, cx| {
                let next = steps.from(entry.value().copied(), by);
                entry.set(Some(next), window, cx);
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
            let value = entry.read(cx).value().copied();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_as_they_are_typed() {
        assert_eq!(read_number("1 250.5"), Some(1250.5));
        assert_eq!(read_number("1_000"), Some(1000.0));
        assert_eq!(read_number("\u{2212}4"), Some(-4.0));
        assert_eq!(read_number("1e-7"), Some(1e-7));
        assert_eq!(read_number(".5"), Some(0.5));
        for text in ["", "-", "inf", "NaN", "12kr", "1,250", "1e999"] {
            assert_eq!(read_number(text), None, "{text}");
        }
    }

    #[test]
    fn numbers_are_written_plainly() {
        assert_eq!(write_number(1250.5), "1250.5");
        assert_eq!(write_number(-0.0), "0");
    }

    #[test]
    fn steps_fall_on_the_grid_within_the_bounds() {
        assert_eq!(step_number(Some(7.0), 1.0, 5.0, None, None), 10.0);
        assert_eq!(step_number(Some(7.0), -1.0, 5.0, None, None), 5.0);
        assert_eq!(step_number(Some(0.1), 2.0, 0.1, None, None), 0.3);
        assert_eq!(step_number(Some(1.0), 1.0, 2.0, Some(1.0), Some(2.5)), 2.5);
        assert_eq!(step_number(None, 1.0, 1.0, Some(3.0), None), 3.0);
    }
}
