//! Group label (sokkel-design `parts/group-label`): the small heading above a group of entries.

use gpui::{App, Role, SharedString, Window, div, prelude::*};

use crate::{PaintExt, TextExt, TextRole, Weight, tokens, tracked};

#[derive(IntoElement)]
pub struct GroupLabel {
    words: SharedString,
    level: Option<usize>,
}

impl GroupLabel {
    /// `words` show in capitals. A screen reader reads them as written.
    pub fn new(words: impl Into<SharedString>) -> Self {
        Self {
            words: words.into(),
            level: None,
        }
    }

    /// Makes the label a heading of that level in the outline of the page.
    pub fn heading(mut self, level: usize) -> Self {
        self.level = Some(level);
        self
    }
}

impl RenderOnce for GroupLabel {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        div()
            .id("group-label")
            .min_w_0()
            .text_role(&t, TextRole::Xs)
            .weight(&t, Weight::Medium)
            .paint(t.paint("group-label.base.rest.label"))
            .aria_label(self.words.clone())
            .when_some(self.level, |l, level| l.role(Role::Heading).aria_level(level))
            .child(tracked(self.words.to_uppercase(), 0.025))
    }
}
