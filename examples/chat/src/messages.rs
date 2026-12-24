//! One message with everything it does, and a conversation's messages under their days.

use gpui::{AnyElement, App, ClipboardItem, SharedString, prelude::*};
use sokkel_gpui::{
    ChatDay, ChatEdit, ChatFile, ChatMessage, ChatNewDivider, ChatPerson, ChatThread, EmojiPicker, MarkdownView,
    MenuItem, PickedEmoji, Reaction, ReactionBar, Toast, now,
};
use tidevann_shared::Demo as _;

use crate::app::{Asked, Chat, Hand, Shown};
use crate::model::{ME, Message, mentionable};
use crate::words::Clock;

/// What a list of messages is drawn with.
pub struct Drawing<'a> {
    pub app: &'a Chat,
    pub hand: &'a Hand,
    pub clock: Clock,
    pub shown: Shown,
}

/// The replies under a message, folded into its thread line; none when it has none.
fn thread_of(message: &Message, app: &Chat, clock: &Clock) -> Option<ChatThread> {
    let replies = app.talks.replies(&message.id);
    let last = clock.when(replies.last()?.at);
    let mut people: Vec<&str> = Vec::new();
    for reply in replies.iter().rev() {
        if !people.contains(&reply.author.as_str()) {
            people.push(&reply.author);
        }
    }
    let people = people.into_iter().map(|who| ChatPerson::new(who.to_owned()));
    Some(ChatThread::new(replies.len(), people, last))
}

/// Whether a message runs on from the one before it: the same author, the same day, within five
/// minutes.
fn runs_on(before: &Message, message: &Message, clock: &Clock) -> bool {
    before.author == message.author
        && message.at - before.at < 5 * 60_000
        && clock.zone.day_at(before.at) == clock.zone.day_at(message.at)
}

