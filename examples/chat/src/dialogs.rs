//! The questions a menu or a button asks, over the page: delete a message, a new channel, a
//! channel's topic.

use gpui::{AnyElement, SharedString, prelude::*};
use sokkel_gpui::{ConfirmDialog, DialogClose, DialogConfirm, PromptDialog, now};
use tidevann_shared::Demo as _;

use crate::app::{Asked, Chat, Hand};
use crate::words::excerpt;

pub fn draw(app: &Chat, hand: &Hand) -> Option<AnyElement> {
    let close = hand.hear(|app, _: &DialogClose, _, _| app.asked = None);
    match app.asked.clone()? {
        Asked::Remove(id) => {
            let text = excerpt(&app.talks.messages.get(&id)?.text, 80);
            let delete = hand.press(move |app, _, _| {
                app.asked = None;
                app.talks.remove(&id);
            });
            let confirm = DialogConfirm::new("Delete", delete).destructive();
            let dialog = ConfirmDialog::new("remove", "Delete the message?", confirm)
                .detail(format!("“{text}” is gone for everyone, with its replies."))
                .on_close(close);
            Some(dialog.into_any_element())
        }
        Asked::NewChannel => {
            let names = app.talks.channels.clone();
            let make = hand.hear(|app, name: &SharedString, _, cx| {
                app.asked = None;
                app.talks.add_channel(name, now(cx));
                app.go(&format!("c/{name}"));
            });
            let dialog = PromptDialog::new("new-channel", "New channel", "Name")
                .description("Everyone in Tidevann joins it.")
                .placeholder("larkspur-launch")
                .help("Lower-case letters, digits and dashes.")
                .check(move |name| crate::model::refuses(names.rows(), name))
                .submit_label("Create")
                .on_submit(make)
                .on_close(close);
            Some(dialog.into_any_element())
        }
        Asked::Topic(id) => {
            let channel = app.talks.channels.get(&id)?;
            let title = format!("Topic of {}", channel.title());
            let topic = channel.topic.clone();
            let keep = hand.hear(move |app, topic: &SharedString, _, _| {
                app.asked = None;
                app.talks
                    .change_channel(&id, |channel| channel.topic = topic.trim().to_owned());
            });
            let dialog = PromptDialog::new("topic", title, "Topic")
                .description("What the channel is for, shown in its header.")
                .default_value(topic)
                .allow_empty()
                .submit_label("Save")
                .on_submit(keep)
                .on_close(close);
            Some(dialog.into_any_element())
        }
    }
}
