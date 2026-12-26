//! Money choice field (sokkel-design `parts/money-choice-field`): a sum that the user chooses from a few, or types.

use std::rc::Rc;

use gpui::{App, ElementId, SharedString, Window, div, prelude::*, px};

use super::entry::{Change, Typed};
use super::follow::Follow;
use super::money_field::MoneyField;
use super::segmented::{Segment, Segmented, SegmentedVariant};
use crate::{Field, Fielded, MoneyDisplay, MoneyFormat, col, locale, word};

/// The field. The value, the sums to choose from and the limits are whole minor units.
#[derive(IntoElement)]
pub struct MoneyChoiceField {
    field: Field,
    currency: SharedString,
    amounts: Vec<i64>,
    value: Option<i64>,
    min: Option<i64>,
    max: Option<i64>,
    exponent: Option<u32>,
    display: MoneyDisplay,
    locale: Option<SharedString>,
    variant: SegmentedVariant,
    placeholder: SharedString,
    change: Option<Change<Option<i64>>>,
}

/// Whether the field for a sum of one's own is open, and whether a press opened it.
struct Other {
    open: bool,
    pressed: bool,
    value: Follow<Option<i64>>,
}

impl MoneyChoiceField {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        currency: impl Into<SharedString>,
        amounts: impl IntoIterator<Item = i64>,
    ) -> Self {
        Self {
            field: Field::new(id, label),
            currency: currency.into(),
            amounts: amounts.into_iter().collect(),
            value: None,
            min: None,
            max: None,
            exponent: None,
            display: MoneyDisplay::Symbol,
            locale: None,
            variant: SegmentedVariant::default(),
            placeholder: SharedString::default(),
            change: None,
        }
    }

    /// The sum. If it is not one of the choices, the field for the user's own sum opens with it.
    pub fn value(mut self, value: impl Into<Option<i64>>) -> Self {
        self.value = value.into();
        self
    }

    /// The minimum sum that the user can type.
    pub fn min(mut self, min: impl Into<Option<i64>>) -> Self {
        self.min = min.into();
        self
    }

    pub fn max(mut self, max: impl Into<Option<i64>>) -> Self {
        self.max = max.into();
        self
    }

    pub fn exponent(mut self, exponent: impl Into<Option<u32>>) -> Self {
        self.exponent = exponent.into();
        self
    }

    pub fn display(mut self, display: MoneyDisplay) -> Self {
        self.display = display;
        self
    }

    pub fn locale(mut self, locale: impl Into<SharedString>) -> Self {
        self.locale = Some(locale.into());
        self
    }

    /// The look of the choices.
    pub fn variant(mut self, variant: SegmentedVariant) -> Self {
        self.variant = variant;
        self
    }

    /// The placeholder of the field where the user types.
    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = words.into();
        self
    }

    /// Called with each valid sum that the user chooses or types, and with `None` when the typed sum becomes empty.
    pub fn on_change(mut self, change: impl Fn(&Option<i64>, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl Fielded for MoneyChoiceField {
    fn field_mut(&mut self) -> &mut Field {
        &mut self.field
    }
}

impl RenderOnce for MoneyChoiceField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut field = self.field;
        let id = field.id.clone();
        let value = self.value;
        let offered = value.is_some_and(|sum| self.amounts.contains(&sum));
        let other = window.use_keyed_state((id.clone(), "other"), cx, |_, _| Other {
            open: false,
            pressed: false,
            value: Follow::new(None),
        });
        other.update(cx, |other, _| {
            if other.value.changed(&value) {
                other.open = value.is_some() && !offered;
                other.pressed = false;
            }
        });
        let (open, pressed) = (other.read(cx).open, other.read(cx).pressed);
        let tag = self.locale.unwrap_or_else(|| locale(cx).to_owned().into());
        let format = MoneyFormat::new(self.currency.to_string())
            .locale(tag.to_string())
            .exponent(self.exponent)
            .display(self.display)
            .trim(true);
        let mut options: Vec<_> = self
            .amounts
            .iter()
            .map(|sum| Segment::new(sum.to_string(), format.write(*sum)))
            .collect();
        options.push(Segment::new("other", word(cx, "moneyChoiceField.other")));
        let chosen = match value {
            _ if open => Some("other".into()),
            Some(sum) if offered => Some(sum.to_string().into()),
            _ => None,
        };
        let change = self.change.map(|change| {
            let other = other.clone();
            move |sum: &Option<i64>, window: &mut Window, cx: &mut App| {
                other.update(cx, |other, _| other.value.say(*sum));
                change(sum, window, cx);
            }
        });
        let picks = change.clone();
        let choice = Segmented::new((id.clone(), "choice"), field.label.clone(), options)
            .field_size()
            .fill()
            .variant(self.variant)
            .tone(field.tone().filter(|_| !field.shut()))
            .disabled(field.shut())
            .value(chosen)
            .on_change(move |picked, window, cx| {
                let sum = picked.parse::<i64>().ok();
                other.update(cx, |other, cx| {
                    other.open = sum.is_none();
                    other.pressed = true;
                    cx.notify();
                });
                if let Some(change) = picks.as_ref().filter(|_| sum.is_some() && sum != value) {
                    change(&sum, window, cx);
                }
            });

        let help = if open { field.help.take() } else { None };
        let (required, shut) = (field.required, field.shut());
        let control = div()
            .relative()
            .w_full()
            .min_w_0()
            .pr(field.end_pad(px(0.0)))
            .child(choice);
        let framed = field.clone().frame(control, None, window, cx);
        let whole = col().w_full().min_w_0().gap(px(12.0)).child(framed).when(open, |f| {
            let mut own = MoneyField::new(
                (id, "sum"),
                word(cx, "moneyChoiceField.amount"),
                self.currency.to_string(),
            )
            .exponent(self.exponent)
            .display(self.display)
            .locale(tag)
            .min(self.min)
            .max(self.max)
            .required(required)
            .disabled(shut)
            .placeholder(self.placeholder)
            .value(value);
            own.field_mut().help = help;
            if let Some(change) = change {
                own = own.on_change(change);
            }
            f.child(if pressed { own.autofocus() } else { own })
        });
        field.explain(whole, window, cx)
    }
}
