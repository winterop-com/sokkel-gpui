//! Secret reveal (sokkel-ui `SecretReveal`): a secret that shows only one time, when it is created.

use gpui::{App, ElementId, Focusable as _, Role, SharedString, Window, div, prelude::*, px};
use gpui_base::input::{InputAccessibility, Textarea, TextareaState};

use crate::{ControlSize, CopyButton, Paint, TextExt, TextRole, Weight, col, icons, row, style_input, tokens, word};

/// An access token, a signing key or a recovery code. All of the secret shows, on more lines if necessary, so that the
/// user can check it. A button copies it, and a line tells that it will not show again.
#[derive(IntoElement)]
pub struct SecretReveal {
    id: ElementId,
    value: SharedString,
    label: Option<SharedString>,
    warning: Option<SharedString>,
    note: Option<SharedString>,
    autofocus: bool,
}

impl SecretReveal {
    pub fn new(id: impl Into<ElementId>, value: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            value: value.into(),
            label: None,
            warning: None,
            note: None,
            autofocus: false,
        }
    }

    /// The name of the secret, above it: the name of the token.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The warning below the secret, in the words of the app. The default says that the secret will not show again.
    pub fn warning(mut self, words: impl Into<SharedString>) -> Self {
        self.warning = Some(words.into());
        self
    }

    /// Words after the warning: where to put the secret, or how to use it.
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// Takes the focus when the secret appears, for a page where the button that made it is gone.
    pub fn autofocus(mut self) -> Self {
        self.autofocus = true;
        self
    }
}

impl RenderOnce for SecretReveal {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (first, autofocus) = (self.value.clone(), self.autofocus);
        let state = window.use_keyed_state((self.id.clone(), "value"), cx, |window, cx| {
            let state = TextareaState::new(window, cx).default_value(first);
            if autofocus {
                let handle = state.focus_handle(cx);
                window.defer(cx, move |window, cx| window.focus(&handle, cx));
            }
            state
        });
        let paint = Paint {
            ink: Some(t.color("foreground")),
            ..Default::default()
        };
        style_input(&state, paint, &t, cx);
        let name = self.label.clone().unwrap_or_else(|| word(cx, "secretReveal.secret"));
        let value = self.value.clone();
        state.update(cx, |state, cx| {
            if state.value() != value {
                state.set_value(value, window, cx);
            }
            let role = InputAccessibility::new(Some(Role::MultilineTextInput));
            state.set_accessibility(role.with_label(Some(name)));
            state.set_auto_grow(1, usize::MAX, cx);
            state.set_readonly(true, cx);
        });
        let focused = state.focus_handle(cx).is_focused(window);
        let role = t.typed(TextRole::Body);
        let warning = t.color("warning-ink");
        let line = t.role(TextRole::Help).line_height;
        let warned = self.warning.unwrap_or_else(|| word(cx, "secretReveal.warning"));
        col()
            .id(self.id)
            .w_full()
            .min_w_0()
            .gap(px(8.0))
            .children(self.label.map(|label| {
                div()
                    .text_role(&t, TextRole::Sm)
                    .weight(&t, Weight::Medium)
                    .child(label)
            }))
            .child(
                row()
                    .items_start()
                    .gap(px(4.0))
                    .py(px(4.0))
                    .pr(px(4.0))
                    .pl(px(12.0))
                    .rounded(t.radius("control"))
                    .border_1()
                    .border_color(t.color(if focused { "ring" } else { "border-strong" }))
                    .bg(t.color("panel-ground"))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .py(px(4.0))
                            .font_family(t.mono(400.0))
                            .text_size(px(role.size * t.mono_scale(role.size)))
                            .line_height(px(role.line_height))
                            .child(Textarea::new(&state)),
                    )
                    .child(
                        CopyButton::new("copy", self.value)
                            .size(ControlSize::Sm)
                            .words(word(cx, "secretReveal.copy"), word(cx, "secretReveal.copied")),
                    ),
            )
            .child(
                row()
                    .id("warning")
                    .role(Role::Status)
                    .items_start()
                    .gap(px(6.0))
                    .text_role(&t, TextRole::Help)
                    .child(
                        row()
                            .flex_none()
                            .h(px(line))
                            .child(icons::TRIANGLE_ALERT.size(px(14.0)).ink(warning)),
                    )
                    .child(
                        col().min_w_0().child(div().text_color(warning).child(warned)).children(
                            self.note
                                .map(|note| div().text_color(t.color("muted-foreground")).child(note)),
                        ),
                    ),
            )
    }
}
