//! Money (sokkel-design `parts/money`): a sum in minor units, written in the form of the locale.

use gpui::{App, Role, SharedString, Window, div, prelude::*, px};

use crate::{MoneyDisplay, MoneyFormat, MoneySign, PaintExt, TextExt, locale, phrase, row, tokens};

/// A sum in the size and color of the text around it. Its digits have the same width, and it never breaks across lines.
#[derive(IntoElement)]
pub struct Money {
    value: i64,
    was: Option<i64>,
    format: MoneyFormat,
    locale: Option<SharedString>,
}

impl Money {
    /// `value` is in whole minor units of `currency`, an ISO 4217 code: 7250 is 72.50 NOK.
    pub fn new(value: i64, currency: impl Into<String>) -> Self {
        Self {
            value,
            was: None,
            format: MoneyFormat::new(currency),
            locale: None,
        }
    }

    /// The old sum, with a line through it, before the new one.
    pub fn was(mut self, was: impl Into<Option<i64>>) -> Self {
        self.was = was.into();
        self
    }

    /// The number of digits after the decimal mark. The default is that of the currency.
    pub fn exponent(mut self, exponent: impl Into<Option<u32>>) -> Self {
        self.format = self.format.exponent(exponent.into());
        self
    }

    pub fn display(mut self, display: MoneyDisplay) -> Self {
        self.format = self.format.display(display);
        self
    }

    pub fn sign(mut self, sign: MoneySign) -> Self {
        self.format = self.format.sign(sign);
        self
    }

    /// Shows a sum without decimals if they are all zero.
    pub fn trim(mut self) -> Self {
        self.format = self.format.trim(true);
        self
    }

    /// The locale for the sum. The default is the app's locale.
    pub fn locale(mut self, locale: impl Into<SharedString>) -> Self {
        self.locale = Some(locale.into());
        self
    }
}

impl RenderOnce for Money {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let tag = self.locale.as_ref().map_or(locale(cx), |tag| tag.as_ref());
        let format = self.format.locale(tag);
        let now = SharedString::from(format.write(self.value));
        let Some(was) = self.was else {
            return div()
                .flex_none()
                .whitespace_nowrap()
                .tabular()
                .child(now)
                .into_any_element();
        };
        let was = SharedString::from(format.write(was));
        let said = phrase(cx, "money.was", &[("was", (&was).into()), ("now", (&now).into())]);
        row()
            .id(said.clone())
            .role(Role::Label)
            .aria_label(said)
            .flex_none()
            .items_baseline()
            .gap(px(6.0))
            .whitespace_nowrap()
            .tabular()
            .child(div().line_through().paint(t.paint("money.base.rest.former")).child(was))
            .child(div().paint(t.paint("money.base.former.sum")).child(now))
            .into_any_element()
    }
}
