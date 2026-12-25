//! What the feed saw happen and what people on watch did, the newest first: contacts heard, named,
//! gone stale, lost or gone, affiliations changed, tasks moved and zones edited.

use std::cmp::Reverse;

use gpui::{App, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    Cell, Column, PageHeader, ShellPage, StackPlace, Table, Toolbar, TrackAffiliation, TrackGlyph, TrackKind,
    affiliation_name, row,
};
use sokkel_gpui_tracking::simulate::{CoastEvent, CoastEventKind};

use super::{choose, counted};
use crate::app::{BACK, Hand, Harbor, LogShown};
use crate::data::{Deed, Entry, HOUR};
use crate::format;

/// One line of the log: from the feed, or from a person on watch.
#[derive(Clone)]
pub struct Line {
    id: SharedString,
    pub at: i64,
    shown: Option<LogShown>,
    pub said: &'static str,
    track: Option<(SharedString, TrackKind)>,
    pub name: SharedString,
    affiliation: Option<TrackAffiliation>,
    pub detail: SharedString,
    by: SharedString,
}

fn turned(was: Option<TrackAffiliation>, to: TrackAffiliation, cx: &App) -> String {
    let was = was.map(|was| affiliation_name(was, cx)).unwrap_or_default();
    format!("{was} to {}", affiliation_name(to, cx))
}

pub fn from_feed(event: &CoastEvent, cx: &App) -> Line {
    let (key, said, detail) = match event.kind {
        CoastEventKind::Appeared => {
            let by = if event.track_kind == TrackKind::Aircraft {
                "ADS-B"
            } else {
                "AIS"
            };
            ("appeared", "New contact", format!("First heard, by {by}"))
        }
        CoastEventKind::Named => ("named", "Named", format!("Sent its name, MMSI {}", event.track)),
        CoastEventKind::Affiliation(was) => {
            let detail = turned(Some(was), event.affiliation, cx);
            ("affiliation", "Affiliation", detail)
        }
        CoastEventKind::Stale => ("stale", "Stale", "Silent for a minute".into()),
        CoastEventKind::Lost => ("lost", "Lost", "Silent for five minutes".into()),
        CoastEventKind::Left => ("left", "Left the area", "Out of the watch area".into()),
    };
    let affiliation = matches!(event.kind, CoastEventKind::Affiliation(_));
    Line {
        id: format!("{key}-{}-{}", event.track, event.at).into(),
        at: event.at,
        shown: Some(if affiliation {
            LogShown::Affiliation
        } else {
            LogShown::Contacts
        }),
        said,
        track: Some((event.track.clone(), event.track_kind)),
        name: event.name.clone(),
        affiliation: Some(event.affiliation),
        detail: detail.into(),
        by: "feed".into(),
    }
}

fn by_hand(entry: &Entry, cx: &App) -> Line {
    let (shown, said, affiliation, detail) = match &entry.deed {
        Deed::Judged { was, affiliation } => {
            let detail = format!("{}, set by hand", turned(*was, *affiliation, cx));
            (
                Some(LogShown::Affiliation),
                "Affiliation",
                Some(*affiliation),
                detail.into(),
            )
        }
        Deed::Task(words) => (Some(LogShown::Tasks), "Task", None, words.clone()),
        Deed::Zone(words) => (None, "Zone", None, words.clone()),
    };
    Line {
        id: entry.id.clone().into(),
        at: entry.at,
        shown,
        said,
        track: entry.track.clone(),
        name: entry.name.clone(),
        affiliation,
        detail,
        by: entry.by.clone(),
    }
}

/// Every line there is, the newest first.
fn lines(app: &Harbor, cx: &App) -> Vec<Line> {
    let done = app.entries.rows().iter().filter(|entry| entry.at <= app.now());
    let seen = app.events.iter().map(|event| from_feed(event, cx));
    let mut lines: Vec<_> = seen.chain(done.map(|entry| by_hand(entry, cx))).collect();
    lines.sort_by_key(|line| Reverse(line.at));
    lines
}

fn columns() -> [Column<Line>; 5] {
    [
        Column::new("at", "Time (UTC)", |line: &Line| format::stamp(line.at))
            .width(px(160.0))
            .sort(|line| line.at),
        Column::new("kind", "Event", |line: &Line| line.said)
            .width(px(136.0))
            .sort(|line| line.said),
        Column::new("track", "Track", |line: &Line| {
            let glyph = line
                .track
                .as_ref()
                .map(|(_, kind)| TrackGlyph::new(*kind).affiliation(line.affiliation));
            let name = div().min_w_0().truncate().child(line.name.clone());
            Cell::element(row().min_w_0().gap(px(8.0)).children(glyph).child(name))
        })
        .share(px(160.0), 1.0)
        .sort(|line| line.name.clone()),
        Column::new("detail", "Detail", |line: &Line| line.detail.clone())
            .share(px(192.0), 1.6)
            .stack(StackPlace::Secondary),
        Column::new("by", "By", |line: &Line| line.by.clone())
            .width(px(112.0))
            .sort(|line| line.by.clone())
            .stack(StackPlace::Secondary),
    ]
}

pub fn draw(app: &Harbor, hand: &Hand, cx: &App) -> ShellPage {
    let lines = lines(app, cx);
    let holds = |shown| lines.iter().filter(|line| line.shown == Some(shown)).count();
    let kinds = choose(
        "shown",
        "Events shown",
        counted([
            (LogShown::All, "All", lines.len()),
            (LogShown::Contacts, "Contacts", holds(LogShown::Contacts)),
            (LogShown::Affiliation, "Affiliation", holds(LogShown::Affiliation)),
            (LogShown::Tasks, "Tasks", holds(LogShown::Tasks)),
        ]),
        app.desk.log,
        |app, shown, _| app.desk.log = shown,
        hand,
    );
    let shown = app.desk.log;
    let listed = lines
        .into_iter()
        .filter(|line| shown == LogShown::All || line.shown == Some(shown));
    let open = hand.hear(|app, line: &Line, _, _| {
        if let Some((track, _)) = &line.track {
            app.followed = None;
            app.show_track(track.clone());
        }
    });
    let table = Table::new(
        "log",
        "Log",
        listed.collect::<Vec<_>>(),
        |line| line.id.clone(),
        columns(),
    )
    .named(|line| format!("{}: {}", line.said, line.name))
    .fill()
    .search_by(|line| {
        let track = line.track.as_ref().map_or("", |(track, _)| track);
        format!("{} {track} {} {} {}", line.name, line.detail, line.said, line.by)
    })
    .on_open(open)
    .empty("Nothing in the log matches.");
    ShellPage::new()
        .fill()
        .child(PageHeader::new("header", "Log").count(format!("the last {} hours", BACK / HOUR)))
        .child(Toolbar::new("tools", []).child(div().flex_none().child(kinds)))
        .child(div().flex_1().min_h_0().child(table))
}
