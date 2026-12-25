//! An input a part keeps for itself from frame to frame, where the text is its own value.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Entity, Role, SharedString, Subscription, Window, div, prelude::*, px};
use gpui_base::input::{Input, InputEvent, InputState};

use crate::{Paint, Tokens};

type Heard = Rc<dyn Fn(&InputEvent, &Entity<InputState>, &mut Window, &mut App)>;

struct Line {
    input: Entity<InputState>,
    heard: Heard,
    _heard: Subscription,
}

/// The input kept under `id`; `heard` is told what happens in it, as given in the last frame.
pub(crate) fn line(
    id: impl Into<ElementId>,
    heard: impl Fn(&InputEvent, &Entity<InputState>, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Entity<InputState> {
    let heard: Heard = Rc::new(heard);
    let line = {
        let heard = heard.clone();
        window.use_keyed_state(id, cx, |window, cx| {
            let input = cx.new(|cx| InputState::new(window, cx));
            let told = cx.subscribe_in(&input, window, |line: &mut Line, input, event, window, cx| {
                line.heard.clone()(event, input, window, cx);
            });
            Line {
                input,
                heard,
                _heard: told,
            }
        })
    };
    line.update(cx, |line, _| {
        line.heard = heard;
        line.input.clone()
    })
}

/// Writes `text` in the input when it says something else.
pub(crate) fn write(input: &Entity<InputState>, text: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    let text = text.into();
    if input.read(cx).value() != text {
        input.update(cx, |input, cx| input.set_value(text, window, cx));
    }
}

/// The room a bare input of text this large asks for where nothing says how wide it is, such as at
/// the end of a setting's row: twenty letters, as a browser's does. It draws nothing and gives way.
pub(crate) fn twenty_letters(size: f32) -> impl IntoElement {
    div().h_0().w(px(size * 11.5))
}

/// The input, or while its field is shut its text alone in `paint`: gpui-base keeps an input it has
/// disabled in the tab order, where the keys still reach the part around it.
pub(crate) fn input_or_text(
    input: &Entity<InputState>,
    label: &SharedString,
    shut: bool,
    paint: Paint,
    t: &Tokens,
    cx: &App,
) -> AnyElement {
    if !shut {
        return Input::new(input).into_any_element();
    }
    let state = input.read(cx);
    let masked = state.presentation().is_masked();
    let text = match masked {
        true => "\u{2022}".repeat(state.value().chars().count()).into(),
        false => state.value(),
    };
    let empty = text.is_empty();
    let ink = match empty {
        true => paint.placeholder.unwrap_or(t.color("muted-foreground")),
        false => paint.ink.unwrap_or(t.color("foreground")),
    };
    div()
        .id("shut")
        .role(Role::TextInput)
        .aria_label(label.clone())
        .when(!masked, |s| s.aria_value(text.clone()))
        .w_full()
        .truncate()
        .text_color(ink)
        .child(match empty {
            true => state.presentation().placeholder().clone(),
            false => text,
        })
        .into_any_element()
}
