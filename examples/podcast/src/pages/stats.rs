//! Stats: the time listened, this week and in all, the episodes finished, the time speed saved, and
//! the shows heard most.

use gpui::{AnyElement, SharedString, prelude::*, px};
use sokkel_gpui::{BarItem, BarList, Columns, PageHeader, Section, Stat, icons};

use crate::app::Podcast;
use crate::parts::{nothing, spoken};
use crate::stats::{Bar, Stats};

/// Bars as long as their share of `most` seconds, the one `chosen` marked.
fn bars(label: &'static str, bars: &[Bar], most: i64, chosen: &SharedString) -> BarList {
    let most = most as f64;
    let items = bars.iter().map(|(id, label, seconds)| {
        BarItem::new(label.clone(), *seconds as f64 / most)
            .id(id.clone())
            .chosen(id == chosen)
    });
    BarList::new(label, label, items.collect::<Vec<_>>()).format(move |share| spoken(share * most))
}

pub fn draw(app: &Podcast) -> Vec<AnyElement> {
    let podcasts = &app.podcasts;
    let stats = Stats::of(&podcasts.listens, podcasts.now, &podcasts.zone);
    let header =
        PageHeader::new("header", "Stats").description("Time listened, counted as you play, kept with your settings.");
    let mut page = vec![header.into_any_element()];
    let (Some((first, _, most)), Some((today, ..)), true) = (stats.shows.first(), stats.days.last(), stats.total > 0)
    else {
        let says = "Play an episode, and the time you listen is counted here.";
        let nothing = nothing(icons::CHART_NO_AXES_COLUMN, "Nothing listened yet", says, None);
        page.push(nothing.into_any_element());
        return page;
    };
    let finished = if stats.finished == 1 { "episode" } else { "episodes" };
    let tiles = [
        ("Listened", spoken(stats.total as f64), "in all"),
        ("This week", spoken(stats.this_week as f64), "the last seven days"),
        ("Finished", stats.finished.to_string(), finished),
        ("Saved by speed", spoken(stats.saved as f64), "playing faster than 1x"),
    ];
    let tiles = tiles.map(|(label, value, note)| Stat::new(label, label, value).note(note).tile());
    page.push(
        Columns::fitting("figures", 4, px(120.0))
            .gap(px(24.0))
            .children(tiles)
            .into_any_element(),
    );
    let busiest = stats
        .days
        .iter()
        .map(|(.., seconds)| *seconds)
        .max()
        .unwrap_or(0)
        .max(1);
    let shows = bars("Time listened by show", &stats.shows, *most, first);
    let days = bars("Time listened by day", &stats.days, busiest, today);
    page.push(
        Columns::fitting("lists", 2, px(224.0))
            .gap(px(24.0))
            .align_start()
            .child(Section::new("top-shows", "Top shows").child(shows))
            .child(Section::new("last-days", "The last seven days").child(days))
            .into_any_element(),
    );
    page
}
