//! One conversation: its header with the star, mute, the call and the views, then its messages, the
//! files shared in it, or what it keeps pinned.

use gpui::{AnyElement, Context, IntoElement, SharedString, Window, prelude::*};
use sokkel_gpui::{
    AttachmentFile, AttachmentList, AvatarSize, Button, ChannelHeader, ChatPerson, ControlSize, Conversation,
    ConversationStart, Empty, Icon, IconButton, PersonAvatar, col, icons, scroll_area, tokens,
};
use tidevann_shared::Demo as _;

use crate::app::{Asked, Chat, Hand, Shown, View};
use crate::compose::composer;
use crate::messages::Drawing;
use crate::model::{Channel, Kind, person_of};
use crate::words::typing;

pub fn draw(
    app: &mut Chat,
    id: &str,
    view: View,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Chat>,
) -> Option<AnyElement> {
    let channel = app.talks.channels.get(id)?.clone();
    let header = header(app, &channel, view, hand);
    Some(match view {
        View::Messages => talk(app, &channel, header, hand, window, cx).into_any_element(),
        View::Files => files(app, &channel, header, window, cx).into_any_element(),
        View::Pins => pins(app, &channel, header, hand, window, cx).into_any_element(),
    })
}

impl Chat {
    /// Who is typing at a place, unless the reader turned that off.
    pub fn typing(&self, place: &str) -> Option<SharedString> {
        let names = self.live.typing_at(place);
        typing(&names).filter(|_| self.prefs.typing).map(Into::into)
    }
}

fn header(app: &Chat, channel: &Channel, view: View, hand: &Hand) -> ChannelHeader {
    let path = format!("c/{}", channel.id);
    let action = |id: &'static str, icon: Icon, label: &str, pressed: bool, act: fn(&mut Chat, &str, &gpui::App)| {
        let channel = channel.id.clone();
        IconButton::new(id, icon, label.to_owned())
            .pressed(pressed)
            .on_click(hand.press(move |app, _, cx| act(app, &channel, cx)))
    };
    let (starred, muted, called) = (channel.star.is_some(), channel.muted, app.on_call(&channel.id));
    let star = if starred { "Remove the star" } else { "Star" };
    let (bell, mute) = match muted {
        true => (icons::BELL_OFF, "Unmute"),
        false => (icons::BELL, "Mute"),
    };
    let call = if called { "Back to the call" } else { "Start a call" };
    let header = match person_of(&channel.name).filter(|_| channel.direct()) {
        Some(person) => {
            let profile = hand.go(format!("people/{}", person.id));
            ChannelHeader::direct("header", ChatPerson::new(person.id), app.live.presence(person.id))
                .topic(Some(person.role.into()))
                .on_details(move |_, window, cx| profile(window, cx))
        }
        None => {
            let members = channel.members.iter().map(|id| ChatPerson::new(id.clone()));
            ChannelHeader::new("header", channel.name.clone())
                .private(channel.kind == Kind::Private)
                .topic(Some(channel.topic.clone().into()))
                .on_details(hand.press(|app, _, _| app.show_details()))
                .members(members, channel.members.len())
                .on_members(hand.press(|app, _, _| app.show_details()))
        }
    };
    let icon = |view| match view {
        View::Messages => icons::MESSAGE_SQUARE,
        View::Files => icons::FILE_TEXT,
        View::Pins => icons::PIN,
    };
    header
        .action(action("star", icons::STAR, star, starred, |app, id, _| {
            app.talks.toggle_star(id);
        }))
        .action(action("mute", bell, mute, muted, |app, id, _| {
            app.talks.change_channel(id, |channel| channel.muted = !channel.muted);
        }))
        .action(action("call", icons::PHONE, call, called, Chat::call))
        .tabs(
            View::ALL.map(|(view, id, label)| (id, label, Some(icon(view)))),
            view.id(),
        )
        .on_tab(hand.hear(move |app, view: &SharedString, _, _| {
            let rest = if view == "messages" { "" } else { view.as_ref() };
            app.go(&format!("{path}/{rest}"));
        }))
}

