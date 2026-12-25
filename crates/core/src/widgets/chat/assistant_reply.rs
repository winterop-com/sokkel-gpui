//! Assistant reply (sokkel-ui `AssistantReply`, its card): the assistant's side of a turn in a
//! conversation with a model.

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, ElementId, SharedString, Window, div, prelude::*, px};

use super::reasoning::{Reasoning, breathing, trace};
use super::writing::{Hear, Press};
use super::{CopyButton, MarkdownInlineCode, MarkdownView};
use crate::{
    Button, ControlSize, Icon, IconButton, Problem, TextExt, TextRole, Tooltip, Weight, col, icons, phrase, row,
    tokens, word,
};

/// Where an answer is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReplyStage {
    #[default]
    Done,
    /// Still being written.
    Streaming,
    /// Stopped by the person, what was written kept.
    Stopped,
    Failed,
}

/// Who speaks, the model's thinking folded behind a line that counts its words, and the answer in
/// Markdown; under it Copy, Try again, what the reader thought of it, and the versions of an answer
/// asked for more than once.
///
/// The answer is a model's, so its images are its alt text and address and nothing is fetched.
/// While it streams it ends in a caret and the actions wait; one with nothing to show yet says
/// Thinking.
#[derive(IntoElement)]
pub struct AssistantReply {
    id: ElementId,
    name: Option<SharedString>,
    mono_name: bool,
    mark: Option<Icon>,
    time: Option<SharedString>,
    time_title: Option<SharedString>,
    reasoning: SharedString,
    content: SharedString,
    stage: ReplyStage,
    thinking: Option<SharedString>,
    problem: Option<SharedString>,
    retry: Option<Press>,
    retry_label: Option<SharedString>,
    feedback: Option<bool>,
    on_feedback: Option<Hear<Option<bool>>>,
    versions: Option<(usize, usize, Hear<usize>)>,
    actions: Vec<AnyElement>,
    children: Vec<AnyElement>,
}

