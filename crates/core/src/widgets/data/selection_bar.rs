//! Selection bar (sokkel-ui `SelectionBar`): the number of selected items and the actions on them.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Role, Window, div, prelude::*, px};

use crate::{
    Button, ControlSize, PaintExt, TextExt, TextRole, Weight, phrase, row, tokens, widgets::dialog::Act, word,
};

/// The number of selected items, a button that clears the selection, and the actions on the items. The bar fills its
/// row, and the actions wrap if the row is too narrow.
#[derive(IntoElement)]
pub struct SelectionBar {
    id: ElementId,
    count: usize,
    clear: Option<Act>,
    offer: Option<AnyElement>,
    actions: Vec<AnyElement>,
    framed: bool,
    small: bool,
}

impl SelectionBar {
    pub fn new(id: impl Into<ElementId>, count: usize) -> Self {
        Self {
            id: id.into(),
            count,
            clear: None,
            offer: None,
            actions: Vec::new(),
            framed: false,
            small: false,
        }
    }

    /// Clears the selection. Without it, there is no button for this.
    pub fn on_clear(mut self, clear: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.clear = Some(Rc::new(clear));
        self
    }

    /// An element after the count, such as a button that selects every row on every page.
    pub fn offer(mut self, offer: impl IntoElement) -> Self {
        self.offer = Some(offer.into_any_element());
        self
    }

    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// Makes a bar of its own, with a tint and an edge, for a place above a list that has no bar.
    pub fn framed(mut self) -> Self {
        self.framed = true;
        self
    }

    /// Makes the count small and muted, for a compact toolbar.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
}

impl RenderOnce for SelectionBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let count = phrase(cx, "selectionBar.selected", &[("count", self.count.into())]);
        row()
            .id(self.id)
            .role(Role::Group)
            .aria_label(word(cx, "selectionBar.label"))
            .flex_1()
            .min_w_0()
            .flex_wrap()
            .gap_x(px(8.0))
            .gap_y(px(4.0))
            .text_role(&t, TextRole::Sm)
            .when(self.framed, |bar| {
                bar.corner(&t, "control")
                    .border_1()
                    .border_color(t.color_at("primary", 0.4))
                    .bg(t.color_at("primary", 0.08))
                    .py(px(2.0))
                    .pr(px(4.0))
                    .pl(px(12.0))
            })
            .child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .map(|el| match self.small {
                        true => el.text_role(&t, TextRole::Xs).text_color(t.color("muted-foreground")),
                        false => el.weight(&t, Weight::Medium),
                    })
                    .tabular()
                    .child(count),
            )
            .children(self.offer)
            .children(self.clear.map(|clear| {
                Button::new("clear", word(cx, "selectionBar.clear"))
                    .ghost()
                    .size(ControlSize::Xs)
                    .on_click(move |_, window, cx| clear(window, cx))
            }))
            .children(self.actions)
    }
}
