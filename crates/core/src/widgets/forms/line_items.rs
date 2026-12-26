//! Line items (sokkel-design `parts/line-items`): lines of money with their total, as on a bill.

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use crate::{MoneyFormat, PaintExt, TextExt, TextRole, Weight, col, text_width, tokens, word};

/// One line: its label, and its sum in full minor units. A credit is less than zero.
#[derive(Clone, Debug, PartialEq)]
pub struct LineItem {
    label: SharedString,
    detail: Option<SharedString>,
    amount: i64,
}

impl LineItem {
    pub fn new(label: impl Into<SharedString>, amount: i64) -> Self {
        Self {
            label: label.into(),
            detail: None,
            amount,
        }
    }

    /// A muted line below the label.
    pub fn detail(mut self, words: impl Into<SharedString>) -> Self {
        self.detail = Some(words.into());
        self
    }
}

#[derive(IntoElement)]
pub struct LineItems {
    id: ElementId,
    format: MoneyFormat,
    items: Vec<LineItem>,
    total: Option<i64>,
    total_label: Option<SharedString>,
    note: Option<SharedString>,
    label: Option<SharedString>,
}

impl LineItems {
    /// The `items`, in the currency and locale of `format`. Their sum is the total.
    pub fn new(id: impl Into<ElementId>, format: MoneyFormat, items: impl IntoIterator<Item = LineItem>) -> Self {
        let items: Vec<_> = items.into_iter().collect();
        Self {
            id: id.into(),
            total: Some(items.iter().map(|item| item.amount).sum()),
            format,
            items,
            total_label: None,
            note: None,
            label: None,
        }
    }

    /// A total that is different from the sum of the lines.
    pub fn total(mut self, total: i64) -> Self {
        self.total = Some(total);
        self
    }

    pub fn without_total(mut self) -> Self {
        self.total = None;
        self
    }

    pub fn total_label(mut self, words: impl Into<SharedString>) -> Self {
        self.total_label = Some(words.into());
        self
    }

    /// A line below the list: what the total includes.
    pub fn note(mut self, words: impl Into<SharedString>) -> Self {
        self.note = Some(words.into());
        self
    }

    /// The name of the list for a screen reader.
    pub fn label(mut self, words: impl Into<SharedString>) -> Self {
        self.label = Some(words.into());
        self
    }
}

impl RenderOnce for LineItems {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("line-items.base.{state}.{piece}"));
        let write = |amount: i64| SharedString::from(self.format.write(amount));
        let widest = self
            .items
            .iter()
            .map(|item| item.amount)
            .chain(self.total)
            .map(|amount| text_width(&write(amount), TextRole::Action, &t, window))
            .fold(px(0.0), gpui::Pixels::max);
        let line = |label: gpui::Div, amount: SharedString, credit: bool| {
            div()
                .flex()
                .items_start()
                .gap(px(16.0))
                .child(label.flex_1().min_w_0())
                .child(
                    div()
                        .flex_none()
                        .min_w(widest)
                        .flex()
                        .justify_end()
                        .whitespace_nowrap()
                        .tabular()
                        .when(credit, |a| a.paint(paint("credit", "amount")))
                        .child(amount),
                )
        };
        let total = self.total.map(|total| {
            let label = self.total_label.unwrap_or_else(|| word(cx, "lineItems.total"));
            let name = format!("{label}, {}", write(total));
            line(div().child(label), write(total), false)
                .id("total")
                .role(Role::ListItem)
                .aria_label(name)
                .mt(px(4.0))
                .pt(px(10.0))
                .border_t_1()
                .when_some(paint("rest", "total").rule, |l, rule| l.border_color(rule))
                .weight(&t, Weight::Semibold)
        });
        col()
            .id(self.id)
            .role(Role::List)
            .when_some(self.label, |l, label| l.aria_label(label))
            .w_full()
            .min_w_0()
            .gap(px(6.0))
            .text_role(&t, TextRole::Sm)
            .children(self.items.iter().enumerate().map(|(i, item)| {
                let amount = write(item.amount);
                let detail = item.detail.clone();
                let name = [Some(&item.label), detail.as_ref(), Some(&amount)]
                    .into_iter()
                    .flatten()
                    .map(SharedString::as_ref)
                    .collect::<Vec<_>>()
                    .join(", ");
                let label = col().child(item.label.clone()).children(detail.map(|words| {
                    div()
                        .text_role(&t, TextRole::Help)
                        .paint(paint("rest", "detail"))
                        .child(words)
                }));
                line(label, amount, item.amount < 0)
                    .id(("line", i))
                    .role(Role::ListItem)
                    .aria_label(name)
            }))
            .children(total)
            .children(self.note.map(|words| {
                div()
                    .text_role(&t, TextRole::Help)
                    .paint(paint("rest", "note"))
                    .child(words)
            }))
    }
}