impl AssistantReply {
    /// `content` is the answer so far, as Markdown.
    pub fn new(id: impl Into<ElementId>, content: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: None,
            mono_name: false,
            mark: None,
            time: None,
            time_title: None,
            reasoning: SharedString::default(),
            content: content.into(),
            stage: ReplyStage::default(),
            thinking: None,
            problem: None,
            retry: None,
            retry_label: None,
            feedback: None,
            on_feedback: None,
            versions: None,
            actions: Vec::new(),
            children: Vec::new(),
        }
    }

    /// Who speaks; "Assistant" without it.
    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// The name in the code face, for a model called by its id.
    pub fn mono_name(mut self) -> Self {
        self.mono_name = true;
        self
    }

    /// The assistant's mark, in a square before the name.
    pub fn mark(mut self, mark: Icon) -> Self {
        self.mark = Some(mark);
        self
    }

    /// When it came, as the conversation shows it.
    pub fn time(mut self, time: impl Into<SharedString>) -> Self {
        self.time = Some(time.into());
        self
    }

    /// The full date and time, when the time is pointed at.
    pub fn time_title(mut self, words: impl Into<SharedString>) -> Self {
        self.time_title = Some(words.into());
        self
    }

    /// The model's thinking before the answer, as Markdown: open while it is written, folded after.
    pub fn reasoning(mut self, text: impl Into<SharedString>) -> Self {
        self.reasoning = text.into();
        self
    }

    pub fn stage(mut self, stage: ReplyStage) -> Self {
        self.stage = stage;
        self
    }

    /// What is said before anything has come, such as "Reading the prompt"; "Thinking" without it.
    pub fn thinking(mut self, words: impl Into<SharedString>) -> Self {
        self.thinking = Some(words.into());
        self
    }

    /// Why it failed, in a sentence.
    pub fn problem(mut self, why: impl Into<Option<SharedString>>) -> Self {
        self.problem = why.into();
        self
    }

    /// Offers Try again, under the answer and where it failed.
    pub fn on_retry(mut self, retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.retry = Some(Rc::new(retry));
        self
    }

    /// What Try again is called, such as "Regenerate".
    pub fn retry_label(mut self, label: impl Into<SharedString>) -> Self {
        self.retry_label = Some(label.into());
        self
    }

    /// What the reader thought of it, `true` for good, and what hears it change; pressing the one
    /// given takes it back.
    pub fn feedback(
        mut self,
        good: Option<bool>,
        change: impl Fn(&Option<bool>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.feedback = good;
        self.on_feedback = Some(Rc::new(change));
        self
    }

    /// The version shown, counted from 0, of how many there are, and what hears another asked for.
    pub fn versions(mut self, at: usize, of: usize, change: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.versions = Some((at, of, Rc::new(change)));
        self
    }

    /// One more button under the answer, after the reader's judgment.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

impl ParentElement for AssistantReply {
    /// What stands under the answer, such as its [`crate::UsageLine`].
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for AssistantReply {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        window.with_id(self.id.clone(), |window| self.drawn(window, cx))
    }
}

impl AssistantReply {
    fn head(&mut self, window: &mut Window, cx: &mut App) -> gpui::Div {
        let t = tokens(window, cx);
        let quiet = t.color("muted-foreground");
        let mark = self.mark.take().map(|mark| {
            row()
                .flex_none()
                .justify_center()
                .size(px(32.0))
                .rounded(t.radius("control"))
                .border_1()
                .border_color(t.color("border"))
                .bg(t.color("muted"))
                .child(mark.size(px(16.0)).ink(quiet))
        });
        let time = self.time.take().map(|time| {
            let time = div()
                .id("time")
                .flex_none()
                .text_role(&t, TextRole::Xs)
                .tabular()
                .text_color(quiet)
                .child(time);
            match self.time_title.take() {
                Some(title) => Tooltip::new(title)
                    .on("time", false, time, window, cx)
                    .into_any_element(),
                None => time.into_any_element(),
            }
        });
        let name = self.name.take().unwrap_or_else(|| word(cx, "assistantReply.name"));
        row()
            .min_w_0()
            .gap(px(8.0))
            .children(mark)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_role(&t, TextRole::Sm)
                    .weight(&t, Weight::Medium)
                    .when(self.mono_name, |el| el.font_family(t.mono(500.0)))
                    .child(name),
            )
            .children(time)
    }

    fn foot(&mut self, window: &mut Window, cx: &mut App) -> gpui::Div {
        let t = tokens(window, cx);
        let versions = self.versions.take().map(|(at, of, change)| {
            let step = |id: &'static str, icon: Icon, label: &str, to: Option<usize>| {
                let change = change.clone();
                IconButton::new(id, icon, word(cx, label))
                    .size(ControlSize::Md)
                    .disabled(to.is_none())
                    .on_click(move |_, window, cx| {
                        if let Some(to) = to {
                            change(&to, window, cx);
                        }
                    })
            };
            let next = (at + 1 < of).then_some(at + 1);
            let place = [("at", (at + 1).into()), ("of", of.into())];
            row()
                .gap(px(4.0))
                .child(step(
                    "previous",
                    icons::CHEVRON_LEFT,
                    "assistantReply.previous",
                    at.checked_sub(1),
                ))
                .child(
                    div()
                        .text_role(&t, TextRole::Sm)
                        .tabular()
                        .child(phrase(cx, "assistantReply.version", &place)),
                )
                .child(step("next", icons::CHEVRON_RIGHT, "assistantReply.next", next))
        });
        let copy = CopyButton::new("copy", self.content.clone())
            .words(word(cx, "assistantReply.copy"), word(cx, "assistantReply.copied"))
            .labeled(icons::COPY)
            .size(ControlSize::Md);
        let retry = self.retry.clone().map(|retry| {
            Button::new("retry", self.retry_words(cx))
                .ghost()
                .icon(icons::ROTATE_CCW)
                .on_click(move |event, window, cx| retry(event, window, cx))
        });
        let judge = self.on_feedback.take().map(|change| {
            let given = self.feedback;
            let thumb = |id: &'static str, icon: Icon, label: &str, good: bool| {
                let change = change.clone();
                let next = (given != Some(good)).then_some(good);
                IconButton::new(id, icon, word(cx, label))
                    .size(ControlSize::Md)
                    .pressed(given == Some(good))
                    .on_click(move |_, window, cx| change(&next, window, cx))
            };
            [
                thumb("good", icons::THUMBS_UP, "assistantReply.good", true),
                thumb("bad", icons::THUMBS_DOWN, "assistantReply.bad", false),
            ]
        });
        row()
            .flex_wrap()
            .gap(px(8.0))
            .border_t_1()
            .border_color(t.color("border"))
            .bg(t.color("panel-ground"))
            .p(px(16.0))
            .text_color(t.color("muted-foreground"))
            .children(versions)
            .child(copy)
            .children(retry)
            .children(judge.into_iter().flatten())
            .children(std::mem::take(&mut self.actions))
    }

    fn retry_words(&self, cx: &App) -> SharedString {
        self.retry_label
            .clone()
            .unwrap_or_else(|| word(cx, "assistantReply.tryAgain"))
    }

    fn drawn(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let quiet = t.color("muted-foreground");
        let head = self.head(window, cx);
        let streaming = self.stage == ReplyStage::Streaming;
        let failed = self.stage == ReplyStage::Failed;
        let foot = (!streaming && !failed).then(|| self.foot(window, cx));

        let written = !self.content.is_empty();
        let thought = !self.reasoning.is_empty();
        let waiting = (streaming && !written && !thought).then(|| {
            let said = self
                .thinking
                .take()
                .unwrap_or_else(|| word(cx, "assistantReply.thinking"));
            trace(None, breathing("waiting", said))
                .text_role(&t, TextRole::Sm)
                .text_color(quiet)
        });
        let answer = written.then(|| {
            MarkdownView::new("answer", self.content.clone())
                .inline_code(MarkdownInlineCode::Wash)
                .streaming(streaming, streaming)
                .images(false)
        });
        let stopped = (self.stage == ReplyStage::Stopped).then(|| {
            trace(Some(icons::SQUARE), word(cx, "assistantReply.stopped"))
                .text_role(&t, TextRole::Sm)
                .text_color(quiet)
        });
        let problem = failed.then(|| {
            let mut problem = Problem::new("problem", word(cx, "assistantReply.failed"));
            if let Some(why) = self.problem.take() {
                problem = problem.detail(why);
            }
            match self.retry.clone() {
                Some(retry) => problem.action(
                    Button::new("retry", self.retry_words(cx))
                        .outline()
                        .size(ControlSize::Sm)
                        .icon(icons::ROTATE_CCW)
                        .on_click(move |event, window, cx| retry(event, window, cx)),
                ),
                None => problem,
            }
        });
        let body = col()
            .min_w_0()
            .gap(px(16.0))
            .px(px(16.0))
            .children(waiting)
            .when(thought, |body| {
                body.child(Reasoning::new(self.reasoning, streaming && !written, "assistantReply"))
            })
            .children(answer)
            .children(self.children)
            .children(stopped)
            .children(problem);
        col()
            .id("reply")
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .gap(px(16.0))
            .pt(px(16.0))
            .when(foot.is_none(), |card| card.pb(px(16.0)))
            .rounded(t.radius("surface"))
            .border_1()
            .border_color(t.color("border-strong"))
            .bg(t.color("card"))
            .text_role(&t, TextRole::Sm)
            .child(head.px(px(16.0)))
            .child(body)
            .children(foot)
    }
}
