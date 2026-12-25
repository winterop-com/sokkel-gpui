//! Callout (sokkel-ui `Callout`): a boxed note in the content, beside what it is about.

use gpui::{AnyElement, App, ElementId, Role, SharedString, Window, div, prelude::*};

use super::prose::prose;
use crate::{Icon, TextExt, TextRole, Weight, col, icons, row, spoken, tokens};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CalloutTone {
    Critical,
    Warning,
    #[default]
    Info,
    Good,
    Neutral,
}

impl CalloutTone {
    /// Its color's name, but for the neutral one.
    fn color(self) -> Option<&'static str> {
        match self {
            Self::Critical => Some("critical"),
            Self::Warning => Some("warning"),
            Self::Info => Some("info"),
            Self::Good => Some("good"),
            Self::Neutral => None,
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Critical => icons::CIRCLE_ALERT,
            Self::Warning => icons::TRIANGLE_ALERT,
            Self::Info | Self::Neutral => icons::INFO,
            Self::Good => icons::CIRCLE_CHECK,
        }
    }
}

/// What a reader should know about what is around it. A [`crate::Banner`] is the strip across the
/// top for a state that holds, and a [`crate::Problem`] says what went wrong.
#[derive(IntoElement)]
pub struct Callout {
    id: ElementId,
    words: SharedString,
    title: Option<SharedString>,
    tone: CalloutTone,
    icon: Option<Icon>,
    actions: Vec<AnyElement>,
}

impl Callout {
    /// `words` may hold code between backticks.
    pub fn new(id: impl Into<ElementId>, words: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            words: words.into(),
            title: None,
            tone: CalloutTone::default(),
            icon: None,
            actions: Vec::new(),
        }
    }

    /// What it is about, in one line over the words.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn tone(mut self, tone: CalloutTone) -> Self {
        self.tone = tone;
        self
    }

    /// In place of the tone's mark.
    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// One more button under the words.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

impl RenderOnce for Callout {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let color = self.tone.color();
        let ink = color.map_or(t.color("muted-foreground"), |name| t.color(&format!("{name}-ink")));
        let urgent = self.tone == CalloutTone::Critical;
        let said = match &self.title {
            Some(title) => format!("{title}. {}", self.words).into(),
            None => self.words.clone(),
        };
        let head = color.map_or(t.color("foreground"), |_| ink);
        let body = col()
            .min_w_0()
            .gap(t.px(4.0))
            .children(
                self.title
                    .map(|title| div().weight(&t, Weight::Medium).text_color(head).child(title)),
            )
            .child(prose(self.words));
        row()
            .id(self.id)
            .role(if urgent { Role::Alert } else { Role::Note })
            .w_full()
            .min_w_0()
            .items_start()
            .gap(t.px(8.0))
            .px(t.px(12.0))
            .py(t.px(10.0))
            .rounded(t.radius("surface"))
            .border_1()
            .map(|el| match color {
                Some(name) => el.border_color(t.color_at(name, 0.35)).bg(t.color_at(name, 0.08)),
                None => el.border_color(t.color("border")).bg(t.color("panel-ground")),
            })
            .text_role(&t, TextRole::Sm)
            .text_color(t.color("foreground"))
            .child(
                div()
                    .flex_none()
                    .mt(t.px(2.0))
                    .child(self.icon.unwrap_or(self.tone.icon()).size(t.px(16.0)).ink(ink)),
            )
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap(t.px(4.0))
                    .child(spoken("said", said).urgent(urgent).around(body))
                    .when(!self.actions.is_empty(), |el| {
                        el.child(row().flex_wrap().gap(t.px(8.0)).pt(t.px(4.0)).children(self.actions))
                    }),
            )
    }
}
