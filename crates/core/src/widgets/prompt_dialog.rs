//! Prompt dialog (sokkel-ui `PromptDialog`): asks for one value.

use std::rc::Rc;

use gpui::{App, ElementId, Entity, Focusable as _, SharedString, Subscription, Window, div, prelude::*};
use gpui_base::input::Enter;

use super::dialog::Close;
use crate::{
    Dialog, DialogClose, DialogConfirm, DialogWidth, Fielded, InputEvent, InputState, ProblemLine, SecretField,
    TextField, word,
};

type Check = Rc<dyn Fn(&str) -> Option<SharedString>>;
type Submit = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// The dialog has a title, an optional line below it, one field, and Cancel and Submit. Draw it only while it is open,
/// because the field starts again each time. Enter submits. The app closes it from `on_submit`. If the work takes time,
/// set `busy` until the work is done, and close it then.
#[derive(IntoElement)]
pub struct PromptDialog {
    id: ElementId,
    title: SharedString,
    label: SharedString,
    description: Option<SharedString>,
    hint: Option<SharedString>,
    help: Option<SharedString>,
    placeholder: Option<SharedString>,
    value: SharedString,
    mono: bool,
    secret: bool,
    allow_empty: bool,
    destructive: bool,
    busy: bool,
    failed: Option<SharedString>,
    check: Option<Check>,
    submit: Option<Submit>,
    submit_label: Option<SharedString>,
    close: Option<Close>,
}

struct Asked {
    input: Entity<InputState>,
    /// What a [`SecretField`] holds, which has an input of its own.
    secret: SharedString,
    /// Submit was pressed, so what is wrong is said though nothing was typed.
    tried: bool,
    _heard: Subscription,
}

impl PromptDialog {
    /// `title` is the question, and `label` is the label of the field.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            label: label.into(),
            description: None,
            hint: None,
            help: None,
            placeholder: None,
            value: SharedString::default(),
            mono: false,
            secret: false,
            allow_empty: false,
            destructive: false,
            busy: false,
            failed: None,
            check: None,
            submit: None,
            submit_label: None,
            close: None,
        }
    }

    /// One line below the title about the purpose of the value.
    pub fn description(mut self, words: impl Into<SharedString>) -> Self {
        self.description = Some(words.into());
        self
    }

    /// A short note beside the label: a unit or a format. A long one goes below the label and wraps.
    pub fn hint(mut self, words: impl Into<SharedString>) -> Self {
        self.hint = Some(words.into());
        self
    }

    /// A sentence below the field.
    pub fn help(mut self, words: impl Into<SharedString>) -> Self {
        self.help = Some(words.into());
        self
    }

    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    /// The text in the field at the start.
    pub fn default_value(mut self, value: impl Into<SharedString>) -> Self {
        self.value = value.into();
        self
    }

    /// Shows the value in the code face, for codes, keys and addresses.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    /// The value is a secret. The field hides it and has a button that shows it.
    pub fn secret(mut self) -> Self {
        self.secret = true;
        self
    }

    /// Lets the user submit an empty value. By default, Submit is disabled while the field is empty.
    pub fn allow_empty(mut self) -> Self {
        self.allow_empty = true;
        self
    }

    /// The submit deletes something or cannot be undone. Submit then has the destructive look, as with
    /// [`DialogConfirm::destructive`].
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    /// Why a value is refused. After the user types something, the field shows this as its issue, and Submit is
    /// disabled.
    pub fn check<W: Into<SharedString>>(mut self, check: impl Fn(&str) -> Option<W> + 'static) -> Self {
        self.check = Some(Rc::new(move |value| check(value).map(Into::into)));
        self
    }

    /// The app's own work for the value is in progress.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// Why the last submit failed, above the buttons. An empty text shows only that it failed.
    pub fn failed(mut self, why: impl Into<Option<SharedString>>) -> Self {
        self.failed = why.into();
        self
    }

    /// The words of the button that submits. The default is "Submit".
    pub fn submit_label(mut self, label: impl Into<SharedString>) -> Self {
        self.submit_label = Some(label.into());
        self
    }

    /// Called with the value on a submit.
    pub fn on_submit(mut self, submit: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.submit = Some(Rc::new(submit));
        self
    }

    /// Called when the dialog asks to close. The app must then stop drawing it.
    pub fn on_close(mut self, close: impl Fn(&DialogClose, &mut Window, &mut App) + 'static) -> Self {
        self.close = Some(Rc::new(close));
        self
    }
}

