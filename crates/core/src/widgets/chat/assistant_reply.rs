//! Assistant reply (sokkel-ui `AssistantReply`): the assistant's side of a turn in a
//! conversation with a model.

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, ElementId, SharedString, Window, div, prelude::*, px};

use super::reasoning::Reasoning;
use super::tool_calls::{any_failed, any_going, summary};
use super::trace::{breathing, trace};
use super::writing::{Hear, Press};
use super::{ConfirmCard, ConfirmLook, CopyButton, MarkdownInlineCode, MarkdownView, ToolCall, ToolCalls};
use crate::{
    Button, ControlSize, Icon, IconButton, Problem, TextExt, TextRole, Timeline, TimelineEvent, Tooltip, Weight, col,
    icons, phrase, row, tokens, word,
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

/// How a reply stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReplyLayout {
    /// The turn in one quiet card.
    #[default]
    Card,
    /// On a rail: Checked holds the tools, Found the answer, and Next the change held for approval.
    Steps,
}

/// Who speaks, the tools it called folded behind one line, the model's thinking behind another that
/// counts its words, the answer in Markdown, and a change it holds until a person answers; under it
/// Copy, Try again, what the reader thought of it, and the versions of an answer asked for more than
/// once.
///
/// The app holds all of it: where the answer and each call are, and what became of the change. The
/// answer is a model's, so its images are its alt text and address and nothing is fetched. While it
/// streams it ends in a caret and the actions wait; one with nothing to show yet says Thinking.
#[derive(IntoElement)]
pub struct AssistantReply {
    id: ElementId,
    layout: ReplyLayout,
    name: Option<SharedString>,
    mono_name: bool,
    mark: Option<Icon>,
    time: Option<SharedString>,
    time_title: Option<SharedString>,
    calls: Vec<ToolCall>,
    summary: Option<SharedString>,
    reasoning: SharedString,
    content: SharedString,
    stage: ReplyStage,
    thinking: Option<SharedString>,
    problem: Option<SharedString>,
    technical: Option<SharedString>,
    held: Option<ConfirmCard>,
    speak: Option<AnyElement>,
    retry: Option<Press>,
    retry_label: Option<SharedString>,
    feedback: Option<bool>,
    on_feedback: Option<Hear<Option<bool>>>,
    versions: Option<(usize, usize, Hear<usize>)>,
    actions: Vec<AnyElement>,
    facts: Option<SharedString>,
    children: Vec<AnyElement>,
}

