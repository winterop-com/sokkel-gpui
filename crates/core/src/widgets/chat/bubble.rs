//! Bubble (sokkel-ui's primitive `bubble`): the words of a person, on a rounded background as wide as the words.

use gpui::{AnyElement, App, Window, div, prelude::*, px, relative};

use crate::widgets::show_more::RELAXED;
use crate::{TextExt, TextRole, col, tokens};

/// The background of a [`Bubble`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BubbleTone {
    /// The accent color, for what must be prominent in the conversation.
    #[default]
    Primary,
    /// A more muted background, such as for a person's own part of a chat with a model.
    Secondary,
    Muted,
    Outline,
    Destructive,
}

/// Shows its children one below the other. It is not wider than four fifths of its container.
#[derive(IntoElement)]
pub struct Bubble {
    tone: BubbleTone,
    end: bool,
    children: Vec<AnyElement>,
}

impl Bubble {
    pub fn new(tone: BubbleTone) -> Self {
        Self {
            tone,
            end: false,
            children: Vec::new(),
        }
    }

    /// Puts the bubble at the end of its container, as for the user's own words.
    pub fn end(mut self) -> Self {
        self.end = true;
        self
    }
}

impl ParentElement for Bubble {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

impl RenderOnce for Bubble {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let clear = gpui::transparent_black();
        let (ground, ink, edge) = match self.tone {
            BubbleTone::Primary => (t.color("primary"), "primary-foreground", clear),
            BubbleTone::Secondary => (t.color("secondary"), "secondary-foreground", clear),
            BubbleTone::Muted => (t.color("muted"), "foreground", clear),
            BubbleTone::Outline => (t.color("background"), "foreground", t.color("border")),
            BubbleTone::Destructive => (t.color_at("destructive", 0.1), "destructive", clear),
        };
        let words = div()
            .max_w(relative(0.8))
            .min_w_0()
            .overflow_hidden()
            .rounded(t.length("radius-xl"))
            .border_1()
            .border_color(edge)
            .bg(ground)
            .px(px(12.0))
            .py(px(8.0))
            .text_role(&t, TextRole::Sm)
            .line_height(relative(RELAXED))
            .text_color(t.color(ink))
            .children(self.children);
        col()
            .w_full()
            .min_w_0()
            .map(|line| if self.end { line.items_end() } else { line.items_start() })
            .child(words)
    }
}