/// `field` with its hint, its help and what is wrong with it.
fn worded<F: Fielded>(
    mut field: F,
    (hint, help, error): (Option<SharedString>, Option<SharedString>, Option<SharedString>),
) -> F {
    let own = field.field_mut();
    own.hint = hint;
    own.help = help;
    field.error(error)
}

impl RenderOnce for PromptDialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let first = self.value;
        let asked = window.use_keyed_state((self.id.clone(), "asked"), cx, |window, cx| {
            let input = cx.new(|cx| InputState::new(window, cx).default_value(first.clone()));
            Asked {
                _heard: cx.subscribe(&input, |_, _, event, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                }),
                input,
                secret: first,
                tried: false,
            }
        });
        let input = asked.read(cx).input.clone();
        let value = match self.secret {
            true => asked.read(cx).secret.clone(),
            false => input.read(cx).value(),
        };
        let issue = self.check.as_ref().and_then(|check| check(&value));
        let said = issue.clone().filter(|_| asked.read(cx).tried || !value.is_empty());
        let why = match value.is_empty() && !self.allow_empty {
            true => Some(word(cx, "promptDialog.empty")),
            false => said.clone(),
        };
        let refused = issue.is_some() || (value.is_empty() && !self.allow_empty);
        let submit: Rc<dyn Fn(&mut Window, &mut App)> = {
            let (asked, value, busy, tell) = (asked.clone(), value.clone(), self.busy, self.submit);
            Rc::new(move |window, cx| {
                asked.update(cx, |asked, cx| {
                    asked.tried = true;
                    cx.notify();
                });
                if let Some(tell) = tell.as_ref().filter(|_| !busy && !refused) {
                    tell(&value, window, cx);
                }
            })
        };

        let words = (self.hint, self.help, said);
        let placeholder = self.placeholder.unwrap_or_default();
        let field = if self.secret {
            let field = SecretField::new("secret", self.label)
                .value(Some(value).filter(|value| !value.is_empty()))
                .placeholder(placeholder)
                .read_only(self.busy)
                .on_change(move |typed, _, cx| {
                    asked.update(cx, |asked, cx| {
                        asked.secret = typed.clone().unwrap_or_default();
                        cx.notify();
                    });
                });
            worded(field, words).into_any_element()
        } else {
            let field = TextField::new(&input, self.label)
                .read_only(self.busy)
                .placeholder(placeholder);
            let field = if self.mono { field.mono() } else { field };
            worded(field, words).into_any_element()
        };
        let entered = submit.clone();
        let label = self.submit_label.unwrap_or_else(|| word(cx, "promptDialog.submit"));
        let confirm = DialogConfirm::new(label, move |_, window, cx| submit(window, cx))
            .busy(self.busy)
            .busy_label(word(cx, "promptDialog.submitting"))
            .reason(why);
        let confirm = if self.destructive {
            confirm.destructive()
        } else {
            confirm
        };
        let mut dialog = Dialog::new(self.id, self.title)
            .width(DialogWidth::Sm)
            .fit_on_phone()
            .cancel_label(word(cx, "promptDialog.cancel"))
            .confirm(confirm);
        if !self.secret {
            dialog = dialog.initial_focus(input.focus_handle(cx));
        }
        if let Some(words) = self.description {
            dialog = dialog.description(words);
        }
        if let Some(why) = self.failed {
            let why = if why.is_empty() {
                word(cx, "promptDialog.failed")
            } else {
                why
            };
            dialog = dialog.status(ProblemLine::new(why));
        }
        if let Some(close) = self.close {
            dialog = dialog.on_close(move |why, window, cx| close(why, window, cx));
        }
        dialog.child(
            div()
                .w_full()
                .capture_action(move |_: &Enter, window, cx| {
                    cx.stop_propagation();
                    entered(window, cx);
                })
                .child(field),
        )
    }
}
