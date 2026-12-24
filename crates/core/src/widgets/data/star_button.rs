//! Star button (sokkel-ui `StarButton`): marks a thing as a favorite.

use gpui::{App, ElementId, SharedString, Window, prelude::*};

use crate::{ButtonVariant, ControlSize, IconButton, icons, tokens, word};

/// A star that fills once the thing is starred. Its tooltip and its name say what a press does, so
/// they change with it.
#[derive(IntoElement)]
pub struct StarButton {
    button: IconButton,
    starred: bool,
    words: Option<(SharedString, SharedString)>,
}

impl StarButton {
    pub fn new(id: impl Into<ElementId>, starred: bool) -> Self {
        Self {
            button: IconButton::new(id, icons::STAR, ""),
            starred,
            words: None,
        }
    }

    /// What a press does in the page's own words, not starred and starred.
    pub fn words(mut self, star: impl Into<SharedString>, unstar: impl Into<SharedString>) -> Self {
        self.words = Some((star.into(), unstar.into()));
        self
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.button = self.button.size(size);
        self
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.button = self.button.variant(variant);
        self
    }

    /// The key that does the same, drawn in the tooltip.
    pub fn shortcut(mut self, keys: impl Into<SharedString>) -> Self {
        self.button = self.button.shortcut(keys);
        self
    }

    /// Hears whether it is to be starred.
    pub fn on_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        let next = !self.starred;
        self.button = self.button.on_click(move |_, window, cx| change(&next, window, cx));
        self
    }
}

impl RenderOnce for StarButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (star, unstar) = self
            .words
            .unwrap_or_else(|| (word(cx, "starButton.star"), word(cx, "starButton.unstar")));
        let lit = self.starred.then(|| tokens(window, cx).color("primary-ink"));
        self.button
            .starred(self.starred, if self.starred { unstar } else { star })
            .ink(lit)
    }
}
