//! What is written at a conversation's foot or a thread's. Each place keeps its own draft, files
//! and all, while the app is open.

use gpui::{Context, Entity, SharedString, Window, prelude::*};
use sokkel_gpui::{ComposerMentions, ComposerState, EmojiPicker, MessageComposer, MessageDraft, Toast, ToastKind, now};

use crate::app::{Chat, Hand};
use crate::live::thread_place;
use crate::model::{Channel, ME, Message, SharedFile, mentionable};

pub struct Draft {
    state: Entity<ComposerState>,
    /// A thread's reply goes to the conversation too.
    also: bool,
}

/// The composer: Enter sends, `@` suggests the teammates, and the files attached, pasted or dropped
/// wait in it until they are sent with what is written.
pub fn composer(
    app: &mut Chat,
    channel: &Channel,
    parent: Option<&str>,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Chat>,
) -> MessageComposer {
    let place = parent.map_or(channel.id.clone(), thread_place);
    let draft = app.drafts.entry(place.clone()).or_insert_with(|| Draft {
        state: cx.new(|cx| ComposerState::new(window, cx)),
        also: false,
    });
    let people = mentionable().into_iter().filter(|person| person.id != ME);
    let to = Message {
        channel: channel.id.clone(),
        author: ME.to_owned(),
        parent: parent.map(str::to_owned),
        ..Message::default()
    };
    let send = hand.hear({
        let place = place.clone();
        move |app, sent: &MessageDraft, window, cx| app.send(&place, to.clone(), sent, window, cx)
    });
    let placeholder = match parent {
        Some(_) => "Reply".to_owned(),
        None => format!("Message {}", channel.title()),
    };
    let composer = MessageComposer::new(&draft.state)
        .placeholder(placeholder)
        .hold_files()
        .emoji(EmojiPicker::new("emoji"))
        .mentions(ComposerMentions::new(people))
        .default_formatting(parent.is_none() && app.prefs.formatting)
        .on_pick_error(|why: &SharedString, window, cx| {
            Toast::new("Not attached")
                .kind(ToastKind::Error)
                .description(why.clone())
                .show(window, cx);
        })
        .on_send(send);
    if parent.is_none() || channel.direct() {
        return composer;
    }
    composer.also_send(
        channel.title(),
        draft.also,
        hand.hear(move |app, also: &bool, _, _| {
            if let Some(draft) = app.drafts.get_mut(&place) {
                draft.also = *also;
            }
        }),
    )
}

impl Chat {
    fn send(&mut self, place: &str, to: Message, sent: &MessageDraft, window: &mut Window, cx: &mut Context<Self>) {
        let text = sent.text.trim().to_owned();
        if text.is_empty() && sent.files.is_empty() {
            return;
        }
        let (at, mut also) = (now(cx), false);
        if let Some(draft) = self.drafts.get(place) {
            also = draft.also;
            draft.state.update(cx, |state, cx| state.clear(window, cx));
        }
        let files = sent.files.iter().enumerate();
        let files = files
            .map(|(index, file)| SharedFile::brought(format!("f-{at}-{index}"), file))
            .collect();
        self.post(Message {
            at,
            text,
            also,
            files,
            ..to
        });
    }
}
