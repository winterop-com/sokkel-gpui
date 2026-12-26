//! Status server (sokkel-ui `StatusServer`): the server of an app, as one fact at the end of the status line.

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::ServerState;
use crate::{TextExt, TextRole, Weight, row, status_dot, tokens};

/// A dot in the color of the state, and the name. While the server is well or the app asks it, only the dot shows the
/// state. For other states, the words of the state come after the name.
///
/// The states are those of the [`crate::ServerMenu`], so the top bar and the foot show the same. Put it in
/// [`crate::StatusLine::child`].
#[derive(IntoElement)]
pub struct StatusServer {
    id: ElementId,
    name: SharedString,
    state: ServerState,
    code: bool,
}

impl StatusServer {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, state: ServerState) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            state,
            code: false,
        }
    }

    /// The name is an address, so it shows in the code face.
    pub fn code(mut self) -> Self {
        self.code = true;
        self
    }
}

impl RenderOnce for StatusServer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let look = self.state.look(cx);
        let wrong = !look.live && !ServerState::well(&look);
        let said = format!("{}, {}", self.name, look.label);
        row()
            .id(self.id.clone())
            .role(Role::Label)
            .aria_label(said)
            .min_w_0()
            .gap(px(6.0))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_role(&t, TextRole::Help)
            .child(status_dot((self.id, "dot"), &look, px(8.0), &t))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .when(self.code, |name| {
                        name.code_role(&t, TextRole::Help).text_color(t.color("foreground"))
                    })
                    .child(self.name),
            )
            .when(wrong, |line| {
                line.child(
                    div()
                        .flex_none()
                        .weight(&t, Weight::Medium)
                        .text_color(look.color.ink(&t))
                        .child(look.label),
                )
            })
    }
}
