//! The strip at the top of a pane (after sokkel-ui's `PaneHeader`, which has no spec). It has a title, controls before
//! it and actions at its end, with a line below it.

use gpui::{AnyElement, App, Role, SharedString, Window, div, prelude::*, px};

use crate::{TextExt, TextRole, Weight, col, row, tokens};

#[derive(IntoElement, Default)]
pub struct PaneHeader {
    title: Option<AnyElement>,
    name: Option<SharedString>,
    meta: Option<SharedString>,
    chip: Option<AnyElement>,
    description: Option<SharedString>,
    code: Option<SharedString>,
    start: Vec<AnyElement>,
    actions: Vec<AnyElement>,
    lines: Vec<AnyElement>,
    panel: bool,
    large: bool,
    flush: bool,
}

impl PaneHeader {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        let title = title.into();
        self.name = Some(title.clone());
        self.title = Some(title.into_any_element());
        self
    }

    /// A title of the app's own, such as a name that the user edits in its place.
    pub fn title_element(mut self, title: impl IntoElement) -> Self {
        self.title = Some(title.into_any_element());
        self
    }

    /// A count or a short fact beside the title.
    pub fn meta(mut self, meta: impl Into<Option<SharedString>>) -> Self {
        self.meta = meta.into();
        self
    }

    /// A chip beside the title, such as the state of the pane's run.
    pub fn chip(mut self, chip: impl Into<Option<AnyElement>>) -> Self {
        self.chip = chip.into();
        self
    }

    /// A sentence below the title: what the pane contains.
    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    /// A code above the title.
    pub fn code(mut self, code: impl Into<SharedString>) -> Self {
        self.code = Some(code.into());
        self
    }

    /// A control before the title, such as a back button.
    pub fn start(mut self, control: impl IntoElement) -> Self {
        self.start.push(control.into_any_element());
        self
    }

    /// A control at the end.
    pub fn action(mut self, control: impl IntoElement) -> Self {
        self.actions.push(control.into_any_element());
        self
    }

    /// The head of a section in a box, on the background of the section heads.
    pub fn panel(mut self) -> Self {
        self.panel = true;
        self
    }

    /// The head of one thing's detail: a larger title that wraps.
    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }

    /// Removes the padding at the sides, so that the header aligns with the edge of the page.
    pub fn flush(mut self) -> Self {
        self.flush = true;
        self
    }
}

impl ParentElement for PaneHeader {
    /// What stands on a line under the title, such as chips.
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.lines.extend(elements);
    }
}

impl RenderOnce for PaneHeader {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let quiet = t.color("muted-foreground");
        let role = match (self.large, self.panel) {
            (true, _) => TextRole::DetailTitle,
            (_, true) => TextRole::Head,
            _ => TextRole::SectionTitle,
        };
        let (rule, ground) = if self.panel {
            (t.color("section-head-line"), Some(t.color("section-head-ground")))
        } else {
            (t.color("border"), None)
        };
        let (large, described) = (self.large, self.description.is_some());
        let titled = self.title.is_some() || self.code.is_some() || !self.lines.is_empty();
        let name = self.name;
        let title = self.title.map(|title| {
            let title = div()
                .id("title")
                .role(Role::Heading)
                .aria_level(2)
                .when_some(name, |title, name| title.aria_label(name))
                .min_w_0()
                .text_role(&t, role)
                .text_color(t.color("section-head-ink"))
                .when(!large, |title| title.truncate())
                .child(title);
            // a meta too long to stand beside the title goes under it, cut short where wider still
            row()
                .min_w_0()
                .flex_wrap()
                .gap_x(px(8.0))
                .child(title.max_w_full())
                .children(self.meta.map(|meta| {
                    div()
                        .min_w_0()
                        .max_w_full()
                        .truncate()
                        .text_role(&t, TextRole::Help)
                        .tabular()
                        .text_color(quiet)
                        .child(meta)
                }))
                .children(self.chip)
        });
        let words = titled.then(|| {
            col()
                .flex_1()
                .min_w_0()
                .when(large, |words| words.gap(px(8.0)))
                .children(self.code.map(|code| {
                    div()
                        .truncate()
                        .code_role(&t, TextRole::Xs)
                        .text_color(quiet)
                        .child(code)
                }))
                .children(title)
                .children(self.description.map(|words| {
                    div()
                        .text_role(&t, TextRole::Help)
                        .weight(&t, Weight::Regular)
                        .text_color(quiet)
                        .child(words)
                }))
                .when(!self.lines.is_empty(), |words| {
                    words.child(row().flex_wrap().gap(px(6.0)).children(self.lines))
                })
        });
        let start = self.start;
        row()
            .id("pane-header")
            .role(Role::Header)
            .flex_none()
            .flex_wrap()
            .w_full()
            .min_h(t.density("panel-head"))
            .gap(px(8.0))
            .border_b_1()
            .border_color(rule)
            .when_some(ground, |head, ground| head.bg(ground))
            .when(!self.flush, |head| {
                head.px(if large { px(16.0) } else { t.density("panel-pad") })
            })
            .when(large, |head| head.items_start().py(px(12.0)))
            .when(!large, |head| {
                if described {
                    head.items_start().py(px(8.0))
                } else {
                    // a small button leaves the head as tall as it is, and one under the title clear of the rule
                    head.py(px(3.5))
                }
            })
            .when(!start.is_empty() || words.is_some(), |head| {
                head.child(
                    row()
                        // tools alone keep their width, and the actions go under them
                        .map(|lead| match words.is_some() {
                            true => lead.flex_1().flex_basis(px(160.0)).min_w_0(),
                            false => lead.flex_none(),
                        })
                        .gap(px(8.0))
                        .when(large || described, |lead| lead.items_start())
                        .when(!start.is_empty(), |lead| {
                            lead.child(row().flex_none().gap(px(2.0)).children(start))
                        })
                        .children(words),
                )
            })
            .when(!self.actions.is_empty(), |head| {
                head.child(
                    row()
                        .flex_none()
                        .flex_wrap()
                        .max_w_full()
                        .ml_auto()
                        .justify_end()
                        .gap(px(4.0))
                        .children(self.actions),
                )
            })
    }
}
