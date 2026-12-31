//! Text field (sokkel-design `parts/text-field`): the field frame around an input of one line or a text area. The app
//! keeps the text in its own [`InputState`] or [`TextareaState`] and gets [`InputEvent`]s from it.

use std::rc::Rc;

use gpui::{AnyElement, App, Entity, Focusable as _, Role, SharedString, Window, div, prelude::*, px};
use gpui_base::input::Enter;
pub use gpui_base::input::{Input, InputEvent, InputState, TextareaState};
use gpui_base::input::{InputAccessibility, InputBaseState, InputEditorStyle, InputModeKind, Textarea};

use super::chat::touch_typing;
use super::values::line::input_or_text;
use crate::{ControlSize, Field, Fielded, Paint, TextExt, TextRole, Tokens, col, probe, row, tokens};

/// Applies the tokens to the parts that an input draws itself (caret, selection, placeholder).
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

/// Tells a screen reader that the input is a text field, and its name. An input without this has no role there.
pub fn name_input<M: InputModeKind>(
    state: &Entity<InputBaseState<M>>,
    role: Role,
    name: impl Into<SharedString>,
    cx: &mut App,
) {
    let name = InputAccessibility::new(Some(role)).with_label(Some(name.into()));
    state.update(cx, |state, _| state.set_accessibility(name));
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
    /// Its control is faded while a try is in progress.
    faded: bool,
    size: ControlSize,
    placeholder: Option<SharedString>,
    tall: bool,
    bare: bool,
    lead: Option<AnyElement>,
    trail: Option<AnyElement>,
    submit: Option<(SubmitKey, Submit)>,
}

type Submit = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// The key that sends the text of a text area.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SubmitKey {
    /// Enter, with or without Cmd or Ctrl. Shift+Enter starts a line. On a touch screen, which has no Shift key, Enter
    /// also starts a line.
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
            faded: false,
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
            faded: false,
            size: ControlSize::Md,
            placeholder: None,
            tall: false,
            bare: false,
            lead: None,
            trail: None,
            submit: None,
        }
    }

    /// The height of a text area, in lines.
    pub fn rows(mut self, lines: usize) -> Self {
        if let Text::Area { rows, .. } = &mut self.text {
            *rows = Some(lines);
        }
        self
    }

    /// The maximum number of lines of a text area. A longer text scrolls.
    pub fn max_rows(mut self, lines: usize) -> Self {
        if let Text::Area { max_rows, .. } = &mut self.text {
            *max_rows = Some(lines);
        }
        self
    }

    /// Called with the text of a text area when the user sends it with `key`. The app must then empty the text area. It
    /// is not called while the field is busy, read only or disabled. An Enter that ends a word in an input method does
    /// not call it.
    pub fn on_submit(
        mut self,
        key: SubmitKey,
        submit: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.submit = Some((key, Rc::new(submit)));
        self
    }

    /// Shows the value in the code face, for keys and addresses.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    /// Uses digits of the same width, so that they align.
    pub fn numeric(mut self) -> Self {
        self.numeric = true;
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Keeps the focus but takes no text while a try is in progress, as on a sign-up screen.
    pub(crate) fn held(mut self, held: bool) -> Self {
        self.faded = held;
        self.read_only(held)
    }

    /// Use `Md` in a form, and `Sm` in a dense row such as that of an inspector.
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// The text while the field is empty. The default is the placeholder of the state.
    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    /// Gives the field the height of a touch target at every width, as on a sign-in screen.
    pub fn tall(mut self) -> Self {
        self.tall = true;
        self
    }

    /// Removes the frame and the label, for a field in a frame of the page, such as a letter that the user writes.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self.field.hide_label = true;
        self
    }

    /// An element in the control before the text: an icon or a unit.
    pub fn lead(mut self, lead: impl IntoElement) -> Self {
        self.lead = Some(lead.into_any_element());
        self
    }

    /// An element in the control after the text.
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
        .when(self.faded, |c| c.opacity(t.number("disabled-opacity")))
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

#[cfg(test)]
mod tests {
    use gpui::{App, Context, Render, TestAppContext, Window};

    use super::*;
    use crate::{QuickAdd, SearchField, search_bar};

    struct Page([Entity<InputState>; 3]);

    impl Render for Page {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = tokens(window, cx);
            let [search, quick, bar] = &self.0;
            col()
                .child(SearchField::new(search).label("Search the runs"))
                .child(QuickAdd::new(quick).placeholder("Add a job"))
                .child(search_bar(bar, &t, cx))
        }
    }

    #[gpui::test]
    fn a_screen_reader_finds_a_text_field_in_each_search(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|window, cx| {
            let mut input = |words: &'static str| cx.new(|cx| InputState::new(window, cx).placeholder(words));
            Page([input(""), input(""), input("Find a project")])
        });
        cx.simulate_accessibility_activation();
        let tree = cx.update(|window, cx: &mut App| {
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json()
        });
        let tree: serde_json::Value = serde_json::from_str(&tree.expect("the tree is on")).expect("it is JSON");
        let nodes = tree["nodes"].as_object().expect("it has nodes");
        for (role, name) in [
            ("SearchInput", "Search the runs"),
            ("TextInput", "Add a job"),
            ("SearchInput", "Find a project"),
        ] {
            let field = nodes.values().map(|node| &node["aria"]);
            let mut field = field.filter(|aria| aria["role"] == role && aria["label"] == name);
            assert!(field.next().is_some(), "no {role} named {name}");
        }
    }
}
