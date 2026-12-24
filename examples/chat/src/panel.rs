//! The side panel: a thread, and a channel's details.

use gpui::{Context, IntoElement, Window, prelude::*, px};
use sokkel_gpui::{
    Button, ControlSize, DescriptionList, Fact, PaneTab, PanelSection, ProfileRow, SidePanel, ThreadView, col, icons,
    kind_of,
};

use crate::app::{Asked, Chat, Hand, Place, Shown, View};
use crate::compose::composer;
use crate::live::thread_place;
use crate::messages::Drawing;
use crate::model::{Channel, Kind, Message, full_name, person_of};

/// What the panel holds beside the open conversation; none where it has nothing to show.
pub fn draw(app: &mut Chat, hand: &Hand, window: &mut Window, cx: &mut Context<Chat>) -> Option<SidePanel> {
    let Place::Talk {
        view: View::Messages, ..
    } = app.place()
    else {
        return None;
    };
    let channel = app.open()?.clone();
    let mut tabs = Vec::new();
    if let Some(parent) = app.thread().cloned() {
        let thread = thread(app, &channel, &parent, hand, window, cx);
        tabs.push(
            PaneTab::new("thread", "Thread")
                .icon(icons::MESSAGE_SQUARE)
                .content(thread),
        );
    }
    if app.details && !channel.direct() {
        let details = details(app, &channel, hand, cx);
        tabs.push(PaneTab::new("details", "Details").icon(icons::INFO).content(details));
    }
    let both = tabs.len() > 1;
    // with one of them there is nothing to choose
    let shown = both.then(|| app.panel_tab.clone());
    (!tabs.is_empty()).then(|| {
        SidePanel::new("panel", tabs)
            .value(shown)
            .on_change(hand.hear(|app, tab: &gpui::SharedString, _, _| app.panel_tab = tab.clone()))
            .default_size(px(384.0))
    })
}

/// The message it started from, the replies, and a reply box that can send to the conversation too.
fn thread(
    app: &mut Chat,
    channel: &Channel,
    parent: &Message,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Chat>,
) -> impl IntoElement + use<> {
    let composer = composer(app, channel, Some(&parent.id), hand, window, cx);
    let drawing = Drawing {
        app,
        hand,
        clock: app.clock(cx),
        shown: Shown::Thread,
    };
    ThreadView::new(drawing.message(parent))
        .typing(app.typing(&thread_place(&parent.id)))
        .composer(composer)
        .children(drawing.days(&app.talks.replies(&parent.id)))
}

/// A channel's topic, when it began, and its members.
fn details(app: &Chat, channel: &Channel, hand: &Hand, cx: &Context<Chat>) -> impl IntoElement + use<> {
    let id = channel.id.clone();
    let edit = hand.press(move |app, _, _| app.asked = Some(Asked::Topic(id.clone())));
    let topic = match channel.topic.as_str() {
        "" => "None yet",
        topic => topic,
    };
    let kind = match channel.kind {
        Kind::Private => "Private channel",
        _ => "Channel",
    };
    let facts = [
        Fact::new("Topic", topic.to_owned()),
        Fact::new("Kind", kind),
        Fact::new("Created", app.clock(cx).when(channel.created)),
    ];
    let members = channel.members.iter().map(|id| {
        let go = hand.go(format!("people/{id}"));
        ProfileRow::new(id.clone(), full_name(id))
            .color(kind_of(id))
            .presence(app.live.presence(id))
            .detail(person_of(id).map(|person| person.role.into()))
            .on_open(move |_, window, cx| go(window, cx))
    });
    let about = PanelSection::new("About")
        .action(
            Button::new("edit-topic", "Edit")
                .ghost()
                .size(ControlSize::Sm)
                .on_click(edit),
        )
        .child(DescriptionList::new(facts).small());
    let title = format!("Members, {}", channel.members.len());
    let members = PanelSection::new(title)
        .last(true)
        .child(col().gap(px(12.0)).children(members));
    col().child(about).child(members)
}
