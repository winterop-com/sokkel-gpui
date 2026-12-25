//! Status server (sokkel-ui `StatusServer`): the server an app talks to, as one fact in the status
//! line's end.

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::ServerState;
use crate::{TextExt, TextRole, Weight, row, status_dot, tokens};

/// A dot in the state's color and the name. While the server is well or being asked the dot says the
/// state alone; otherwise its words follow the name. Its states are the [`crate::ServerMenu`]'s, so
/// the top bar and the foot say one alike. It stands in [`crate::StatusLine::child`].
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

    /// The name is an address, in the code face.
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