impl AssistantReply {
    /// `content` is the answer so far, as Markdown.
    pub fn new(id: impl Into<ElementId>, content: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            layout: ReplyLayout::default(),
            name: None,
            mono_name: false,
            mark: None,
            time: None,
            time_title: None,
            calls: Vec::new(),
            summary: None,
            reasoning: SharedString::default(),
            content: content.into(),
            stage: ReplyStage::default(),
            thinking: None,
            problem: None,
            technical: None,
            held: None,
            speak: None,
            retry: None,
            retry_label: None,
            feedback: None,
            on_feedback: None,
            versions: None,
            actions: Vec::new(),
            facts: None,
            children: Vec::new(),
        }
    }

    pub fn layout(mut self, layout: ReplyLayout) -> Self {
        self.layout = layout;
        self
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

    /// The tools it called, folded behind one line that opens into them: open where one failed.
    pub fn calls(mut self, calls: impl IntoIterator<Item = ToolCall>) -> Self {
        self.calls = calls.into_iter().collect();
        self
    }

    /// The line over the calls, "Investigation complete · 3 tools"; without it one is made of how
    /// many are done or failed.
    pub fn summary(mut self, summary: impl Into<SharedString>) -> Self {
        self.summary = Some(summary.into());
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

    /// The raw message of what went wrong, folded away under Technical details.
    pub fn technical(mut self, message: impl Into<Option<SharedString>>) -> Self {
        self.technical = message.into();
        self
    }

    /// A change the answer holds until a person approves or denies it, shown once the answer is
    /// written. Try again waits while it does.
    pub fn held(mut self, change: impl Into<Option<ConfirmCard>>) -> Self {
        self.held = change.into();
        self
    }

    /// What has the answer read aloud, after Copy: the app's own button, such as the media crate's
    /// `SpeakButton`, since the app finds the voice and plays it. A reading that is already there
    /// is a player among the children.
    pub fn speak(mut self, button: impl IntoElement) -> Self {
        self.speak = Some(button.into_any_element());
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

    /// A quiet fact at the end of the line under the answer: "3 tools, 4.1s".
    pub fn facts(mut self, facts: impl Into<SharedString>) -> Self {
        self.facts = Some(facts.into());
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

    /// The line of what can be done with the answer.
    fn foot(&mut self, waits: bool, window: &mut Window, cx: &mut App) -> gpui::Div {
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
                .disabled(waits)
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
            .text_color(t.color("muted-foreground"))
            .children(versions)
            .child(copy)
            .children(self.speak.take())
            .children(retry)
            .children(judge.into_iter().flatten())
            .children(std::mem::take(&mut self.actions))
            .children(self.facts.take().map(|facts| {
                div()
                    .ml_auto()
                    .text_role(&t, TextRole::Xs)
                    .tabular()
                    .text_color(t.color("faint"))
                    .child(facts)
            }))
    }

    fn retry_words(&self, cx: &App) -> SharedString {
        self.retry_label
            .clone()
            .unwrap_or_else(|| word(cx, "assistantReply.tryAgain"))
    }

    /// The calls, and the state they are in with its icon.
    fn tools(&mut self, cx: &App) -> Option<(ToolCalls, &'static str, Icon)> {
        if self.calls.is_empty() {
            return None;
        }
        let calls = std::mem::take(&mut self.calls);
        let (tone, icon) = match (any_failed(&calls), any_going(&calls)) {
            (true, _) => ("failed", icons::CIRCLE_ALERT),
            (_, true) => ("running", icons::LOADER_CIRCLE),
            _ => ("succeeded", icons::CIRCLE_CHECK),
        };
        let line = self.summary.take().unwrap_or_else(|| summary(&calls, cx));
        Some((ToolCalls::new("calls", calls).summary(line), tone, icon))
    }

    /// The thinking, the answer and what became of it, one under another.
    fn answer(&mut self, called: bool, cx: &mut App, t: &crate::Tokens) -> Vec<AnyElement> {
        let quiet = t.color("muted-foreground");
        let streaming = self.stage == ReplyStage::Streaming;
        let written = !self.content.is_empty();
        let thought = !self.reasoning.is_empty();
        let mut parts: Vec<AnyElement> = Vec::new();
        if streaming && !written && !thought && !called && self.children.is_empty() {
            let said = self
                .thinking
                .take()
                .unwrap_or_else(|| word(cx, "assistantReply.thinking"));
            let line = trace(None, breathing("waiting", said))
                .text_role(t, TextRole::Sm)
                .text_color(quiet);
            parts.push(line.into_any_element());
        }
        if thought {
            let thinking = Reasoning::new(self.reasoning.clone(), streaming && !written, "assistantReply");
            parts.push(thinking.into_any_element());
        }
        if written {
            let code = match self.layout {
                ReplyLayout::Card => MarkdownInlineCode::Wash,
                ReplyLayout::Steps => MarkdownInlineCode::Plain,
            };
            let answer = MarkdownView::new("answer", self.content.clone())
                .inline_code(code)
                .streaming(streaming, streaming)
                .images(false);
            parts.push(answer.into_any_element());
        }
        parts.append(&mut self.children);
        if self.stage == ReplyStage::Stopped {
            let mark = icons::SQUARE.size(px(16.0)).into_any_element();
            let line = trace(Some(mark), word(cx, "assistantReply.stopped"))
                .text_role(t, TextRole::Sm)
                .text_color(quiet);
            parts.push(line.into_any_element());
        }
        if self.stage == ReplyStage::Failed {
            let mut problem = Problem::new("problem", word(cx, "assistantReply.failed"));
            if let Some(why) = self.problem.take() {
                problem = problem.detail(why);
            }
            if let Some(message) = self.technical.take() {
                problem = problem.technical(message);
            }
            if let Some(retry) = self.retry.clone() {
                problem = problem.action(
                    Button::new("retry", self.retry_words(cx))
                        .outline()
                        .size(ControlSize::Sm)
                        .icon(icons::ROTATE_CCW)
                        .on_click(move |event, window, cx| retry(event, window, cx)),
                );
            }
            parts.push(problem.into_any_element());
        }
        parts
    }

    fn drawn(mut self, window: &mut Window, cx: &mut App) -> AnyElement {
        let (id, t) = (self.id.clone(), tokens(window, cx));
        let head = self.head(window, cx);
        let over = matches!(self.stage, ReplyStage::Done | ReplyStage::Stopped);
        let held = self.held.take().filter(|_| over);
        let waits = held.as_ref().is_some_and(ConfirmCard::waits);
        let foot = over.then(|| self.foot(waits, window, cx));
        let tools = self.tools(cx);
        let answer = self.answer(tools.is_some(), cx, &t);
        match self.layout {
            ReplyLayout::Card => {
                let held = held.map(|held| held.look(ConfirmLook::Section).details());
                let body = col()
                    .min_w_0()
                    .gap(px(16.0))
                    .px(px(16.0))
                    .children(tools.map(|(tools, ..)| tools))
                    .children(answer)
                    .children(held);
                col()
                    .id(id)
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
                    .children(foot.map(|foot| {
                        foot.border_t_1()
                            .border_color(t.color("border"))
                            .bg(t.color("panel-ground"))
                            .p(px(16.0))
                    }))
                    .into_any_element()
            }
            ReplyLayout::Steps => {
                let title = |words: &str, cx: &App| div().weight(&t, Weight::Medium).child(word(cx, words));
                let step = || col().min_w_0().gap(px(12.0));
                // its first button's words stand under the text over them
                let mut foot = foot.map(|foot| foot.ml(px(-10.0)));
                let mut events = Vec::new();
                if let Some((tools, tone, icon)) = tools {
                    let checked = TimelineEvent::new("checked", title("assistantReply.checked", cx));
                    let turning = tone == "running";
                    events.push(checked.tone(tone).icon(icon).turning(turning).content(tools));
                }
                let failed = self.stage == ReplyStage::Failed;
                let (tone, icon) = match failed {
                    true => ("failed", icons::CIRCLE_ALERT),
                    false => ("neutral", icons::SEARCH),
                };
                let under = if held.is_none() { foot.take() } else { None };
                let found = TimelineEvent::new("found", title("assistantReply.found", cx));
                let answer = step().children(answer).children(under);
                events.push(found.tone(tone).icon(icon).content(answer));
                if let Some(held) = held {
                    let next = TimelineEvent::new("next", title("assistantReply.nextStep", cx));
                    let change = step().child(held.look(ConfirmLook::Card).details()).children(foot);
                    let tone = if waits { "waiting" } else { "neutral" };
                    events.push(next.tone(tone).icon(icons::SHIELD_ALERT).content(change));
                }
                col()
                    .id(id)
                    .w_full()
                    .min_w_0()
                    .gap(px(16.0))
                    .text_role(&t, TextRole::Sm)
                    .child(head)
                    .child(Timeline::new("steps", events))
                    .into_any_element()
            }
        }
    }
}
