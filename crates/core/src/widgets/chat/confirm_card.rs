//! Confirm card (sokkel-ui `ConfirmCard`): an action of an assistant that waits until a person approves or denies it.

use std::rc::Rc;

use gpui::{App, ClickEvent, ElementId, SharedString, Window, div, prelude::*, px};
use serde_json::Value;

use super::tool_calls::{call_words, payload_text};
use super::trace::Fold;
use super::writing::Press;
use super::{CodeBlock, CodeLanguage};
use crate::{Button, ControlSize, TextExt, TextRole, Weight, col, icons, row, spoken, tokens, word};

/// The result of a change that waits for approval.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConfirmState {
    /// It waits for an answer.
    #[default]
    Pending,
    Approved,
    Denied,
    /// Nobody answered in time, which denies the change.
    Expired,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConfirmLook {
    /// A small box in the warning color, among other lines.
    #[default]
    Warning,
    /// A card of its own below a heading.
    Card,
    /// The last part of the card that contains it.
    Section,
}

/// The action and the call that does it, with Approve and Deny while it waits. After the answer, the card shows the
/// answer.
///
/// The app must not do the action until `on_approve` is called. The call is model output, so its line is a short form,
/// and the text that opens from it has a limit.
#[derive(IntoElement)]
pub struct ConfirmCard {
    id: ElementId,
    action: SharedString,
    tool: SharedString,
    args: Option<Rc<Value>>,
    state: ConfirmState,
    look: ConfirmLook,
    details: bool,
    approve: Option<Press>,
    deny: Option<Press>,
}

impl ConfirmCard {
    /// `action` tells plainly what an approval does, "Delete the job sync-inventory". `tool` is the tool's own name.
    pub fn new(id: impl Into<ElementId>, action: impl Into<SharedString>, tool: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            action: action.into(),
            tool: tool.into(),
            args: None,
            state: ConfirmState::default(),
            look: ConfirmLook::default(),
            details: false,
            approve: None,
            deny: None,
        }
    }

    pub fn args(mut self, args: impl Into<Value>) -> Self {
        self.args = Some(Rc::new(args.into()));
        self
    }

    pub fn state(mut self, state: ConfirmState) -> Self {
        self.state = state;
        self
    }

    pub fn look(mut self, look: ConfirmLook) -> Self {
        self.look = look;
        self
    }

    /// Folds the call behind View change, which opens all of it.
    pub fn details(mut self) -> Self {
        self.details = true;
        self
    }

    pub fn on_approve(mut self, approve: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.approve = Some(Rc::new(approve));
        self
    }

    pub fn on_deny(mut self, deny: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.deny = Some(Rc::new(deny));
        self
    }

    /// Whether it still waits.
    pub(super) fn waits(&self) -> bool {
        self.state == ConfirmState::Pending
    }
}

impl RenderOnce for ConfirmCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        window.with_id(self.id.clone(), |window| self.drawn(window, cx))
    }
}

impl ConfirmCard {
    fn change(&self, window: &mut Window, cx: &mut App) -> gpui::Div {
        let t = tokens(window, cx);
        let call = call_words(&self.tool, self.args.as_deref(), 4, &t).text_color(t.color("muted-foreground"));
        if !self.details {
            return call;
        }
        let own = window.use_keyed_state("open", cx, |_, _| false);
        let open = *own.read(cx);
        let content = open.then(|| {
            let args = self.args.as_ref().map(|args| {
                let text = payload_text("args-text", args, window, cx);
                CodeBlock::new("args", text).language(CodeLanguage::Json).small()
            });
            col()
                .min_w_0()
                .gap(px(8.0))
                .child(call)
                .children(args)
                .into_any_element()
        });
        let words = word(cx, "confirm.details");
        let line = div().min_w_0().truncate().child(words.clone());
        let fold = Fold::new("details", words, line, content).on_press(move |_, _, cx| {
            own.update(cx, |own, cx| {
                *own = !open;
                cx.notify();
            })
        });
        div().min_w_0().child(fold)
    }

    fn drawn(self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let (waits, look) = (self.waits(), self.look);
        let headed = look != ConfirmLook::Warning;
        let quiet = t.color("muted-foreground");
        let mark = |ink: &str| {
            icons::SHIELD_ALERT
                .size(px(16.0))
                .ink(if waits { t.color(ink) } else { quiet })
        };
        let action = div().min_w_0().weight(&t, Weight::Medium).child(self.action.clone());
        let head = match headed {
            true => col()
                .gap(px(4.0))
                .child(
                    row().gap(px(8.0)).child(mark("warning-ink")).child(
                        div()
                            .text_role(&t, TextRole::Xs)
                            .weight(&t, Weight::Medium)
                            .text_color(if waits { t.color("warning-ink") } else { quiet })
                            .child(word(cx, "confirm.heading")),
                    ),
                )
                .child(action),
            false => row()
                .items_start()
                .gap(px(8.0))
                .child(div().flex_none().mt(px(2.0)).child(mark("warning")))
                .child(action.flex_1()),
        };
        let change = self.change(window, cx);
        let size = if headed { ControlSize::Md } else { ControlSize::Sm };
        let answers = waits.then(|| {
            let answer = |id: &'static str, label: &str, press: Option<Press>| {
                Button::new(id, word(cx, label))
                    .size(size)
                    .when_some(press, |button, press| {
                        button.on_click(move |event, window, cx| press(event, window, cx))
                    })
            };
            row()
                .flex_wrap()
                .gap(px(8.0))
                .child(answer("approve", "confirm.approve", self.approve.clone()))
                .child(answer("deny", "confirm.deny", self.deny.clone()).outline())
        });
        let outcome = match self.state {
            ConfirmState::Pending => None,
            ConfirmState::Approved => Some("confirm.approved"),
            ConfirmState::Denied => Some("confirm.denied"),
            ConfirmState::Expired => Some("confirm.expired"),
        };
        let outcome = outcome.map(|outcome| word(cx, outcome));
        // it is there while the answer is waited for, so that the answer is heard as it comes
        let told = spoken("outcome", outcome.clone().unwrap_or_default()).changes();
        let told = match outcome {
            Some(outcome) => div()
                .text_role(&t, TextRole::Xs)
                .text_color(quiet)
                .child(told.around(outcome))
                .into_any_element(),
            None => told.into_any_element(),
        };
        let gap = px(if headed { 12.0 } else { 8.0 });
        let under = col()
            .min_w_0()
            .gap(gap)
            .when(!headed, |el| el.pl(px(24.0)))
            .child(change)
            .children(answers)
            .child(told);
        let card = col()
            .id(self.id)
            .w_full()
            .min_w_0()
            .gap(gap)
            .text_role(&t, TextRole::Sm);
        match look {
            ConfirmLook::Section => card.border_t_1().border_color(t.color("border")).pt(px(16.0)),
            ConfirmLook::Card => card
                .rounded(t.radius("surface"))
                .border_1()
                .border_color(t.color(if waits { "border-strong" } else { "border" }))
                .bg(t.color("card"))
                .p(px(16.0)),
            ConfirmLook::Warning => card
                .rounded(t.radius("surface"))
                .border_1()
                .border_color(if waits {
                    t.color_at("warning", 0.5)
                } else {
                    t.color("border")
                })
                .bg(if waits {
                    t.color_at("warning", 0.1)
                } else {
                    t.color("card")
                })
                .px(px(12.0))
                .py(px(10.0)),
        }
        .child(head)
        .child(under)
    }
}
