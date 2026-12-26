//! The text that a field of a schema form keeps itself. The field writes it into the value while the user types.

use std::rc::Rc;

use gpui::{App, Context, ElementId, Entity, Focusable as _, SharedString, Subscription, Window, prelude::*};
use gpui_base::input::{InputBaseState, InputModeKind};

use crate::widgets::forms::row_focus;
use crate::{ControlSize, Field, Fielded, InputEvent, InputState, TextField, TextareaState};

type Typed = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// A field over an input of its own; `area` for text of several lines.
#[derive(IntoElement)]
pub(super) struct FormText {
    pub field: Field,
    pub text: SharedString,
    pub placeholder: SharedString,
    pub area: bool,
    pub mono: bool,
    pub size: ControlSize,
    pub read_only: bool,
    pub typed: Typed,
}

struct Kept<M: InputModeKind> {
    input: Entity<InputBaseState<M>>,
    /// The text as the form has it.
    text: SharedString,
    typed: Typed,
    _heard: Subscription,
}

/// The input kept under `id`, saying what the form has.
fn kept<M: InputModeKind>(
    id: ElementId,
    new: fn(&mut Window, &mut Context<InputBaseState<M>>) -> InputBaseState<M>,
    field: &FormText,
    window: &mut Window,
    cx: &mut App,
) -> Entity<InputBaseState<M>> {
    let kept = {
        let typed = field.typed.clone();
        window.use_keyed_state(id, cx, |window, cx| {
            let input = cx.new(|cx| new(window, cx));
            let heard = cx.subscribe_in(&input, window, |kept: &mut Kept<M>, input, event, window, cx| {
                let text = input.read(cx).value();
                if matches!(event, InputEvent::Change) && text != kept.text {
                    kept.text = text.clone();
                    kept.typed.clone()(&text, window, cx);
                }
            });
            Kept {
                input,
                text: SharedString::default(),
                typed,
                _heard: heard,
            }
        })
    };
    let (text, placeholder) = (field.text.clone(), field.placeholder.clone());
    kept.update(cx, |kept, cx| {
        kept.typed = field.typed.clone();
        kept.input.update(cx, |input, cx| {
            if kept.text != text {
                kept.text = text.clone();
                input.set_value(text, window, cx);
            }
            if input.presentation().placeholder() != &placeholder {
                input.set_placeholder(placeholder, window, cx);
            }
        });
        kept.input.clone()
    })
}

impl RenderOnce for FormText {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = ElementId::from((self.field.id.clone(), "input"));
        let label = self.field.label.clone();
        let (field, focus) = if self.area {
            let input = kept(id, TextareaState::new, &self, window, cx);
            (TextField::area(&input, label).rows(4), input.focus_handle(cx))
        } else {
            let input = kept(id, InputState::new, &self, window, cx);
            (TextField::new(&input, label), input.focus_handle(cx))
        };
        row_focus(cx, &focus);
        let mut field = field.size(self.size).read_only(self.read_only);
        *field.field_mut() = self.field;
        field.field_mut().mark_first = self.area;
        if self.mono { field.mono() } else { field }
    }
}
