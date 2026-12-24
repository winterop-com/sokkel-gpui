//! Not found (sokkel-ui `NotFound`): the page for an address none of the app's pages answers.

use gpui::{App, ClickEvent, ElementId, SharedString, Window, prelude::*};

use crate::{Button, ControlSize, Empty, phrase, word};

#[derive(IntoElement)]
pub struct NotFound {
    id: ElementId,
    address: SharedString,
    home: Option<Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
}

impl NotFound {
    /// `address` is what leads nowhere, as the reader knows it.
    pub fn new(id: impl Into<ElementId>, address: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            address: address.into(),
            home: None,
        }
    }

    /// The way back to the app's first page.
    pub fn on_home(mut self, home: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.home = Some(Box::new(home));
        self
    }
}

impl RenderOnce for NotFound {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let detail = phrase(cx, "notFound.detail", &[("address", self.address.into())]);
        let page = Empty::new(self.id, word(cx, "notFound.title")).description(detail);
        match self.home {
            Some(home) => page.action(
                Button::new("home", word(cx, "notFound.home"))
                    .size(ControlSize::Sm)
                    .outline()
                    .on_click(home),
            ),
            None => page,
        }
    }
}
