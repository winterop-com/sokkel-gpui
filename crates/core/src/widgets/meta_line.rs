//! Small facts on one line (sokkel-ui `MetaLine`), such as who owns a thing and how old it is.

use gpui::{AnyElement, App, IntoElement, Window, div, prelude::*, px};

use crate::{TextExt as _, TextRole, Weight, row, tokens};

/// Facts with a dot between each two, on more lines where they do not fit one.
#[derive(IntoElement, Default)]
pub struct MetaLine {
    items: Vec<AnyElement>,
    large: bool,
    strong: bool,
}

impl MetaLine {
    pub fn new() -> Self {
        Self::default()
    }

    /// The next fact: words, or an element such as a [`crate::Chip`].
    pub fn item(mut self, item: impl IntoElement) -> Self {
        self.items.push(item.into_any_element());
        self
    }

    /// At the size of the page's text, as under its title.
    pub fn sm(mut self) -> Self {
        self.large = true;
        self
    }

    /// In the ink of the page's own words and heavier, as over the text it heads.
    pub fn strong(mut self) -> Self {
        self.strong = true;
        self
    }

    /// The next fact, where there is one.
    pub fn item_if(self, item: Option<impl IntoElement>) -> Self {
        match item {
            Some(item) => self.item(item),
            None => self,
        }
    }
}

impl RenderOnce for MetaLine {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let last = self.items.len().saturating_sub(1);
        row()
            .flex_wrap()
            .min_w_0()
            .gap(px(4.0))
            .text_role(&t, if self.large { TextRole::Sm } else { TextRole::Help })
            .map(|line| match self.strong {
                true => line.weight(&t, Weight::Medium).text_color(t.color("foreground")),
                false => line.text_color(t.color("muted-foreground")),
            })
            // the dot goes with the fact before it, so no line begins with one
            .children(self.items.into_iter().enumerate().map(|(at, item)| {
                row()
                    .min_w_0()
                    .gap(px(4.0))
                    .child(div().min_w_0().child(item))
                    .when(at < last, |el| el.child("\u{b7}"))
            }))
    }
}
