//! A case at a glance: its question, its state, how sure its analysts are, its tags and who works
//! it; how much it holds, and what happened in it last.

use gpui::{Context, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    ActivityItem, ActivityList, ActivityTone, AvatarSize, Columns, DescriptionList, Fact, InlineEdit, PageHeader,
    PersonAvatar, Rating, Section, Segment, Segmented, ShellPage, Stat, TagsField, col, row, tokens,
};
use tidevann_shared::Demo as _;

use super::muted;
use crate::app::{Casework, Hand};
use crate::desk::{CaseView, Done};
use crate::format::{Clock, counted};
use crate::model::{CaseStatus, Event, EventKind, ME, Tone, confidence_word};

/// How many of the latest events are listed.
const LATEST: usize = 8;

fn set_status(app: &mut Casework, case: &SharedString, status: CaseStatus, cx: &mut Context<Casework>) {
    app.change_case(case, |row| row.status = status, cx);
    let (title, tone) = match status {
        CaseStatus::Open => ("Case reopened", Tone::Running),
        CaseStatus::Review => ("Sent for review", Tone::Waiting),
        CaseStatus::Closed => ("Case closed", Tone::Succeeded),
    };
    app.noted(case, Done::new(title, format!("By {ME}.")).tone(tone), cx);
}

fn latest(event: &Event, clock: &Clock, hand: &Hand) -> ActivityItem {
    let tone = match (event.tone, event.kind) {
        (Tone::Failed, _) => ActivityTone::Critical,
        (Tone::Waiting, _) => ActivityTone::Warning,
        (_, EventKind::Analysis) => ActivityTone::Good,
        _ => ActivityTone::Info,
    };
    let item = ActivityItem::new(event.id.clone(), event.title.clone(), clock.ago(event.at)).tone(tone);
    let about = match (&event.capture, &event.entity) {
        (Some(capture), _) => format!("evidence/{capture}"),
        (None, Some(entity)) => format!("entities/{entity}"),
        (None, None) => return item,
    };
    let path = format!("cases/{}/{about}", event.case);
    item.action("Open", hand.press(move |app, _, _| app.go(&path)))
}

fn person(name: &SharedString) -> gpui::Div {
    let avatar = PersonAvatar::new(name.clone()).size(AvatarSize::Sm);
    row().gap(px(6.0)).child(avatar).child(name.clone())
}

pub fn draw(
    app: &Casework,
    view: &CaseView,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Casework>,
) -> ShellPage {
    let t = tokens(window, cx);
    let clock = Clock::read(cx);
    let case = &view.row;
    let id = &case.id;

    let renamed = id.clone();
    let name = InlineEdit::text(SharedString::from(format!("name-{id}")), "Name", case.name.clone())
        .title()
        .check(|name: &SharedString| name.trim().is_empty().then_some("Give the case a name."))
        .on_save(hand.hear(move |app, name: &SharedString, _, cx| {
            app.change_case(&renamed, |row| row.name = name.trim().to_owned().into(), cx);
        }));
    let header = PageHeader::new("header", case.name.clone())
        .title_element(name)
        .description(case.summary.clone());

    let tile = |section: &'static str, label: &'static str, count: usize| {
        let path = format!("cases/{id}/{section}");
        Stat::new(section, label, count.to_string())
            .tile()
            .on_select(hand.press(move |app, _, _| app.go(&path)))
    };
    let collecting = view.sources.iter().filter(|source| source.active).count();
    let reviewed = match view.unreviewed() {
        0 => "All reviewed".to_owned(),
        new => format!("{new} not reviewed"),
    };
    let tiles = Columns::fitting("tiles", 4, px(120.0))
        .child(tile("entities", "Entities", view.entities.len()))
        .child(tile("evidence", "Evidence", view.captures.len()).note(reviewed))
        .child(tile("report", "Findings", view.findings.len()))
        .child(tile("sources", "Sources", view.sources.len()).note(format!("{collecting} collecting")));

    let turned = id.clone();
    let states = CaseStatus::ALL.map(|status| Segment::new(status.key(), status.word()));
    let status = Segmented::new("status", "Status", states)
        .value(SharedString::from(case.status.key()))
        .on_change(hand.hear(move |app, to: &SharedString, _, cx| {
            if let Some(status) = CaseStatus::ALL.into_iter().find(|status| status.key() == to.as_ref()) {
                set_status(app, &turned, status, cx);
            }
        }));
    let rated = id.clone();
    let stars = Rating::new("confidence", "Confidence")
        .value(case.confidence as f64)
        .on_change(hand.hear(move |app, stars: &usize, _, cx| {
            app.change_case(&rated, |row| row.confidence = *stars, cx);
        }));
    let confidence = row()
        .gap(px(8.0))
        .child(stars)
        .child(muted(confidence_word(case.confidence), &t));
    let analysts = row()
        .flex_wrap()
        .gap(px(8.0))
        .children(case.analysts.iter().map(person));
    let tagged = id.clone();
    let tags = TagsField::new("case-tags", "Tags")
        .value(case.tags.iter().cloned())
        .suggestions(app.desk.tags(true))
        .on_change(hand.hear(move |app, tags: &[SharedString], _, cx| {
            app.change_case(&tagged, |row| row.tags = tags.to_vec(), cx);
        }));
    let about = Section::new("case", "Case").child(
        col()
            .gap(px(16.0))
            .child(DescriptionList::new([
                Fact::element("Status", status),
                Fact::element("Confidence", confidence),
                Fact::element("Lead", person(&case.lead)),
                Fact::element("Analysts", analysts),
                Fact::new("Opened", clock.day(case.opened)).numeric(),
            ]))
            .child(tags),
    );

    let mut events: Vec<&Event> = view.events.iter().collect();
    events.sort_by_key(|event| std::cmp::Reverse(event.at));
    let events = events.into_iter().take(LATEST).map(|event| latest(event, &clock, hand));
    let happened = Section::new("latest", "Latest")
        .meta(counted(view.events.len(), "event", "events"))
        .child(
            ActivityList::new("events", events.collect::<Vec<_>>())
                .no_head()
                .empty("Nothing has happened in the case yet."),
        );
    let halves = Columns::fitting("halves", 2, px(224.0)).child(about).child(happened);
    ShellPage::new().child(header).child(tiles).child(halves)
}
