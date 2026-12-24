//! The call the reader is on.

use gpui::{AnyElement, Context, prelude::*};
use sokkel_gpui::{Button, CallBar, CallStage, CallTile, Empty, PageHeader, kind_of, now};

use super::page;
use crate::app::{Chat, Hand};
use crate::live::set;
use crate::model::{ME, full_name};

/// A tile for each person on it in their own color, a ring around whoever speaks, muted and raised
/// hands marked as they change, and the call bar to mute, raise a hand and leave.
pub fn draw(app: &Chat, hand: &Hand, cx: &Context<Chat>) -> Vec<AnyElement> {
    let Some(call) = &app.live.call else {
        let go = hand.go("c/general");
        let open = Button::new("open", "Open #general")
            .outline()
            .on_click(move |_, window, cx| go(window, cx));
        let empty = Empty::new("no-call", "No call")
            .description("Start one from a conversation’s header or a person’s profile.")
            .action(open);
        return vec![empty.into_any_element()];
    };
    let people = [ME].into_iter().chain(call.joined.iter().map(String::as_str));
    let tiles = people.map(|id| {
        CallTile::new(full_name(id))
            .color(kind_of(id))
            .muted(call.muted.contains(id))
            .hand_raised(call.hands.contains(id))
            .speaking(call.speaking.as_deref() == Some(id))
    });
    let mine = |put: fn(&mut crate::live::Call, bool)| {
        hand.hear(move |app, on: &bool, _, _| {
            if let Some(call) = &mut app.live.call {
                put(call, *on);
            }
        })
    };
    let bar = CallBar::new("bar")
        .microphone(
            call.muted.contains(ME),
            mine(|call, muted| set(&mut call.muted, ME, muted)),
        )
        .hand(
            call.hands.contains(ME),
            mine(|call, raised| set(&mut call.hands, ME, raised)),
        )
        .on_leave(hand.press(|app, _, cx| app.leave_call(cx)))
        .shortcuts();
    let mut head = PageHeader::new("call", format!("Call in {}", app.talks.title(&call.channel))).count(format!(
        "{}, {} on the call",
        call.length(now(cx)),
        call.joined.len() + 1
    ));
    if call.joined.is_empty() {
        head = head.description("Waiting for the others to join.");
    }
    page(head, CallStage::new("stage", tiles).bar(bar))
}
