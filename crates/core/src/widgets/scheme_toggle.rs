//! Scheme toggle (sokkel-ui `SchemeToggle`): the light and dark switch for a top bar.

use std::rc::Rc;

use gpui::{App, ElementId, Window, prelude::*};

use super::values::Change;
use crate::{Appearance, IconButton, Scheme, Side, appearance, icons, set_appearance, tokens, word};

/// Its icon is the scheme the page wears, and its name says what a press does: put on the other one.
/// Until pressed the scheme follows the system, where the app's appearance does.
#[derive(IntoElement)]
pub struct SchemeToggle {
    id: ElementId,
    change: Option<Change<Scheme>>,
}

impl SchemeToggle {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            change: None,
        }
    }

    /// Hears the scheme a press chose, once the app wears it, to keep it.
    pub fn on_change(mut self, change: impl Fn(&Scheme, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for SchemeToggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (icon, words, other) = match tokens(window, cx).dark {
            true => (icons::MOON, "schemeToggle.toLight", Scheme::Light),
            false => (icons::SUN, "schemeToggle.toDark", Scheme::Dark),
        };
        IconButton::new(self.id, icon, word(cx, words))
            .side(Side::Bottom)
            .on_click(move |_, window, cx| {
                let now = appearance(cx).clone();
                set_appearance(Appearance { scheme: other, ..now }, cx);
                if let Some(change) = &self.change {
                    change(&other, window, cx);
                }
            })
    }
}
