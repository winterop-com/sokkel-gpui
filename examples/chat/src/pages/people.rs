//! Everyone in the workspace, and one of them.

use gpui::{AnyElement, Context, prelude::*, px};
use sokkel_gpui::dates::clock_time;
use sokkel_gpui::{
    Button, ControlSize, DescriptionList, Fact, LinkedText, MessageRow, PageHeader, Presence, ProfileRow, Section,
    Zone, col, icons, kind_of, row,
};

use super::page;
use crate::app::{Chat, Hand};
use crate::model::{ME, PEOPLE, Person, full_name};
use crate::words::excerpt;

/// Opens the conversation with a person.
fn message(person: &Person, hand: &Hand) -> Button {
    let go = hand.go(format!("c/dm-{}", person.id));
    Button::new("message", "Message")
        .outline()
        .icon(icons::MESSAGE_SQUARE)
        .on_click(move |_, window, cx| go(window, cx))
}

/// Everyone, each with a way to write to them.
pub fn everyone(app: &Chat, hand: &Hand) -> Vec<AnyElement> {
    let head = PageHeader::new("people", "People")
        .count(PEOPLE.len().to_string())
        .description("Everyone in the Tidevann workspace.");
    let rows = PEOPLE.iter().map(|person| {
        let go = hand.go(format!("people/{}", person.id));
        let row = ProfileRow::new(person.id, full_name(person.id))
            .color(kind_of(person.id))
            .presence(app.live.presence(person.id))
            .detail(Some(format!("{}, {}", person.role, person.team).into()))
            .on_open(move |_, window, cx| go(window, cx));
        match person.id {
            ME => row,
            _ => row.actions(message(person, hand).size(ControlSize::Sm)),
        }
    });
    page(head, col().gap(px(16.0)).children(rows))
}

/// Who a person is, where and when they are, the conversations shared with them, and what they said
/// lately.
pub fn profile(app: &Chat, person: &'static Person, hand: &Hand, cx: &Context<Chat>) -> Vec<AnyElement> {
    let clock = app.clock(cx);
    let presence = app.live.presence(person.id);
    let mut head = ProfileRow::new("profile", person.name)
        .large()
        .color(kind_of(person.id))
        .presence(presence)
        .detail(Some(format!("@{}, {}", person.id, person.role).into()));
    if person.id != ME {
        let direct = format!("dm-{}", person.id);
        let elsewhere = app.live.call.is_some() && !app.on_call(&direct);
        let call = Button::new("call", "Call")
            .outline()
            .icon(icons::PHONE)
            .disabled(elsewhere)
            .on_click(hand.press(move |app, _, cx| app.call(&direct, cx)));
        head = head.actions(row().gap(px(8.0)).child(message(person, hand)).child(call));
    }

    let both = |members: &[String]| [person.id, ME].iter().all(|id| members.iter().any(|one| one == id));
    let shared = app.talks.channels.rows().iter();
    let shared = shared.filter(|channel| !channel.direct() && both(&channel.members));
    let mut channels = LinkedText::new("channels");
    for (index, channel) in shared.enumerate() {
        if index > 0 {
            channels = channels.text(", ");
        }
        let go = hand.go(format!("c/{}", channel.id));
        channels = channels.link(channel.title(), move |_, window, cx| go(window, cx));
    }
    let status = match presence {
        Presence::Active => "Active",
        Presence::Away => "Away",
        Presence::Offline => "Offline",
    };
    let zone = Zone::named(person.zone).unwrap_or_else(|| clock.zone.clone());
    let facts = [
        Fact::new("Status", status),
        Fact::new("Role", person.role),
        Fact::new("Team", person.team),
        Fact::new("Where", person.city),
        Fact::new("Local time", clock_time(clock.now, &zone)).numeric(),
        Fact::element("Channels", channels),
        Fact::new("About", person.about).wide(),
    ];
    let about = Section::new("about", "About").child(DescriptionList::new(facts));

    let said = app.talks.said().rev().filter(|message| message.author == person.id);
    let said: Vec<MessageRow> = said
        .take(8)
        .map(|message| {
            let id = message.id.clone();
            let from = app.talks.title(&message.channel);
            MessageRow::new(
                message.id.clone(),
                from,
                excerpt(&message.text, 90),
                clock.listed(message.at),
            )
            .attachment(!message.files.is_empty())
            .on_open(hand.press(move |app, _, cx| app.land(&id, cx)))
        })
        .collect();
    let recent = (!said.is_empty()).then(|| {
        Section::new("recent", "Recent messages")
            .meta(said.len().to_string())
            .flush()
            .children(said)
    });
    let mut page = page(head, about);
    page.extend(recent.map(IntoElement::into_any_element));
    page
}
