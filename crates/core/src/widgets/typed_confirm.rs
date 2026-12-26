//! Typed confirm dialog (sokkel-ui `TypedConfirmDialog`): a confirmation for an action that the user cannot undo. Its
//! button stays disabled until the user types the code of the item.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Focusable as _, SharedString, Subscription, Window, div, prelude::*, px};
use gpui_base::input::{Enter, InputEvent};

use super::dialog::{Act, Close};
use crate::{
    Dialog, DialogClose, DialogConfirm, DialogWidth, Fielded, InputState, TextExt, TextField, TextRole, col, icons,
    phrase, prose, tokens, word,
};

/// The dialog. Draw it only while it is open, as for a [`Dialog`]. Its children are above the field, such as a
/// [`crate::ConsequenceList`].
#[derive(IntoElement)]
pub struct TypedConfirmDialog {
    id: ElementId,
    question: SharedString,
    detail: Option<SharedString>,
    code: SharedString,
    label: SharedString,
    busy: bool,
    busy_label: Option<SharedString>,
    confirm: Act,
    close: Option<Close>,
    children: Vec<AnyElement>,
}

impl TypedConfirmDialog {
    /// `code` is the text that the user must type, and `label` is the words of the button.
    pub fn new(
        id: impl Into<ElementId>,
        question: impl Into<SharedString>,
        code: impl Into<SharedString>,
        label: impl Into<SharedString>,
        confirm: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            question: question.into(),
            detail: None,
            code: code.into(),
            label: label.into(),
            busy: false,
            busy_label: None,
            confirm: Rc::new(confirm),
            close: None,
            children: Vec::new(),
        }
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// The work is in progress.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// The words of the button while the work is in progress: "Deleting".
    pub fn busy_label(mut self, label: impl Into<SharedString>) -> Self {
        self.busy_label = Some(label.into());
        self
    }

    /// Called when the dialog asks to close. The app must then stop drawing it.
    pub fn on_close(mut self, close: impl Fn(&DialogClose, &mut Window, &mut App) + 'static) -> Self {
        self.close = Some(Rc::new(close));
        self
    }
}

impl ParentElement for TypedConfirmDialog {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

struct Typed {
    input: gpui::Entity<InputState>,
    _heard: Subscription,
}

impl RenderOnce for TypedConfirmDialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let typed = window.use_keyed_state((self.id.clone(), "typed"), cx, |window, cx| {
            let input = cx.new(|cx| InputState::new(window, cx));
            Typed {
                _heard: cx.subscribe(&input, |_, _, event, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                }),
                input,
            }
        });
        let input = typed.read(cx).input.clone();
        let matches = input.read(cx).value() == self.code;
        let said = phrase(cx, "typedConfirm.prompt", &[("code", (&self.code).into())]);
        let shown = phrase(
            cx,
            "typedConfirm.prompt",
            &[("code", format!("`{}`", self.code).into())],
        );
        let good = t.color("good-ink");
        let field = TextField::new(&input, said)
            .hide_label()
            .mono()
            .read_only(self.busy)
            .placeholder(self.code)
            .when(matches, |field| field.trail(icons::CHECK.size(px(16.0)).ink(good)));
        let (act, busy) = (self.confirm.clone(), self.busy);
        let enter = move |_: &Enter, window: &mut Window, cx: &mut App| {
            cx.stop_propagation();
            if matches && !busy {
                act(window, cx);
            }
        };
        let act = self.confirm;
        let mut confirm = DialogConfirm::new(self.label, move |_, window, cx| act(window, cx))
            .destructive()
            .busy(self.busy)
            .reason((!matches).then(|| word(cx, "typedConfirm.why")));
        if let Some(words) = self.busy_label {
            confirm = confirm.busy_label(words);
        }
        let mut dialog = Dialog::new(self.id, self.question)
            .width(DialogWidth::Sm)
            .fit_on_phone()
            .cancel_label(word(cx, "typedConfirm.cancel"))
            .initial_focus(input.focus_handle(cx))
            .confirm(confirm);
        if let Some(detail) = self.detail {
            dialog = dialog.description(detail);
        }
        if let Some(close) = self.close {
            dialog = dialog.on_close(move |why, window, cx| close(why, window, cx));
        }
        dialog.children(self.children).child(
            col()
                .gap(px(6.0))
                .child(div().text_role(&t, TextRole::Sm).child(prose(shown)))
                .child(div().capture_action(enter).child(field)),
        )
    }
}
