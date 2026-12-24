//! The threads the reader is in, and the messages they saved.

use gpui::{AnyElement, Context, prelude::*};
use sokkel_gpui::{Empty, MessageRow, PageHeader, col};

use super::page;
use crate::app::{Chat, Hand};
use crate::words::excerpt;

/// The latest reply first, those with replies since the reader last looked drawn unread.
pub fn threads(app: &Chat, hand: &Hand, cx: &Context<Chat>) -> Vec<AnyElement> {
    let clock = app.clock(cx);
    let threads = app.talks.my_threads();
    let head = PageHeader::new("threads", "Threads")
        .count(threads.len().to_string())
        .description("The threads you started or replied in, the latest reply first.");
    if threads.is_empty() {
        let empty = Empty::new("no-threads", "No threads").description("Reply to a message to start one.");
        return page(head, empty);
    }
    let rows = threads.iter().map(|thread| {
        let parent = thread.parent;
        let from = format!("{}, {}", app.talks.title(&parent.channel), parent.author);
        let last = thread.replies.last().unwrap_or(&parent);
        let go = hand.go(format!("c/{}/thread/{}", parent.channel, parent.id));
        MessageRow::new(
            parent.id.clone(),
            from,
            excerpt(&parent.text, 90),
            clock.listed(thread.latest()),
        )
        .snippet(format!("{}: {}", last.author, excerpt(&last.text, 120)))
        .count(thread.replies.len() + 1)
        .unread(thread.fresh(app.threads_since) > 0)
        .attachment(!parent.files.is_empty())
        .on_open(move |_, window, cx| go(window, cx))
    });
    page(head, col().children(rows))
}

/// The newest first; the star takes one off the list.
pub fn saved(app: &Chat, hand: &Hand, cx: &Context<Chat>) -> Vec<AnyElement> {
    let clock = app.clock(cx);
    let saved: Vec<_> = app.talks.said().rev().filter(|message| message.saved).collect();
    let head = PageHeader::new("saved", "Saved")
        .count(saved.len().to_string())
        .description("Messages kept for later, from any conversation.");
    if saved.is_empty() {
        let empty =
            Empty::new("none-saved", "Nothing saved").description("Save a message from its menu to find it here.");
        return page(head, empty);
    }
    let rows = saved.into_iter().map(|message| {
        let (id, star) = (message.id.clone(), message.id.clone());
        let channel = app.talks.title(&message.channel);
        MessageRow::new(
            message.id.clone(),
            message.author.clone(),
            channel,
            clock.listed(message.at),
        )
        .snippet(excerpt(&message.text, 120))
        .starred(true)
        .on_star(hand.hear(move |app, on: &bool, _, _| app.talks.change(&star, |message| message.saved = *on)))
        .attachment(!message.files.is_empty())
        .on_open(hand.press(move |app, _, cx| app.land(&id, cx)))
    });
    page(head, col().children(rows))
}
