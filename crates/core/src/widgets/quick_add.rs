//! Quick add (sokkel-ui `QuickAdd`): the field at the top of a list that adds a row. It then becomes empty for the next
//! one.

use std::rc::Rc;

use gpui::{
    App, ElementId, Entity, Focusable as _, KeyDownEvent, Role, SharedString, Subscription, Window, div, prelude::*, px,
};
use gpui_base::input::{Enter, Input};

use super::field::{Field, halo};
use crate::{
    ControlSize, Icon, InputEvent, InputState, Issue, TextExt, TextRole, icons, name_input, probe, row, spinner,
    style_input, tokens, word,
};

struct Adding {
    refusal: Option<SharedString>,
    /// What was typed is with the app, which has not answered.
    sent: bool,
    /// Something was typed since, so what was refused is no longer what stands here.
    typed: bool,
    _heard: Subscription,
}

/// The field. The app keeps the text in an [`InputState`]. Enter, or the button at the end, calls `on_add` with the
/// text, and the field becomes empty. If the app needs time, the field becomes empty when `adding` ends. If the app
/// sets `refused`, or `check` refuses the text, the text stays, and the mark at the end has the reason.
#[derive(IntoElement)]
pub struct QuickAdd {
    state: Entity<InputState>,
    placeholder: Option<SharedString>,
    icon: Icon,
    adding: bool,
    disabled: bool,
    refused: Option<SharedString>,
    check: Option<Rc<dyn Fn(&str) -> Option<SharedString>>>,
    add: Option<Rc<dyn Fn(&SharedString, &mut Window, &mut App)>>,
}

impl QuickAdd {
    pub fn new(state: &Entity<InputState>) -> Self {
        Self {
            state: state.clone(),
            placeholder: None,
            icon: icons::PLUS,
            adding: false,
            disabled: false,
            refused: None,
            check: None,
            add: None,
        }
    }

    /// The text in the empty field, which is also its name for a screen reader.
    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = icon;
        self
    }

    /// The app adds the text now. The text stays, read only.
    pub fn adding(mut self, adding: bool) -> Self {
        self.adding = adding;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Why the app refused the last text. Set it to `None` again when another text is added.
    pub fn refused(mut self, why: impl Into<Option<SharedString>>) -> Self {
        self.refused = why.into();
        self
    }

    /// Why a text is refused, before the app gets it.
    pub fn check<W: Into<SharedString>>(mut self, check: impl Fn(&str) -> Option<W> + 'static) -> Self {
        self.check = Some(Rc::new(move |text| check(text).map(Into::into)));
        self
    }

    /// Called with the text to add, without spaces at its ends and never empty.
    pub fn on_add(mut self, add: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.add = Some(Rc::new(add));
        self
    }
}

