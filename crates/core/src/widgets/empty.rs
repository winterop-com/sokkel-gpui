//! Empty (sokkel-ui `Empty`): the content of a page or a panel that has nothing in it, with the actions for it.

use gpui::{AnyElement, App, ElementId, Role, SharedString, Window, div, prelude::*};

use crate::{Icon, TextExt, TextRole, Weight, col, row, tokens};

/// The empty state. It fills its container. For one line in place of rows, use `PageState::empty`.
#[derive(IntoElement)]
pub struct Empty {
    id: ElementId,
    title: SharedString,
    icon: Option<Icon>,
    description: Option<SharedString>,
    actions: Vec<AnyElement>,
}

impl Empty {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            icon: None,
            description: None,
            actions: Vec::new(),
        }
    }

    /// An icon on a muted tile above the title.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    /// An action for the empty state. Each one is a button.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

impl RenderOnce for Empty {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let tile = self.icon.map(|icon| {
            row()
                .justify_center()
                .size(t.px(32.0))
                .mb(t.px(8.0))
                .rounded(t.radius("surface"))
                .bg(t.color("muted"))
                .child(icon.size(t.px(16.0)))
        });
        col()
            .id(self.id)
            .role(Role::Group)
            .aria_label(self.title.clone())
            .w_full()
            .min_w_0()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(t.px(16.0))
            .p(t.px(24.0))
            .text_center()
            .text_role(&t, TextRole::Body)
            .child(
                col()
                    .items_center()
                    .max_w(t.px(384.0))
                    .gap(t.px(8.0))
                    .children(tile)
                    .child(div().weight(&t, Weight::Medium).child(self.title))
                    .children(
                        self.description
                            .map(|words| div().text_color(t.color("muted-foreground")).child(words)),
                    ),
            )
            .when(!self.actions.is_empty(), |empty| {
                empty.child(row().flex_wrap().justify_center().gap(t.px(8.0)).children(self.actions))
            })
    }
}
