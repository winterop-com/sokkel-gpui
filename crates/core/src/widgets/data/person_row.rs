//! Person row (sokkel-ui `PersonRow`): a person, shown in one row.

use gpui::{AnyElement, App, ImageSource, SharedString, Window, div, prelude::*, px};

use crate::{PersonAvatar, TextExt, TextRole, col, row, tokens};

/// The person's picture, their username in the code face above a second line, and an element at the end.
#[derive(IntoElement)]
pub struct PersonRow {
    name: SharedString,
    detail: Option<SharedString>,
    note: Option<SharedString>,
    image: Option<ImageSource>,
    aside: Option<AnyElement>,
}

impl PersonRow {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            detail: None,
            note: None,
            image: None,
            aside: None,
        }
    }

    /// The second line: a team, a role, or a start date.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// A short word after the name, such as "(you)".
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    pub fn image(mut self, image: impl Into<Option<ImageSource>>) -> Self {
        self.image = image.into();
        self
    }

    /// An element at the end of the row: the person's role, or a control that changes it.
    pub fn aside(mut self, aside: impl IntoElement) -> Self {
        self.aside = Some(aside.into_any_element());
        self
    }
}

impl RenderOnce for PersonRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let quiet = t.color("muted-foreground");
        row()
            .flex_1()
            .min_w_0()
            .gap(px(12.0))
            .child(PersonAvatar::new(self.name.clone()).image(self.image))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .text_role(&t, TextRole::Xs)
                    .child(
                        row()
                            .min_w_0()
                            .gap(px(6.0))
                            .child(div().min_w_0().truncate().code_role(&t, TextRole::Xs).child(self.name))
                            .children(self.note.map(|note| div().flex_none().text_color(quiet).child(note))),
                    )
                    .children(
                        self.detail
                            .map(|detail| div().min_w_0().truncate().text_color(quiet).child(detail)),
                    ),
            )
            .children(self.aside.map(|aside| {
                row()
                    .flex_none()
                    .text_role(&t, TextRole::Xs)
                    .text_color(quiet)
                    .child(aside)
            }))
    }
}
