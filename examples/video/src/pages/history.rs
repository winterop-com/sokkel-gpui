//! What the viewer watched, newest first by day, each with where they stopped.

use gpui::{Context, Div, IntoElement, prelude::*, px};
use sokkel_gpui::{
    Button, ConfirmDialog, ControlSize, DialogClose, DialogConfirm, Empty, PageHeader, SearchField, Section,
    SwitchField, Toolbar, Zone, col, dates::at_clock, icons, now, zone,
};

use crate::app::{Hand, VideoSite, say};
use crate::catalog::Video;
use crate::data::{DAY, Watched};
use crate::format::plural;
use crate::parts::{Stands, listed, page, removes};
use crate::search::text_of;

type Entry<'a> = (&'a Watched, &'static Video);

/// Which day a moment falls in, said as a person says it.
fn day_of(at: i64, now: i64, zone: &Zone) -> &'static str {
    let midnight = at_clock(zone.day_at(now), 0, zone);
    match at {
        at if at >= midnight => "Today",
        at if at >= midnight - DAY => "Yesterday",
        at if at >= midnight - 6 * DAY => "This week",
        _ => "Earlier",
    }
}

/// What was watched under each day, the latest day first.
pub fn by_day<'a>(entries: Vec<Entry<'a>>, now: i64, zone: &Zone) -> Vec<(&'static str, Vec<Entry<'a>>)> {
    let mut days: Vec<(&str, Vec<_>)> = Vec::new();
    for entry in entries {
        let day = day_of(entry.0.at, now, zone);
        match days.iter_mut().find(|(label, _)| *label == day) {
            Some((_, entries)) => entries.push(entry),
            None => days.push((day, vec![entry])),
        }
    }
    days
}

pub fn draw(app: &VideoSite, hand: &Hand, cx: &Context<VideoSite>) -> Div {
    let count = app.keeps.history.rows().len();
    let clear = Button::new("clear", "Clear all")
        .size(ControlSize::Sm)
        .outline()
        .icon(icons::TRASH_2)
        .disabled(count == 0)
        .on_click(hand.press(|app, _, _| app.open.clearing = true));
    let keep = SwitchField::new("keep-history", "Keep history")
        .explain("Remembers what you watch and where you stopped")
        .checked(app.prefs.history)
        .on_change(hand.hear(|app, on: &bool, _, _| app.prefs.history = *on));
    let bar = Toolbar::new("bar", [])
        .search(SearchField::new(&app.open.history).placeholder("Search"))
        .end(keep);
    let page = page()
        .child(
            PageHeader::new("header", "History")
                .count(plural(count, "video"))
                .action(clear),
        )
        .child(bar);
    let typed = app.open.history.read(cx).value();
    let asked = typed.trim().to_lowercase();
    let mut entries = app.keeps.recent();
    entries.retain(|(_, video)| text_of(video).to_lowercase().contains(&asked));
    if entries.is_empty() {
        let (title, says) = match (typed.is_empty(), app.prefs.history) {
            (false, _) => ("Nothing found", format!("Nothing in your history matches \"{typed}\".")),
            (true, true) => (
                "Nothing watched yet",
                "Videos you watch land here, with where you stopped.".to_owned(),
            ),
            (true, false) => (
                "Nothing watched yet",
                "History is paused: turn Keep history on to remember what you watch.".to_owned(),
            ),
        };
        return page.child(Empty::new("nothing", title).description(says));
    }
    let days = by_day(entries, now(cx), &zone(cx));
    let days = days.into_iter().map(|(day, entries)| {
        let cards = entries.into_iter().map(|(_, video)| {
            let remove = removes("Remove from history", hand, move |app, window, cx| {
                app.keeps.history.remove(video.id).ok();
                say("Removed from history", window, cx);
            });
            let stands = Stands {
                beside: true,
                more: vec![remove.into()],
                ..Stands::default()
            };
            app.card(video, stands, hand)
        });
        Section::new(day, day).child(listed(day, cards))
    });
    page.child(col().w_full().gap(px(24.0)).children(days.collect::<Vec<_>>()))
}

/// The question before the history is cleared.
pub fn question(hand: &Hand) -> impl IntoElement + use<> {
    let clear = hand.press(|app, window, cx| {
        let rows = app.keeps.history.rows().iter();
        for id in rows.map(|row| row.id.clone()).collect::<Vec<_>>() {
            app.keeps.history.remove(&id).ok();
        }
        app.open.clearing = false;
        say("Watch history cleared", window, cx);
    });
    let confirm = DialogConfirm::new("Clear history", clear).destructive();
    ConfirmDialog::new("clear-history", "Clear watch history?", confirm)
        .detail("Every video you watched and where you stopped is forgotten. Your playlists and likes stay.")
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.open.clearing = false))
}
