//! Text field (sokkel-design `parts/text-field`): the field frame around a one-line input or a text
//! area. The app keeps the text in an [`InputState`] or a [`TextareaState`] of its own and hears
//! [`InputEvent`]s from it.

use std::rc::Rc;

use gpui::{AnyElement, App, Entity, Focusable as _, Role, SharedString, Window, div, prelude::*, px};
use gpui_base::input::Enter;
pub use gpui_base::input::{Input, InputEvent, InputState, TextareaState};
use gpui_base::input::{InputAccessibility, InputBaseState, InputEditorStyle, InputModeKind, Textarea};

use super::chat::touch_typing;
use super::values::line::input_or_text;
use crate::{ControlSize, Field, Fielded, Paint, TextExt, TextRole, Tokens, col, probe, row, tokens};

/// Dresses an input's own drawing (caret, selection, placeholder) in the tokens.
pub fn style_input<M: InputModeKind>(state: &Entity<InputBaseState<M>>, paint: Paint, t: &Tokens, cx: &mut App) {
    let ink = paint.ink.unwrap_or(t.color("foreground"));
    let style = InputEditorStyle {
        foreground: ink,
        muted_foreground: paint.placeholder.unwrap_or(t.color("muted-foreground")),
        selection: t.color_at("primary", 0.25),
        caret: ink,
        ..Default::default()
    };
    state.update(cx, |state, _| state.set_editor_style(style));
}

#[derive(Clone)]
enum Text {
    Line(Entity<InputState>),
    Area {
        state: Entity<TextareaState>,
        rows: Option<usize>,
        max_rows: Option<usize>,
    },
}

#[derive(IntoElement)]
pub struct TextField {
    field: Field,
    text: Text,
    mono: bool,
    numeric: bool,
    read_only: bool,
    size: ControlSize,
    placeholder: Option<SharedString>,
    tall: bool,
    bare: bool,
    lead: Option<AnyElement>,
    trail: Option<AnyElement>,
    submit: Option<(SubmitKey, Submit)>,
}

type Submit = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// What sends a text area's text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SubmitKey {
    /// Enter, with Cmd or Ctrl held or not. Shift+Enter starts a line, and so does Enter on a touch
    /// screen, which has no Shift to hold.
    #[default]
    Enter,
    /// Cmd+Enter on macOS and Ctrl+Enter elsewhere. Enter starts a line.
    ModEnter,
}

impl Fielded for TextField {
    fn field_mut(&mut self) -> &mut Field {
        &mut self.field
    }
}

impl TextField {
    pub fn new(state: &Entity<InputState>, label: impl Into<SharedString>) -> Self {
        Self {
            field: Field::new(("text", state.entity_id()), label),
            text: Text::Line(state.clone()),
            mono: false,
            numeric: false,
            read_only: false,
            size: ControlSize::Md,
            placeholder: None,
            tall: false,
            bare: false,
            lead: None,
            trail: None,
            submit: None,
        }
    }

    /// A text area that grows with its text.
    pub fn area(state: &Entity<TextareaState>, label: impl Into<SharedString>) -> Self {
        Self {
            field: Field::new(("area", state.entity_id()), label),
            text: Text::Area {
                state: state.clone(),
                rows: None,
                max_rows: None,
            },
            mono: false,
            numeric: false,
            read_only: false,
            size: ControlSize::Md,
            placeholder: None,
            tall: false,
            bare: false,
            lead: None,
            trail: None,
            submit: None,
        }
    }

    /// A text area's height in lines.
    pub fn rows(mut self, lines: usize) -> Self {
        if let Text::Area { rows, .. } = &mut self.text {
            *rows = Some(lines);
        }
        self
    }

    /// The most lines a text area grows to before it scrolls.
    pub fn max_rows(mut self, lines: usize) -> Self {
        if let Text::Area { max_rows, .. } = &mut self.text {
            *max_rows = Some(lines);
        }
        self
    }

    /// Told a text area's text when it is sent by `key`; the app empties it. Not told while the
    /// field is busy, read only or shut, nor by the Enter that ends a word an input method composes.
    pub fn on_submit(
        mut self,
        key: SubmitKey,
        submit: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.submit = Some((key, Rc::new(submit)));
        self
    }

    /// The value in the code face, for keys and addresses.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    /// Figures that line up.
    pub fn numeric(mut self) -> Self {
        self.numeric = true;
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// `Md` in a form, `Sm` in a dense row such as an inspector's.
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// What stands in it while it is empty; without it, the state's own.
    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    /// A finger tall at every width, as on a sign-in screen.
    pub fn tall(mut self) -> Self {
        self.tall = true;
        self
    }

    /// Without a frame and its label, for one in a frame of the page's, such as a letter being
    /// written.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self.field.hide_label = true;
        self
    }

    /// Inside the control before the text: an icon, a unit.
    pub fn lead(mut self, lead: impl IntoElement) -> Self {
        self.lead = Some(lead.into_any_element());
        self
    }

    /// Inside the control after the text.
    pub fn trail(mut self, trail: impl IntoElement) -> Self {
        self.trail = Some(trail.into_any_element());
        self
    }
}