impl RenderOnce for QuickAdd {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let input = self.state;
        let words = self.placeholder.unwrap_or_else(|| word(cx, "quickAdd.placeholder"));
        let id = ElementId::from(("quick-add", input.entity_id()));
        let own = window.use_keyed_state((id.clone(), "adding"), cx, |_, cx| Adding {
            refusal: None,
            sent: false,
            typed: false,
            _heard: cx.subscribe(&input, |own: &mut Adding, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    (own.refusal, own.typed) = (None, true);
                    cx.notify();
                }
            }),
        });
        if own.read(cx).sent && !self.adding {
            own.update(cx, |own, _| own.sent = false);
            if self.refused.is_none() {
                input.update(cx, |input, cx| input.set_value("", window, cx));
            }
        }
        let refusal = {
            let own = own.read(cx);
            let refused = self.refused.filter(|_| !own.typed && !self.adding);
            own.refusal.clone().or(refused)
        };

        let faint = t.color("faint");
        let paint = crate::Paint {
            ink: Some(t.color("foreground")),
            placeholder: Some(faint),
            ..Default::default()
        };
        style_input(&input, paint, &t, cx);
        name_input(&input, Role::TextInput, words.clone(), cx);
        input.update(cx, |input, cx| {
            input.set_disabled(self.disabled, cx);
            input.set_readonly(self.adding, cx);
            input.set_placeholder(words.clone(), window, cx);
        });
        let text = input.read(cx).value();
        let focused = input.focus_handle(cx).is_focused(window);
        let shut = self.disabled || self.adding;

        let add = {
            let (input, own, check, tell) = (input.clone(), own.clone(), self.check, self.add);
            move |window: &mut Window, cx: &mut App| {
                let wanted = SharedString::from(input.read(cx).value().trim().to_owned());
                if wanted.is_empty() || shut {
                    return;
                }
                let refusal = check.as_ref().and_then(|check| check(&wanted));
                own.update(cx, |own, cx| {
                    (own.sent, own.typed) = (refusal.is_none(), false);
                    own.refusal = refusal.clone();
                    cx.notify();
                });
                if let Some(tell) = tell.as_ref().filter(|_| refusal.is_none()) {
                    tell(&wanted, window, cx);
                }
            }
        };
        let empties = {
            let (input, own, adding) = (input.clone(), own.clone(), self.adding);
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                if event.keystroke.key != "escape" || adding {
                    return;
                }
                cx.stop_propagation();
                if input.read(cx).value().is_empty() {
                    window.blur(cx);
                } else {
                    input.update(cx, |input, cx| input.set_value("", window, cx));
                    // a text set by hand tells no change
                    own.update(cx, |own, cx| {
                        (own.refusal, own.typed) = (None, true);
                        cx.notify();
                    });
                }
            }
        };

        let radius = t.radius("control");
        let edge = t.color(match () {
            () if refusal.is_some() => "critical",
            () if focused => "ring",
            () => "input",
        });
        let entered = add.clone();
        let end = match refusal {
            _ if self.adding => Some(
                div()
                    .text_color(t.color("muted-foreground"))
                    .child(spinner("spinner", px(14.0)))
                    .into_any_element(),
            ),
            Some(why) => {
                let mut mark = Field::new((id.clone(), "refused"), words.clone());
                mark.issues.push(Issue::critical(why));
                mark.issue_open = Some(true);
                Some(mark.mark(t.density("control-sm"), &t).into_any_element())
            }
            None if !text.trim().is_empty() => {
                let name = word(cx, "quickAdd.add");
                let press = row()
                    .id("add")
                    .role(Role::Button)
                    .aria_label(name.clone())
                    .relative()
                    .flex_none()
                    .justify_center()
                    .size(px(20.0))
                    .rounded(t.length("radius-sm"))
                    .cursor_pointer()
                    .text_color(faint)
                    .hover(|button| button.text_color(t.color("foreground")))
                    .child(icons::CORNER_DOWN_LEFT.size(px(14.0)))
                    .child(probe(name))
                    .on_click(move |_, window, cx| add(window, cx));
                Some(press.into_any_element())
            }
            None => None,
        };
        row()
            .id(id)
            .relative()
            .w_full()
            .min_w_0()
            .h(t.target(ControlSize::Md.height(&t)))
            .px(px(10.0))
            .gap(px(8.0))
            .border_1()
            .border_color(edge)
            .rounded(radius)
            .bg(t.color("field"))
            .text_role(&t, TextRole::Body)
            .text_size(px(t.typed(TextRole::Body).size))
            .when(focused, |field| field.child(halo(edge, px(1.0), radius)))
            .when(self.disabled, |field| field.opacity(t.number("disabled-opacity")))
            .capture_action(move |_: &Enter, window, cx| {
                cx.stop_propagation();
                entered(window, cx);
            })
            .on_key_down(empties)
            .child(self.icon.size(px(16.0)).ink(faint))
            .child(div().flex_1().min_w_0().child(Input::new(&input)))
            .children(end)
            .child(probe(words))
    }
}