impl Drawing<'_> {
    /// Its author opens their profile, as a mention opens the person's; its menu copies, saves, pins
    /// and marks unread, and edits and deletes the reader's own.
    pub fn message(&self, message: &Message) -> ChatMessage {
        let (app, hand) = (self.app, self.hand);
        let id = message.id.clone();
        let mentions = hand.hear(|app, who: &SharedString, _, _| app.go(&format!("people/{who}")));
        let body = MarkdownView::new("text", message.text.clone())
            .mentions(mentionable(), Some(ME.into()))
            .on_mention(mentions);
        let author = format!("people/{}", message.author);
        let landed = app.live.landed.as_ref().is_some_and(|(landed, _)| *landed == id);
        let editing = app.editing.as_ref() == Some(&(id.clone(), self.shown));
        let files = message.files.iter().map(|file| {
            ChatFile::new(file.id.clone(), file.name.clone())
                .detail(file.detail.clone())
                .picture(file.picture())
        });
        let reactions = message.reactions.iter().map(|given| Reaction {
            id: given.emoji.clone().into(),
            label: format!("{}: {}", given.name, given.by.join(", ")).into(),
            count: given.by.len() as i64,
            mine: given.by.iter().any(|who| who == ME),
        });
        let toggle = hand.hear({
            let id = id.clone();
            move |app, emoji: &SharedString, _, _| {
                let given = app.talks.messages.get(&id).into_iter().flat_map(|one| &one.reactions);
                let name = given
                    .filter(|one| *one.emoji == **emoji)
                    .map(|one| one.name.clone())
                    .next();
                let name = name.unwrap_or_else(|| emoji.to_string());
                app.talks.toggle_reaction(&id, ME, emoji, &name);
            }
        });
        let react = hand.hear({
            let id = id.clone();
            move |app, picked: &PickedEmoji, _, _| {
                app.talks.toggle_reaction(&id, ME, &picked.emoji, &picked.name);
            }
        });
        ChatMessage::new(id, message.author.clone(), self.clock.time(message.at), body)
            .time_title(self.clock.full(message.at))
            .on_author(hand.press(move |app, _, _| app.go(&author)))
            .when_some(message.edited, |row, at| {
                row.edited(SharedString::from(self.clock.when(at)))
            })
            .editing(editing.then(|| self.edit(message)))
            .reveal(landed)
            .files(files)
            .reactions(reactions)
            .on_toggle(toggle)
            .on_react(react)
            .reaction_bar(ReactionBar::new("bar").picker(EmojiPicker::new("emoji")))
            .menu(self.menu(message))
    }

    fn edit(&self, message: &Message) -> ChatEdit {
        let id = message.id.clone();
        let save = self.hand.hear(move |app, text: &SharedString, _, cx| {
            app.editing = None;
            let (text, at) = (text.trim().to_owned(), now(cx));
            app.talks.change(&id, |message| {
                if message.text != text {
                    (message.text, message.edited) = (text, Some(at));
                }
            });
        });
        ChatEdit::new(
            message.text.clone(),
            save,
            self.hand.act(|app, _, _| app.editing = None),
        )
    }

    fn menu(&self, message: &Message) -> Vec<MenuItem> {
        let hand = self.hand;
        let change = |label: &'static str, change: fn(&mut Message)| {
            let id = message.id.clone();
            MenuItem::action(label, hand.press(move |app, _, _| app.talks.change(&id, change)))
        };
        let copied = message.text.clone();
        let copy = MenuItem::action("Copy text", move |_, window, cx: &mut App| {
            cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
            Toast::new("Copied the text").show(window, cx);
        });
        let saved = if message.saved {
            "Remove from saved"
        } else {
            "Save for later"
        };
        let pinned = if message.pinned {
            "Unpin"
        } else {
            "Pin to the conversation"
        };
        let mut items: Vec<MenuItem> = vec![
            copy.into(),
            change(saved, |message| message.saved = !message.saved).into(),
            change(pinned, |message| message.pinned = !message.pinned).into(),
        ];
        if self.shown == Shown::Talk {
            let message = message.clone();
            let mark = hand.press(move |app, _, _| app.mark_unread(&message));
            items.push(MenuItem::action("Mark unread", mark).into());
        }
        if message.mine() {
            let (id, shown) = (message.id.clone(), self.shown);
            let edit = hand.press(move |app, _, _| app.editing = Some((id.clone(), shown)));
            let id = message.id.clone();
            let remove = hand.press(move |app, _, _| app.asked = Some(Asked::Remove(id.clone())));
            items.extend([
                MenuItem::Separator,
                MenuItem::action("Edit message", edit).into(),
                MenuItem::action("Delete message", remove).destructive().into(),
            ]);
        }
        items
    }

    /// Messages under their days, each run of one author's drawn as one, and in a conversation the
    /// line where the unread ones began and the way to each thread.
    pub fn days(&self, list: &[&Message]) -> Vec<ChatDay> {
        let read = self.app.read_at_open;
        let talk = self.shown == Shown::Talk;
        let fresh = |message: &&&Message| talk && message.at > read && !message.mine();
        let first_new = list.iter().find(fresh).map(|message| &message.id);
        let open = self.app.thread().map(|thread| &thread.id).filter(|_| talk);
        let mut days: Vec<(SharedString, Vec<AnyElement>)> = Vec::new();
        for (index, message) in list.iter().enumerate() {
            let label = self.clock.day(message.at);
            if days.last().is_none_or(|(last, _)| *last != label) {
                days.push((label.into(), Vec::new()));
            }
            let is_new = first_new == Some(&message.id);
            let before = index.checked_sub(1).map(|before| list[before]);
            let continues = before.is_some_and(|before| runs_on(before, message, &self.clock));
            let mut drawn = self
                .message(message)
                .continued(!is_new && continues)
                .highlighted(open == Some(&message.id));
            if talk {
                let parent = message.parent.as_ref().unwrap_or(&message.id);
                let path = format!("c/{}/thread/{parent}", message.channel);
                let open = self.hand.go(path);
                let reply = open.clone();
                let thread = message
                    .parent
                    .is_none()
                    .then(|| thread_of(message, self.app, &self.clock));
                drawn = drawn
                    .thread(thread.flatten(), move |_, window, cx| open(window, cx))
                    .on_reply(move |_, window, cx| reply(window, cx));
            }
            let Some((_, rows)) = days.last_mut() else {
                continue;
            };
            if is_new {
                rows.push(ChatNewDivider::new().into_any_element());
            }
            rows.push(drawn.into_any_element());
        }
        let day = |(label, rows): (SharedString, Vec<AnyElement>)| ChatDay::new(label).children(rows);
        days.into_iter().map(day).collect()
    }
}
