//! Status line (sokkel-design `parts/status-line`): the strip across the bottom of the window. It has a short note at
//! its start and short facts at its end, on one row that never becomes higher.

use gpui::{AnyElement, App, Pixels, Role, SharedString, Window, div, prelude::*, px};

use crate::{PaintExt, TextExt, TextRole, dot, live, row, tokens};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StatusTone {
    #[default]
    Quiet,
    /// Something in progress now, in the color of information.
    Live,
    Warn,
    Error,
}

impl StatusTone {
    fn key(self) -> &'static str {
        match self {
            Self::Quiet => "rest",
            Self::Live => "toneLive",
            Self::Warn => "toneWarn",
            Self::Error => "toneError",
        }
    }
}

/// One fact at the end of the strip.
pub struct StatusItem {
    label: Option<SharedString>,
    value: SharedString,
    code: bool,
}

impl StatusItem {
    pub fn new(value: impl Into<SharedString>) -> Self {
        Self {
            label: None,
            value: value.into(),
            code: false,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// An identifier, shown in the code face.
    pub fn code(mut self) -> Self {
        self.code = true;
        self
    }
}

enum Fact {
    Item(StatusItem),
    Element(AnyElement),
}

#[derive(IntoElement, Default)]
pub struct StatusLine {
    note: Option<SharedString>,
    tone: StatusTone,
    live: bool,
    facts: Vec<Fact>,
}

impl StatusLine {
    pub fn new() -> Self {
        Self::default()
    }

    /// What the page does now, in a few words.
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    pub fn tone(mut self, tone: StatusTone) -> Self {
        self.tone = tone;
        self
    }

    /// Adds a dot that pulses before the note, for something in progress now.
    pub fn live(mut self) -> Self {
        self.live = true;
        self
    }

    pub fn item(mut self, item: StatusItem) -> Self {
        self.facts.push(Fact::Item(item));
        self
    }

    /// Adds a control or a menu among the facts, such as that of the server.
    pub fn child(mut self, element: impl IntoElement) -> Self {
        self.facts.push(Fact::Element(element.into_any_element()));
        self
    }
}

impl RenderOnce for StatusLine {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("status-line.base.{state}.{piece}"));
        let strip = paint("rest", "strip");
        let tall: Pixels = t.length("spacing-shell-foot");
        let note = paint(self.tone.key(), "note");
        let ink = note.ink.unwrap_or(t.color("foreground"));
        let facts = self.facts.into_iter().map(|fact| {
            let face = row().h(tall).max_w_full().min_w_0().gap(px(6.0)).whitespace_nowrap();
            match fact {
                Fact::Element(element) => face.child(element),
                Fact::Item(item) => face
                    .children(
                        item.label
                            .map(|label| div().flex_none().paint(paint("rest", "itemLabel")).child(label)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .tabular()
                            .paint(paint(if item.code { "code" } else { "rest" }, "item"))
                            .when(item.code, |v| v.code_role(&t, TextRole::Help))
                            .child(item.value),
                    ),
            }
        });
        row()
            .id("status-line")
            .role(Role::Status)
            .flex_1()
            .min_w_0()
            .h(tall)
            .gap(px(12.0))
            .px(px(12.0))
            .border_t_1()
            .overflow_hidden()
            .text_role(&t, TextRole::Help)
            .paint(strip)
            .when_some(strip.rule, |s, rule| s.border_color(rule))
            .child(
                row()
                    .flex_1()
                    .min_w_0()
                    .gap(px(8.0))
                    .paint(note)
                    .when(self.live, |n| n.child(live("status-line-live", dot(px(8.0), ink))))
                    .children(self.note.map(|note| div().min_w_0().truncate().child(note))),
            )
            // a fact with no room wraps onto a row out of sight, so only whole facts show
            .child(
                row()
                    .flex_wrap()
                    .justify_end()
                    .content_start()
                    .flex_shrink_0()
                    .max_w(gpui::relative(0.7))
                    .h(tall)
                    .gap_x(px(12.0))
                    .overflow_hidden()
                    .children(facts),
            )
    }
}