fn talk(
    app: &mut Chat,
    channel: &Channel,
    header: ChannelHeader,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Chat>,
) -> impl IntoElement + use<> {
    let composer = composer(app, channel, None, hand, window, cx);
    let drawing = Drawing {
        app,
        hand,
        clock: app.clock(cx),
        shown: Shown::Talk,
    };
    let start = match person_of(&channel.name).filter(|_| channel.direct()) {
        Some(person) => ConversationStart::new(person.name)
            .picture(PersonAvatar::new(person.id).size(AvatarSize::Xl).square())
            .words(format!(
                "{} This is the start of your conversation with {}.",
                person.about, person.id
            )),
        None => {
            let (about, verb) = match channel.topic.as_str() {
                "" => (format!("The start of #{}.", channel.name), "Set a topic"),
                topic => (topic.to_owned(), "Edit the topic"),
            };
            let icon = match channel.kind {
                Kind::Private => icons::LOCK,
                _ => icons::HASH,
            };
            let id = channel.id.clone();
            let edit = hand.press(move |app, _, _| app.asked = Some(Asked::Topic(id.clone())));
            ConversationStart::new(channel.name.clone())
                .icon(icon)
                .words(format!("{about} Created {}.", drawing.clock.when(channel.created)))
                .action(
                    Button::new("topic", verb)
                        .outline()
                        .size(ControlSize::Sm)
                        .on_click(edit),
                )
        }
    };
    let days = drawing.days(&app.talks.column(&channel.id));
    Conversation::new(channel.id.clone())
        .header(header)
        .typing(app.typing(&channel.id))
        .composer(composer)
        .child(start)
        .children(days)
}

/// Every file shared in the conversation, the newest first, with who shared it and when.
fn files(
    app: &Chat,
    channel: &Channel,
    header: ChannelHeader,
    window: &mut Window,
    cx: &mut Context<Chat>,
) -> impl IntoElement + use<> {
    let (t, clock) = (tokens(window, cx), app.clock(cx));
    let said = app.talks.said().rev().filter(|message| message.channel == channel.id);
    let files: Vec<AttachmentFile> = said
        .flat_map(|message| message.files.iter().rev().map(move |file| (message, file)))
        .map(|(message, file)| {
            let by = format!(
                "{}, shared by {} {}",
                file.detail,
                message.author,
                clock.when(message.at)
            );
            let card = AttachmentFile::new(file.id.clone(), file.name.clone()).detail(by);
            match file.picture() {
                Some(picture) => card.image(picture),
                None => card,
            }
        })
        .collect();
    let content = match files.is_empty() {
        true => Empty::new("no-files", "No files")
            .description("Files shared here are listed here. Attach one from the composer.")
            .into_any_element(),
        false => AttachmentList::new("files", files).into_any_element(),
    };
    let area = scroll_area("files-area", window, cx, |area| {
        area.p(t.density("chat-inset")).child(content)
    });
    col().size_full().min_h_0().child(header).child(area)
}

/// The messages the conversation keeps pinned, the oldest first.
fn pins(
    app: &Chat,
    channel: &Channel,
    header: ChannelHeader,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Chat>,
) -> impl IntoElement + use<> {
    let drawing = Drawing {
        app,
        hand,
        clock: app.clock(cx),
        shown: Shown::Pins,
    };
    let said = app.talks.said();
    let pinned = said.filter(|message| message.channel == channel.id && message.pinned);
    let mut pinned: Vec<AnyElement> = pinned
        .map(|message| drawing.message(message).into_any_element())
        .collect();
    if pinned.is_empty() {
        let empty = Empty::new("no-pins", "Nothing pinned").description("Pin a message from its menu to keep it here.");
        pinned.push(empty.into_any_element());
    }
    let area = scroll_area("pins-area", window, cx, |area| area.py(gpui::px(12.0)).children(pinned));
    col().size_full().min_h_0().child(header).child(area)
}
