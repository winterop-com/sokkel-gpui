//! What goes with the thing an action removes or changes (after sokkel-ui's `ConsequenceList`,
//! which has no spec): a row for each kind, with how many. It stands in a confirm's body.

use gpui::{App, Role, SharedString, Window, div, prelude::*, px};

use crate::numbers::locale_number;
use crate::{Icon, TextExt, TextRole, Weight, col, row, tokens, word};

/// One kind of thing that goes: 12 runs, 3 schedules.
#[derive(Clone, Debug)]
pub struct Consequence {
    label: SharedString,
    count: Option<usize>,
    detail: Option<SharedString>,
    icon: Option<Icon>,
}

impl Consequence {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            count: None,
            detail: None,
            icon: None,
        }
    }

    pub fn count(mut self, count: impl Into<Option<usize>>) -> Self {
        self.count = count.into();
        self
    }

    /// What that means, in a line.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }
}

/// It draws nothing where there is nothing to list.
#[derive(IntoElement)]
pub struct ConsequenceList {
    items: Vec<Consequence>,
    neutral: bool,
    heading: Option<SharedString>,
}

impl ConsequenceList {
    pub fn new(items: impl IntoIterator<Item = Consequence>) -> Self {
        Self {
            items: items.into_iter().collect(),
            neutral: false,
            heading: None,
        }
    }

    /// They are moved, kept or only told of, not lost.
    pub fn neutral(mut self) -> Self {
        self.neutral = true;
        self
    }

    /// What happens to them, in place of "Also deleted" or, for a neutral list, "What this changes".
    pub fn heading(mut self, heading: impl Into<SharedString>) -> Self {
        self.heading = Some(heading.into());
        self
    }
}

impl RenderOnce for ConsequenceList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if self.items.is_empty() {
            return div().into_any_element();
        }
        let t = tokens(window, cx);
        let quiet = t.color("muted-foreground");
        let id = if self.neutral { "changed" } else { "heading" };
        let heading = self
            .heading
            .unwrap_or_else(|| word(cx, &format!("consequenceList.{id}")));
        let (ink, edge, ground) = if self.neutral {
            (quiet, t.color("border"), None)
        } else {
            (
                t.color("critical-ink"),
                t.color_at("critical", 0.3),
                Some(t.color_at("critical", 0.04)),
            )
        };
        let rows = self.items.into_iter().enumerate().map(|(i, item)| {
            row()
                .items_start()
                .gap(px(10.0))
                .px(px(12.0))
                .py(px(8.0))
                .when(i > 0, |line| line.border_t_1().border_color(t.color("border")))
                .children(
                    item.icon
                        .map(|icon| div().flex_none().mt(px(2.0)).child(icon.size(px(16.0)).ink(quiet))),
                )
                .child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.0))
                        .child(div().line_height(px(20.0)).child(item.label))
                        .children(
                            item.detail
                                .map(|detail| div().text_role(&t, TextRole::Xs).text_color(quiet).child(detail)),
                        ),
                )
                .children(item.count.map(|count| {
                    div()
                        .flex_none()
                        .code_role(&t, TextRole::Body)
                        .line_height(px(20.0))
                        .child(locale_number(count as f64))
                }))
        });
        col()
            .gap(px(6.0))
            .child(
                div()
                    .text_role(&t, TextRole::Xs)
                    .weight(&t, Weight::Medium)
                    .text_color(ink)
                    .child(heading.clone()),
            )
            .child(
                col()
                    .id("consequences")
                    .role(Role::List)
                    .aria_label(heading)
                    .rounded(t.radius("control"))
                    .overflow_hidden()
                    .border_1()
                    .border_color(edge)
                    .when_some(ground, |list, ground| list.bg(ground))
                    .text_role(&t, TextRole::Body)
                    .children(rows),
            )
            .into_any_element()
    }
}
