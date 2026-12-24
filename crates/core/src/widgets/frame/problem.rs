//! Problem (sokkel-design `parts/problem`): something that went wrong, said for a person, with the
//! raw message folded away and the actions that put it right.

use gpui::{AnyElement, App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::prose::plain;
use crate::{PaintExt, TextExt, TextRole, Unfoldable, col, icons, prose, row, spoken, tokens, word};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProblemTone {
    #[default]
    Error,
    Warning,
}

impl ProblemTone {
    fn icon(self) -> crate::Icon {
        match self {
            Self::Error => icons::CIRCLE_ALERT,
            Self::Warning => icons::TRIANGLE_ALERT,
        }
    }

    fn role(self) -> Role {
        match self {
            Self::Error => Role::Alert,
            Self::Warning => Role::Status,
        }
    }
}

#[derive(IntoElement)]
pub struct Problem {
    id: ElementId,
    title: SharedString,
    said: Option<SharedString>,
    detail: Option<AnyElement>,
    technical: Option<SharedString>,
    actions: Vec<AnyElement>,
    tone: ProblemTone,
}

impl Problem {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            said: None,
            detail: None,
            technical: None,
            actions: Vec::new(),
            tone: ProblemTone::default(),
        }
    }

    /// Where it is and what a right value looks like; what stands between backticks is code.
    pub fn detail(self, words: impl Into<SharedString>) -> Self {
        let words = words.into();
        let said = plain(&words).into();
        let mut problem = self.detail_element(prose(words));
        problem.said = Some(said);
        problem
    }

    pub fn detail_element(mut self, detail: impl IntoElement) -> Self {
        self.detail = Some(detail.into_any_element());
        self
    }

    /// The raw message, folded away under Technical details.
    pub fn technical(mut self, message: impl Into<SharedString>) -> Self {
        self.technical = Some(message.into());
        self
    }

    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    pub fn warning(mut self) -> Self {
        self.tone = ProblemTone::Warning;
        self
    }
}

impl RenderOnce for Problem {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let state = match self.tone {
            ProblemTone::Error => "rest",
            ProblemTone::Warning => "warning",
        };
        let paint = |state: &str, piece: &str| t.paint(&format!("problem.base.{state}.{piece}"));
        let frame = paint(state, "box");
        let radius = t.radius("control");
        let technical = self.technical.map(|message| {
            let id = ElementId::from((self.id.clone(), "technical"));
            div().pl(px(20.0)).child(
                Unfoldable::new(id, word(cx, "problem.technical")).quiet().child(
                    div()
                        .px(px(8.0))
                        .py(px(6.0))
                        .rounded(t.length("radius-sm"))
                        .code_role(&t, TextRole::Help)
                        .paint(paint("rest", "technicalText"))
                        .child(message),
                ),
            )
        });
        let said = match &self.said {
            Some(detail) => format!("{}. {detail}", self.title).into(),
            None => self.title.clone(),
        };
        let urgent = self.tone == ProblemTone::Error;
        col()
            .id(self.id)
            .role(self.tone.role())
            .px(px(12.0))
            .py(px(10.0))
            .gap(px(6.0))
            .border_l_2()
            .rounded_r(radius)
            .text_role(&t, TextRole::Body)
            .paint(frame)
            .when_some(frame.rule, |b, rule| b.border_color(rule))
            .child(
                row()
                    .items_start()
                    .gap(px(8.0))
                    .child(
                        div()
                            .pt(px(2.0))
                            .child(self.tone.icon().size(px(16.0)).ink(paint(state, "mark").ink)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .text_role(&t, TextRole::Action)
                            .child(spoken("said", said).urgent(urgent).around(self.title)),
                    ),
            )
            .children(
                self.detail
                    .map(|detail| div().pl(px(24.0)).paint(paint("rest", "detail")).child(detail)),
            )
            .children(technical)
            .when(!self.actions.is_empty(), |b| {
                b.child(
                    row()
                        .flex_wrap()
                        .gap(px(8.0))
                        .pl(px(24.0))
                        .pt(px(4.0))
                        .children(self.actions),
                )
            })
    }
}

/// A problem in one line with no box: its mark, then its words, in the tone's ink.
#[derive(IntoElement)]
pub struct ProblemLine {
    text: SharedString,
    tone: ProblemTone,
}

impl ProblemLine {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            tone: ProblemTone::default(),
        }
    }

    pub fn warning(mut self) -> Self {
        self.tone = ProblemTone::Warning;
        self
    }
}

impl RenderOnce for ProblemLine {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let ink = t.color(match self.tone {
            ProblemTone::Error => "critical-ink",
            ProblemTone::Warning => "warning-ink",
        });
        row()
            .id("problem-line")
            .role(self.tone.role())
            .items_start()
            .min_w_0()
            .gap(px(6.0))
            .text_role(&t, TextRole::Body)
            .text_color(ink)
            .child(div().pt(px(2.0)).child(self.tone.icon().size(px(16.0))))
            .child(prose(self.text))
    }
}
