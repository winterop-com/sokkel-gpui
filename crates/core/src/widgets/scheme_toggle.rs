//! Scheme toggle (sokkel-ui `SchemeToggle`): the switch between light and dark for a top bar.

use std::rc::Rc;

use gpui::{App, ElementId, Window, prelude::*};

use super::values::Change;
use crate::{Appearance, IconButton, Scheme, Side, appearance, icons, set_appearance, tokens, word};

/// The switch. Its icon shows the current scheme, and its name gives the action of a press: a change to the other one.
/// Until the first press, the scheme is that of the system, if the app's appearance follows the system.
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

    /// Called with the scheme that the user chose, after the app uses it, so that the app can save it.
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