impl RenderOnce for TextField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let field = self.field;
        let shut = field.shut();
        let held = self.read_only || field.busy;
        let handle = match &self.text {
            Text::Line(state) => state.focus_handle(cx),
            Text::Area { state, .. } => state.focus_handle(cx),
        };
        let focused = handle.is_focused(window);
        let paint = t.paint(&format!("text-field.base.{}.control", field.state(focused)));
        let mono = self.mono;
        let small = self.size != ControlSize::Md;
        let role = if small { TextRole::Xs } else { TextRole::Body };
        let size = t.typed(role).size;
        let base = match self.bare {
            true => row()
                .relative()
                .w_full()
                .min_w_0()
                .h(t.density("control-xs"))
                .pl(px(4.0))
                .pr(field.end_pad(px(4.0)))
                .text_spec(&t, t.typed(TextRole::Body)),
            false => field.control(focused, &t),
        }
        .when(small, |c| {
            c.h(t.target(self.size.height(&t)))
                .pl(px(8.0))
                .pr(field.end_pad(px(8.0)))
                .text_size(px(size))
        })
        .when(self.tall, |c| c.h(px(44.0)).pl(px(14.0)))
        .when(mono, |c| {
            c.font_family(t.mono(400.0)).text_size(px(size * t.mono_scale(size)))
        })
        .when(self.numeric, |c| c.tabular())
        .gap(px(8.0));
        let words = self.placeholder;
        let said = field.said(cx);
        let named = |role: Role| InputAccessibility::new(Some(role)).with_label(Some(said.clone()));
        let (line, area) = (named(Role::TextInput), named(Role::MultilineTextInput));
        let control = match self.text {
            Text::Line(state) => {
                style_input(&state, paint, &t, cx);
                state.update(cx, |state, cx| {
                    if let Some(words) = words.filter(|words| words != state.presentation().placeholder()) {
                        state.set_placeholder(words, window, cx);
                    }
                    state.set_accessibility(line);
                    state.set_disabled(shut, cx);
                    state.set_readonly(held, cx);
                });
                let text = input_or_text(&state, &said, shut, paint, &t, cx);
                base.children(self.lead)
                    .child(div().flex_1().min_w_0().child(text))
                    .children(self.trail)
            }
            Text::Area { state, rows, max_rows } => {
                let submit = self.submit.filter(|_| !shut && !held);
                let touch = submit.is_some() && touch_typing(window, cx);
                style_input(&state, paint, &t, cx);
                let least = rows.unwrap_or(4);
                let grows = (least, max_rows.unwrap_or(usize::MAX));
                let grown = window.use_keyed_state(("grows", state.entity_id()), cx, |_, _| None);
                let new = grown.update(cx, |grown, _| grown.replace(grows) != Some(grows));
                state.update(cx, |state, cx| {
                    if new {
                        state.set_auto_grow(grows.0, grows.1, cx);
                    }
                    if let Some(words) = words.filter(|words| words != state.presentation().placeholder()) {
                        state.set_placeholder(words, window, cx);
                    }
                    state.set_accessibility(area);
                    state.set_disabled(shut, cx);
                    state.set_readonly(held, cx);
                });
                // a letter's lines stand further apart than a field's
                let (line, pad) = match self.bare {
                    true => (t.typed(TextRole::Body).size * 1.625, px(12.0)),
                    false => (t.typed(TextRole::Body).line_height, px(8.0)),
                };
                let edges = pad * 2.0 + if self.bare { px(0.0) } else { px(2.0) };
                let tall = |lines: usize| px(lines as f32 * line) + edges;
                let least = rows.map_or(px(112.0), tall);
                let text = if shut {
                    let value = state.read(cx).value();
                    let words = state.read(cx).presentation().placeholder().clone();
                    let (words, ink) = match value.is_empty() {
                        true => (words, paint.placeholder.unwrap_or(t.color("muted-foreground"))),
                        false => (value.clone(), paint.ink.unwrap_or(t.color("foreground"))),
                    };
                    div()
                        .id("shut")
                        .role(Role::MultilineTextInput)
                        .aria_label(said.clone())
                        .aria_value(value)
                        .size_full()
                        .overflow_y_scroll()
                        .text_color(ink)
                        .child(words)
                        .into_any_element()
                } else {
                    Textarea::new(&state).into_any_element()
                };
                base.h_auto()
                    .min_h(least)
                    .when_some(max_rows, |c, lines| c.max_h(tall(lines).max(least)))
                    .py(pad)
                    .line_height(px(line))
                    .items_start()
                    .when_some(submit, |c, (key, submit)| {
                        c.capture_action(move |enter: &Enter, window, cx| {
                            let sends = match key {
                                SubmitKey::Enter => !enter.shift && !touch,
                                SubmitKey::ModEnter => false,
                            };
                            let area = state.read(cx);
                            if (sends || enter.secondary) && !area.is_composing() {
                                let text = area.value();
                                cx.stop_propagation();
                                submit(&text, window, cx);
                            }
                        })
                    })
                    .child(col().flex_1().min_w_0().h_full().child(text))
            }
        };
        let control = control.child(probe(field.label.clone()));
        let framed = field.clone().frame(control, Some(handle), window, cx);
        field.explain(framed, window, cx)
    }
}
