//! Secret field (sokkel-design `parts/secret-field`): a secret that a form sets and never reads back. The field hides
//! the typed text, or is sealed if there is already a secret.

use std::rc::Rc;

use gpui::{App, ElementId, Focusable as _, MouseButton, Role, SharedString, Window, div, prelude::*, px};
use gpui_base::input::{Escape, InputAccessibility, InputEvent};

use super::{
    entry::{Change, FrameButton},
    line::{input_or_text, line, write},
};
use crate::{
    Button, ControlSize, Field, Fielded, PaintExt, TextExt, TextRole, Tooltip, clock, focus, icons, locale, now,
    phrase, probe, relative_time_in, row_focus, style_input, tokens, tracked, word, zone,
};
use crate::{dates::moment, widgets::relative_time::tick};

#[derive(IntoElement)]
pub struct SecretField {
    field: Field,
    value: Option<SharedString>,
    sealed: bool,
    set_at: Option<i64>,
    replacing: bool,
    placeholder: SharedString,
    mono: bool,
    read_only: bool,
    bare: bool,
    change: Option<Change<Option<SharedString>>>,
}

struct Secret {
    replacing: bool,
    shown: bool,
}

impl SecretField {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            field: Field::new(id, label),
            value: None,
            sealed: false,
            set_at: None,
            replacing: false,
            placeholder: SharedString::default(),
            mono: true,
            read_only: false,
            bare: false,
            change: None,
        }
    }

    /// The new typed secret, or `None`. Never give the secret that is already set.
    pub fn value(mut self, value: impl Into<Option<SharedString>>) -> Self {
        self.value = value.into();
        self
    }

    /// The app already has a secret. The field tells this, but does not show the secret, until the user presses
    /// Replace.
    pub fn sealed(mut self, sealed: bool) -> Self {
        self.sealed = sealed;
        self
    }

    /// The time when the secret was set, in milliseconds since the epoch. The field shows how long ago that is.
    pub fn set_at(mut self, at: impl Into<Option<i64>>) -> Self {
        self.set_at = at.into();
        self
    }

    /// Starts open for a new secret, as after a press on Replace.
    pub fn replacing(mut self) -> Self {
        self.replacing = true;
        self
    }

    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = words.into();
        self
    }

    /// Shows the text in the normal face, for a password. Without it, the field uses the code face, for keys and
    /// tokens.
    pub fn plain(mut self) -> Self {
        self.mono = false;
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Only the control, for a form that draws its own label. Its issues are behind its mark.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    /// Called with the new secret while the user types it, and with `None` when it becomes empty or sealed again.
    pub fn on_change(mut self, change: impl Fn(&Option<SharedString>, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl Fielded for SecretField {
    fn field_mut(&mut self) -> &mut Field {
        &mut self.field
    }
}

/// A label as it reads mid-sentence: "Password" is "password", "API token" stays as it is.
fn mid_sentence(label: &str) -> String {
    let mut chars = label.chars();
    match (chars.next(), chars.next()) {
        (Some(first), Some(second)) if first.is_ascii_uppercase() && second.is_ascii_lowercase() => {
            format!("{}{}", first.to_ascii_lowercase(), &label[1..])
        }
        _ => label.to_owned(),
    }
}

impl RenderOnce for SecretField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let field = self.field;
        let id = field.id.clone();
        let (sealed, shut) = (self.sealed, field.shut());
        let editable = !(shut || self.read_only || field.busy);
        let state = window.use_keyed_state((id.clone(), "secret"), cx, |_, _| Secret {
            replacing: self.replacing,
            shown: false,
        });
        let (replacing, shown) = (state.read(cx).replacing, state.read(cx).shown);
        let open = !sealed || replacing || self.value.is_some();
        let change = self.change;
        let tell = change.clone();
        let input = line(
            (id.clone(), "input"),
            move |event, input, window, cx| {
                if let (InputEvent::Change, Some(tell)) = (event, &tell) {
                    let typed = Some(input.read(cx).value()).filter(|typed| !typed.is_empty());
                    tell(&typed, window, cx);
                }
            },
            window,
            cx,
        );
        write(&input, self.value.clone().unwrap_or_default(), window, cx);
        let handle = input.focus_handle(cx);
        let replace = focus((id.clone(), "replace"), window, cx).handle;
        let to = if open { handle.clone() } else { replace.clone() };
        if self.bare {
            row_focus(cx, &to);
        }

        let within = focus((id.clone(), "frame"), window, cx).handle;
        let focused = open && within.contains_focused(window, cx);
        let paint = |key: &str| t.paint(&format!("secret-field.base.{key}"));
        let look = paint(&if open || shut || field.tone().is_some() {
            format!("{}.control", field.state(focused))
        } else {
            "sealed.control".to_owned()
        });
        // the edge is laid under the buttons, whose focus rings reach it
        let edge = div()
            .absolute()
            .inset(px(-1.0))
            .rounded(t.radius("control"))
            .border_1()
            .when_some(look.edge, |e, edge| e.border_color(edge));
        let base = field
            .control(focused, &t)
            .paint(look)
            .border_color(gpui::transparent_black())
            .child(edge)
            .pr(field.end_pad(px(4.0)))
            .gap(px(4.0))
            .track_focus(&within)
            .child(probe(field.label.clone()));

        let control = if open {
            let seal = {
                let state = state.clone();
                move |window: &mut Window, cx: &mut App| {
                    state.update(cx, |secret, cx| {
                        *secret = Secret {
                            replacing: false,
                            shown: false,
                        };
                        cx.notify();
                    });
                    if let Some(change) = &change {
                        change(&None, window, cx);
                    }
                    window.focus(&replace, cx);
                }
            };
            let ink = t.paint("text-field.base.rest.control");
            style_input(&input, ink, &t, cx);
            input.update(cx, |input, cx| {
                input.set_disabled(shut, cx);
                input.set_readonly(!editable, cx);
                input.set_masked(!shown, window, cx);
                if input.presentation().placeholder() != &self.placeholder {
                    input.set_placeholder(self.placeholder.clone(), window, cx);
                }
                input.set_accessibility(
                    InputAccessibility::new(Some(Role::PasswordInput)).with_label(Some(field.label.clone())),
                );
            });
            let cancel = seal.clone();
            base.when(self.mono, |c| {
                let size = if t.phone { 16.0 } else { t.role(TextRole::Body).size };
                c.font_family(t.mono(400.0)).text_size(px(size * t.mono_scale(size)))
            })
            .when(!shut, |c| {
                c.cursor_text().on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    window.focus(&handle, cx);
                    window.prevent_default();
                })
            })
            .when(sealed && editable, |c| {
                c.on_action(move |_: &Escape, window, cx| seal(window, cx))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(input_or_text(&input, &field.label, shut, ink, &t, cx)),
            )
            .when(editable, |c| {
                let (icon, name) = if shown {
                    (icons::EYE_OFF, "secretField.hide")
                } else {
                    (icons::EYE, "secretField.show")
                };
                c.child(
                    FrameButton::new((id.clone(), "reveal"), icon, word(cx, name))
                        .pressed(shown)
                        .on_click(move |_, cx| {
                            state.update(cx, |secret, cx| {
                                secret.shown = !shown;
                                cx.notify();
                            });
                        }),
                )
            })
            .when(sealed && editable, |c| {
                c.child(
                    Button::new((id, "cancel"), word(cx, "secretField.cancel"))
                        .ghost()
                        .size(ControlSize::Xs)
                        .on_click(move |_, window, cx| cancel(window, cx)),
                )
            })
        } else {
            let when = match self.set_at {
                Some(at) => {
                    let now = clock((id.clone(), "set"), tick(at - now(cx)), window, cx);
                    phrase(
                        cx,
                        "secretField.setWhen",
                        &[("when", relative_time_in(at - now, false, locale(cx)).into())],
                    )
                }
                None => word(cx, "secretField.set"),
            };
            let note = div().w_full().truncate().child(when);
            let note = match self.set_at {
                Some(at) => {
                    let exact = moment(at, true, locale(cx), &zone(cx));
                    let note = Tooltip::new(exact).on((id.clone(), "set"), false, note, window, cx);
                    note.into_any_element()
                }
                None => note.into_any_element(),
            };
            base.child(
                div()
                    .flex_none()
                    .paint(paint("rest.sealedMark"))
                    .child(icons::KEY_ROUND.size(px(14.0))),
            )
            .child(
                div()
                    .flex_none()
                    .font_family(t.mono(400.0))
                    .paint(paint("rest.dots"))
                    .child(tracked("\u{2022}".repeat(8), 0.1)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_role(&t, TextRole::Help)
                    .paint(paint("rest.setNote"))
                    .child(note),
            )
            .when(editable, |c| {
                let name = if field.label.is_empty() {
                    word(cx, "secretField.replace")
                } else {
                    let label = mid_sentence(&field.label);
                    phrase(cx, "secretField.replaceLabel", &[("label", label.into())])
                };
                c.child(
                    Button::new((id, "replace"), word(cx, "secretField.replace"))
                        .named(name)
                        .focus(replace)
                        .ghost()
                        .size(ControlSize::Xs)
                        .on_click(move |_, window, cx| {
                            state.update(cx, |secret, cx| {
                                secret.replacing = true;
                                cx.notify();
                            });
                            window.focus(&handle, cx);
                        }),
                )
            })
        };
        if self.bare {
            return field.explain(field.marked(control, &t), window, cx);
        }
        let framed = field.clone().frame(control, Some(to), window, cx);
        field.explain(framed, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::mid_sentence;

    #[test]
    fn a_label_reads_mid_sentence() {
        assert_eq!(mid_sentence("Password"), "password");
        assert_eq!(mid_sentence("API token"), "API token");
        assert_eq!(mid_sentence("x"), "x");
    }
}
