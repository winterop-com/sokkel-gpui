//! What happened in a case, in time: what the sources saw happen in the world, what the analysts
//! did, and with Captures on each capture brought in.

use gpui::{Context, Div, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    ChipBar, PageHeader, Segment, Segmented, ShellPage, SwitchField, TextLink, Timeline, TimelineEvent, Toolbar, col,
    row,
};
use tidevann_shared::Demo as _;

use crate::app::{Casework, Hand};
use crate::desk::CaseView;
use crate::format::Clock;
use crate::model::{Capture, Event, EventKind};

const ALL: &str = "all";
const KINDS: [(&str, EventKind); 2] = [("observed", EventKind::Observed), ("analysis", EventKind::Analysis)];

/// The room the kinds and the switch take.
const TOOLS: f32 = 420.0;

/// How the timeline is shown.
#[derive(Default)]
pub struct Shown {
    kind: Option<EventKind>,
    oldest: bool,
    captures: bool,
}

fn link(id: String, words: SharedString, path: String, hand: &Hand) -> TextLink {
    TextLink::new(SharedString::from(id), words).on_click(hand.press(move |app, _, _| app.go(&path)))
}

fn captured(capture: &Capture, clock: &Clock, hand: &Hand) -> TimelineEvent {
    let says = match capture.kind {
        None => format!("Added by {}", capture.by),
        Some(kind) => format!("{}, by the {}", kind.word(), capture.by),
    };
    let path = format!("cases/{}/evidence/{}", capture.case, capture.id);
    let id = format!("capture-{}", capture.id);
    let open = link(format!("open-{}", capture.id), "Open the capture".into(), path, hand);
    TimelineEvent::new(SharedString::from(id), capture.name.clone())
        .at(clock.when(capture.at))
        .detail(says)
        .tone("skipped")
        .content(div().flex().child(open))
}

/// The entity and the capture an event is about, each a link to it.
fn about(event: &Event, view: &CaseView, hand: &Hand) -> Option<Div> {
    let to = |section: &str, id: &SharedString| format!("cases/{}/{section}/{id}", view.row.id);
    let entity = event.entity.as_ref().and_then(|id| view.entity(id));
    let entity = entity.map(|one| {
        let id = format!("entity-{}", event.id);
        link(id, one.name.clone(), to("entities", &one.id), hand)
    });
    let capture = event.capture.as_ref().and_then(|id| view.capture(id));
    let capture = capture.map(|one| {
        let id = format!("of-{}", event.id);
        link(id, one.name.clone(), to("evidence", &one.id), hand).code()
    });
    let any = entity.is_some() || capture.is_some();
    any.then(|| row().flex_wrap().gap(px(12.0)).children(entity).children(capture))
}

fn happened(event: &Event, view: &CaseView, clock: &Clock, hand: &Hand) -> TimelineEvent {
    let drawn = TimelineEvent::new(event.id.clone(), event.title.clone())
        .at(clock.when(event.at))
        .detail(format!("{}. {}", event.kind.word(), event.detail));
    let drawn = match event.tone.status() {
        Some(tone) => drawn.tone(tone),
        None => drawn,
    };
    match about(event, view, hand) {
        Some(links) => drawn.content(links),
        None => drawn,
    }
}

pub fn draw(app: &Casework, view: &CaseView, hand: &Hand, cx: &mut Context<Casework>) -> ShellPage {
    let shown = &app.open.timeline;
    let clock = Clock::read(cx);
    let events = view
        .events
        .iter()
        .filter(|event| shown.kind.is_none_or(|kind| event.kind == kind));
    let events = events.map(|event| (event.at, happened(event, view, &clock, hand)));
    let captures = view.captures.iter().filter(|_| shown.captures && shown.kind.is_none());
    let captures = captures.map(|capture| (capture.at, captured(capture, &clock, hand)));
    let mut all: Vec<_> = events.chain(captures).collect();
    match shown.oldest {
        true => all.sort_by_key(|(at, _)| *at),
        false => all.sort_by_key(|(at, _)| std::cmp::Reverse(*at)),
    }

    let header = PageHeader::new("header", "Timeline")
        .count(all.len().to_string())
        .description("What the sources saw happen and what the analysts did, in time.");
    let counted = KINDS.map(|(key, kind)| {
        let count = view.events.iter().filter(|event| event.kind == kind).count();
        (key, format!("{} {count}", kind.word()))
    });
    let kinds = [(ALL, "All".to_owned())].into_iter().chain(counted);
    let kind = KINDS
        .iter()
        .find(|(_, kind)| shown.kind == Some(*kind))
        .map_or(ALL, |(key, _)| key);
    let kinds = ChipBar::new("kind", "Kind", kinds, kind).on_change(hand.hear(|app, to: &SharedString, _, _| {
        let kind = KINDS.iter().find(|(key, _)| *key == to.as_ref());
        app.open.timeline.kind = kind.map(|(_, kind)| *kind);
    }));
    let captures = SwitchField::new("captures", "Captures")
        .checked(shown.captures)
        .on_change(hand.hear(|app, on: &bool, _, _| app.open.timeline.captures = *on));
    let order = Segmented::new(
        "order",
        "Order",
        [
            Segment::new("newest", "Newest first"),
            Segment::new("oldest", "Oldest first"),
        ],
    )
    .value(SharedString::from(if shown.oldest { "oldest" } else { "newest" }))
    .on_change(hand.hear(|app, to: &SharedString, _, _| app.open.timeline.oldest = to == "oldest"));
    let tools = row()
        .w_full()
        .gap(px(12.0))
        .child(div().flex_1().min_w_0().child(kinds))
        .child(div().flex_none().child(captures));
    let bar = Toolbar::new("bar", []).lead(tools, px(TOOLS)).end(order);
    let events: Vec<_> = all.into_iter().map(|(_, event)| event).collect();
    ShellPage::new()
        .child(header)
        .child(col().gap(px(16.0)).child(bar).child(Timeline::new("events", events)))
}
