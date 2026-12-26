//! Page state (sokkel-design `parts/page-state`): the different results of a read. The app draws one in place of the
//! content that the read did not give.

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::prose::plain;
use crate::{
    Button, ControlSize, PaintExt, TextExt, TextRole, col, icons, prose, row, spinner, spoken, tokens,
    widgets::button::Click, word,
};

/// The result of a failed read: an HTTP status, or no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadOutcome {
    Status(u16),
    Unreachable,
}

enum Read {
    Loading,
    /// What is drawn of the diagnostic, and what is said of it.
    Failed(AnyElement, SharedString),
    Empty(AnyElement),
}

#[derive(IntoElement)]
pub struct PageState {
    id: ElementId,
    read: Read,
    outcome: Option<ReadOutcome>,
    problems: Vec<SharedString>,
    retry: Option<Click>,
    warning: bool,
    level: Option<usize>,
    frame: Frame,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Frame {
    Box,
    None,
    Line,
}

/// The heading for a failed read. A 404 is a missing thing, and no answer is not a refusal. If the server refuses
/// secondary data, the heading is about a part of the page.
pub fn page_state_heading(outcome: Option<ReadOutcome>, warning: bool, cx: &App) -> SharedString {
    word(
        cx,
        match outcome {
            Some(ReadOutcome::Unreachable) => "pageState.unreachable",
            Some(ReadOutcome::Status(404)) => "pageState.missing",
            _ if warning => "pageState.partRefused",
            _ => "pageState.refused",
        },
    )
}

impl PageState {
    fn new(id: impl Into<ElementId>, read: Read) -> Self {
        Self {
            id: id.into(),
            read,
            outcome: None,
            problems: Vec::new(),
            retry: None,
            warning: false,
            level: None,
            frame: Frame::Box,
        }
    }

    pub fn loading(id: impl Into<ElementId>) -> Self {
        Self::new(id, Read::Loading)
    }

    /// The read failed. `diagnostic` is the text of the server, or a sentence of the app in its place. Its parts
    /// between backticks show as code.
    pub fn failed(id: impl Into<ElementId>, diagnostic: impl Into<SharedString>) -> Self {
        let words = diagnostic.into();
        let said = plain(&words).into();
        Self::new(id, Read::Failed(prose(words).into_any_element(), said))
    }

    /// The read gave no data. This one line tells it.
    pub fn empty(id: impl Into<ElementId>, message: impl Into<SharedString>) -> Self {
        Self::new(id, Read::Empty(prose(message).into_any_element()))
    }

    /// The answer of the server, which sets the heading.
    pub fn outcome(mut self, outcome: impl Into<Option<ReadOutcome>>) -> Self {
        self.outcome = outcome.into();
        self
    }

    /// Each failure in the refusal, as a list below the diagnostic.
    pub fn problems(mut self, problems: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.problems.extend(problems.into_iter().map(Into::into));
        self
    }

    /// Reads again, from a button below the diagnostic.
    pub fn on_retry(mut self, retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.retry = Some(Rc::new(retry));
        self
    }

    /// The page works without this secondary data, so the state is a warning and not a failure of the page.
    pub fn warning(mut self) -> Self {
        self.warning = true;
        self
    }

    /// The level of the heading for a screen reader. Use 1 if the state replaces a full page, and 2 for a part below
    /// the page's own heading.
    pub fn heading_level(mut self, level: usize) -> Self {
        self.level = Some(level);
        self
    }

    /// Removes the box, for a state that is already in a panel.
    pub fn unframed(mut self) -> Self {
        self.frame = Frame::None;
        self
    }

    /// Removes the box and the padding. The state is a muted line in place of the rows of a section, below a heading
    /// that is already there.
    pub fn line(mut self) -> Self {
        self.frame = Frame::Line;
        self
    }
}

impl RenderOnce for PageState {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("page-state.base.{state}.{piece}"));
        let state = match (&self.read, self.warning) {
            (Read::Loading, _) => "loading",
            (Read::Failed(..), false) => "failed",
            (Read::Failed(..), true) => "failed+warning",
            (Read::Empty(_), _) => "empty",
        };
        let frame = row()
            .id(self.id)
            .flex_none()
            .items_start()
            .gap(px(12.0))
            .text_role(&t, TextRole::Body)
            .map(|f| {
                if self.frame == Frame::Box {
                    return f
                        .px(px(16.0))
                        .py(px(24.0))
                        .border_1()
                        .corner(&t, "surface")
                        .paint(paint(state, "frame"));
                }
                f.when(self.frame == Frame::None, |f| f.px(t.density("panel-pad")).py(px(12.0)))
                    .when_some(paint(state, "frame").ink, |f, ink| f.text_color(ink))
            });
        let (diagnostic, said, warning) = match self.read {
            Read::Loading => {
                let ink = paint("loading", "spinner").ink;
                return frame
                    .role(Role::Status)
                    .items_center()
                    .child(
                        div()
                            .when_some(ink, |s, ink| s.text_color(ink))
                            .child(spinner("turn", px(16.0))),
                    )
                    .child(spoken("loading", word(cx, "pageState.loading")).around(word(cx, "pageState.loading")));
            }
            Read::Empty(message) => return frame.child(message),
            Read::Failed(diagnostic, said) => (diagnostic, said, self.warning),
        };
        let heading = page_state_heading(self.outcome, warning, cx);
        let said = format!("{heading}. {said}");
        let icon = if warning {
            icons::TRIANGLE_ALERT
        } else {
            icons::CIRCLE_ALERT
        };
        let quiet = |key: &str| div().text_role(&t, TextRole::Help).paint(paint("failed", key));
        let problems = self.problems.into_iter().map(|problem| {
            row()
                .items_start()
                .child(
                    row()
                        .w(px(16.0))
                        .h(px(t.role(TextRole::Help).line_height))
                        .flex_none()
                        .child(crate::dot(
                            px(4.0),
                            paint("failed", "problems").ink.unwrap_or(t.color("faint")),
                        )),
                )
                .child(prose(problem))
        });
        frame
            .role(if warning { Role::Status } else { Role::Alert })
            .child(spoken("said", said).urgent(!warning))
            .child(
                div()
                    .pt(px(3.0))
                    .child(icon.size(px(16.0)).ink(paint(state, "mark").ink)),
            )
            .child(
                col()
                    .min_w_0()
                    .items_start()
                    .gap(px(12.0))
                    .child(
                        col()
                            .min_w_0()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .id("heading")
                                    .when_some(self.level, |h, level| h.role(Role::Heading).aria_level(level))
                                    .aria_label(heading.clone())
                                    .text_role(&t, TextRole::Action)
                                    .paint(paint("failed", "heading"))
                                    .child(heading),
                            )
                            .child(quiet("diagnostic").child(diagnostic))
                            .children((problems.len() > 0).then(|| quiet("problems").children(problems))),
                    )
                    .children(self.retry.map(|retry| {
                        Button::new("retry", word(cx, "pageState.retry"))
                            .outline()
                            .size(ControlSize::Sm)
                            .icon(icons::ROTATE_CW)
                            .on_click(move |event, window, cx| retry(event, window, cx))
                    })),
            )
    }
}
