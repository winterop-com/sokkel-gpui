//! Answer column (sokkel-ui `AnswerColumn`): the answer of one model to a prompt that goes to several models, as a
//! column beside the others.

use std::rc::Rc;

use gpui::{App, ClickEvent, ElementId, SharedString, Window, div, prelude::*, px};

use super::reasoning::Reasoning;
use super::trace::breathing;
use super::writing::Press;
use super::{CopyButton, MarkdownInlineCode, MarkdownView, UsageLine};
use crate::{Chip, Icon, IconButton, PaneHeader, Problem, TextExt, TextRole, col, icons, scroll_area, tokens, word};

/// The state of a model's answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnswerStage {
    /// The model has the prompt, and has not written anything yet.
    #[default]
    Waiting,
    Streaming,
    Done,
    /// Stopped before the end. The written text stays.
    Stopped,
    Failed,
}

impl AnswerStage {
    /// Whether the answer is waiting or in progress.
    pub fn going(self) -> bool {
        matches!(self, Self::Waiting | Self::Streaming)
    }

    /// Its message, and the run state whose colors its chip wears.
    fn chip(self) -> (&'static str, &'static str) {
        match self {
            Self::Waiting => ("answerColumn.waiting", "queued"),
            Self::Streaming => ("answerColumn.streaming", "running"),
            Self::Done => ("answerColumn.done", "succeeded"),
            Self::Stopped => ("answerColumn.stopped", "cancelled"),
            Self::Failed => ("answerColumn.failed", "failed"),
        }
    }
}

/// One model's answer as a column. From the top, it shows:
///
/// - the model in the code face, above a short fact
/// - the state of the answer, as a chip
/// - the model's thinking
/// - the answer in Markdown
/// - the cost, fixed at the bottom
///
/// The column fills the height of its box, and the answer scrolls inside it.
///
/// The answer is model output, so its images show as their alt text and address, and nothing is fetched.
#[derive(IntoElement)]
pub struct AnswerColumn {
    id: ElementId,
    model: SharedString,
    detail: Option<SharedString>,
    stage: AnswerStage,
    content: SharedString,
    reasoning: SharedString,
    usage: Option<UsageLine>,
    problem: Option<SharedString>,
    stop: Option<Press>,
    retry: Option<Press>,
    remove: Option<Press>,
}

impl AnswerColumn {
    /// `content` is the answer up to now, as Markdown.
    pub fn new(
        id: impl Into<ElementId>,
        model: impl Into<SharedString>,
        stage: AnswerStage,
        content: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            model: model.into(),
            detail: None,
            stage,
            content: content.into(),
            reasoning: SharedString::default(),
            usage: None,
            problem: None,
            stop: None,
            retry: None,
            remove: None,
        }
    }

    /// A short fact below the model: its rounding and size.
    pub fn detail(mut self, detail: impl Into<Option<SharedString>>) -> Self {
        self.detail = detail.into();
        self
    }

    /// The model's thinking before the answer, as Markdown. It is open while the model writes it, and folds after that.
    pub fn reasoning(mut self, text: impl Into<SharedString>) -> Self {
        self.reasoning = text.into();
        self
    }

    pub fn usage(mut self, usage: impl Into<Option<UsageLine>>) -> Self {
        self.usage = usage.into();
        self
    }

    /// Why the answer failed, in a sentence.
    pub fn problem(mut self, why: impl Into<Option<SharedString>>) -> Self {
        self.problem = why.into();
        self
    }

    /// Adds Stop while the answer is waiting or in progress.
    pub fn on_stop(mut self, stop: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.stop = Some(Rc::new(stop));
        self
    }

    /// Adds Run again after the answer ends.
    pub fn on_retry(mut self, retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.retry = Some(Rc::new(retry));
        self
    }

    /// Adds Remove, which removes the column.
    pub fn on_remove(mut self, remove: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.remove = Some(Rc::new(remove));
        self
    }
}

impl RenderOnce for AnswerColumn {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        window.with_id(self.id.clone(), |window| self.drawn(window, cx))
    }
}

impl AnswerColumn {
    fn drawn(self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let going = self.stage.going();
        let written = !self.content.is_empty();
        let thought = !self.reasoning.is_empty();
        let (said, status) = self.stage.chip();
        let act = |id: &'static str, icon: Icon, label: &str, press: Option<Press>| {
            press.map(|press| {
                IconButton::new(id, icon, word(cx, label)).on_click(move |event, window, cx| press(event, window, cx))
            })
        };
        let copy = written.then(|| {
            CopyButton::new("copy", self.content.clone())
                .words(word(cx, "answerColumn.copy"), word(cx, "answerColumn.copied"))
        });
        let buttons = [
            act("stop", icons::SQUARE, "answerColumn.stop", self.stop.filter(|_| going)),
            act(
                "again",
                icons::ROTATE_CCW,
                "answerColumn.again",
                self.retry.filter(|_| !going),
            ),
            act("remove", icons::X, "answerColumn.remove", self.remove),
        ];
        let mut head = PaneHeader::new()
            .panel()
            .title_element(div().font_family(t.mono(600.0)).truncate().child(self.model))
            .action(Chip::status("state", status, cx).label(word(cx, said)));
        if let Some(detail) = self.detail {
            head = head.description(detail);
        }
        if let Some(copy) = copy {
            head = head.action(copy);
        }
        for button in buttons.into_iter().flatten() {
            head = head.action(button);
        }
        let first = (self.stage == AnswerStage::Waiting && !written && !thought).then(|| {
            div()
                .text_role(&t, TextRole::Sm)
                .text_color(t.color("muted-foreground"))
                .child(breathing("first", word(cx, "answerColumn.first")))
        });
        let failed = (self.stage == AnswerStage::Failed).then(|| {
            let problem = Problem::new("problem", word(cx, "answerColumn.failedTitle"));
            match self.problem {
                Some(why) => problem.detail(why),
                None => problem,
            }
        });
        let streaming = self.stage == AnswerStage::Streaming;
        let body = scroll_area("answer", window, cx, |area| {
            area.child(
                col()
                    .flex_none()
                    .w_full()
                    .min_w_0()
                    .gap(px(12.0))
                    .p(t.density("panel-pad"))
                    .when(thought, |body| {
                        body.child(Reasoning::new(self.reasoning, going && !written, "answerColumn"))
                    })
                    .children(first)
                    .when(written, |body| {
                        body.child(
                            MarkdownView::new("text", self.content)
                                .streaming(streaming, true)
                                .inline_code(MarkdownInlineCode::Wash)
                                .images(false),
                        )
                    })
                    .children(failed),
            )
        });
        let usage = self.usage.map(|usage| {
            div()
                .flex_none()
                .border_t_1()
                .border_color(t.color("border"))
                .px(t.density("panel-pad"))
                .py(px(10.0))
                .child(usage.live(going))
        });
        col()
            .id("column")
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .rounded(t.radius("surface"))
            .border_1()
            .border_color(t.color("border-strong"))
            .bg(t.color("card"))
            .child(head)
            .child(body.flex_1())
            .children(usage)
    }
}
