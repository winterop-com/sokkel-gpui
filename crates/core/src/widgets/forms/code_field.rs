//! Code field (sokkel-ui `CodeField`): the field for the code of a thing, such as `nightly-export`.

use std::rc::Rc;

use gpui::{App, Context, ElementId, Entity, SharedString, Subscription, Window, prelude::*};
use gpui_base::input::{InputEvent, InputState, Position};

use crate::{Field, Fielded, TextField, widgets::values::Change, word};

/// The change to a typed code before its check: lower case, and hyphens for spaces and underscores. "Nightly Export"
/// becomes `nightly-export`. It never removes a character that the user typed on purpose.
pub fn normalize_code(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut apart = false;
    for letter in text.chars() {
        let gap = letter.is_whitespace() || letter == '_';
        if gap && !apart {
            out.push('-');
        } else if !gap {
            out.extend(letter.to_lowercase());
        }
        apart = gap;
    }
    out
}

/// Why a code is refused, as the one thing to change. It is `None` for a correct code and for an empty one.
pub fn code_problem(code: &str, cx: &App) -> Option<SharedString> {
    let first = code.chars().next()?;
    if !first.is_ascii_lowercase() {
        return Some(word(cx, "code.startWithLetter"));
    }
    let fits = |letter: char| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-';
    (!code.chars().all(fits)).then(|| word(cx, "code.onlyAllowed"))
}

/// A line of text a part keeps itself, shaped as it is typed, for a value the app holds.
pub(super) struct Line {
    pub input: Entity<InputState>,
    value: SharedString,
    pub left: bool,
    shape: fn(&str) -> String,
    change: Option<Change<SharedString>>,
    _heard: Subscription,
}

impl Line {
    fn new(value: SharedString, shape: fn(&str) -> String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let first = value.clone();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(first));
        let heard = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::Change => this.typed(window, cx),
            InputEvent::Blur => {
                this.left = true;
                cx.notify();
            }
            _ => {}
        });
        Self {
            input,
            value,
            left: false,
            shape,
            change: None,
            _heard: heard,
        }
    }

    fn typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value();
        let shaped = (self.shape)(&text);
        if shaped != text.as_ref() {
            let shape = self.shape;
            self.input.update(cx, |input, cx| {
                let before = shape(text.get(..input.cursor()).unwrap_or(&text));
                let at = before.encode_utf16().count() as u32;
                input.replace_all(shaped.clone(), window, cx);
                input.set_cursor_position(Position::new(0, at), window, cx);
            });
        }
        if self.value != shaped {
            self.value = shaped.into();
            if let Some(change) = self.change.clone() {
                change(&self.value, window, cx);
            }
        }
        cx.notify();
    }
}

/// The line kept under `id`, holding `value` as the app does now and telling `change` of what is
/// typed.
pub(super) fn line(
    id: impl Into<ElementId>,
    value: SharedString,
    shape: fn(&str) -> String,
    change: Option<Change<SharedString>>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Line> {
    let first = value.clone();
    let line = window.use_keyed_state(id, cx, |window, cx| Line::new(first, shape, window, cx));
    line.update(cx, |line, cx| {
        line.change = change;
        if line.value != value {
            line.value = value.clone();
            line.input
                .update(cx, |input, cx| input.set_value(value.clone(), window, cx));
        }
    });
    line
}

/// The field for a code. It changes the text into a code while the user types. It shows nothing while the value is
/// correct, and names the one thing to change if it is not. The field is required by default.
#[derive(IntoElement)]
pub struct CodeField {
    field: Field,
    value: SharedString,
    placeholder: Option<SharedString>,
    change: Option<Change<SharedString>>,
}

impl CodeField {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            field: Field::new(id, label).required(true),
            value: SharedString::default(),
            placeholder: None,
            change: None,
        }
    }

    pub fn value(mut self, code: impl Into<SharedString>) -> Self {
        self.value = code.into();
        self
    }

    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    /// Called with the changed code while the user types. [`code_problem`] tells whether the code is correct.
    pub fn on_change(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl Fielded for CodeField {
    fn field_mut(&mut self) -> &mut Field {
        &mut self.field
    }
}

impl RenderOnce for CodeField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let problem = code_problem(&self.value, cx);
        let id = (self.field.id.clone(), "code");
        let line = line(id, self.value, normalize_code, self.change, window, cx);
        let input = line.read(cx).input.clone();
        let mut text = TextField::new(&input, self.field.label.clone()).mono();
        if let Some(words) = self.placeholder {
            text = text.placeholder(words);
        }
        *text.field_mut() = self.field.error(problem);
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_is_shaped_into_a_code() {
        assert_eq!(normalize_code("Nightly Export"), "nightly-export");
        assert_eq!(normalize_code("a _ b__c"), "a-b-c");
        assert_eq!(normalize_code("up.load"), "up.load");
    }

    #[gpui::test]
    fn a_code_is_refused_for_one_thing(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            let problem = |code: &str| code_problem(code, cx).map(|words| words.to_string());
            assert_eq!(problem(""), None);
            assert_eq!(problem("nightly-export-2"), None);
            assert_eq!(problem("2-nightly").as_deref(), Some("Start with a letter."));
            assert_eq!(
                problem("up.load").as_deref(),
                Some("Use only letters, digits and hyphens.")
            );
        });
    }
}
