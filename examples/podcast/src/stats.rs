//! The time listened as the Stats page counts it: this week and in all, the episodes finished, the
//! time speed saved, the shows heard most and the last seven days.

use gpui::SharedString;
use sokkel_gpui::Zone;
use sokkel_gpui::dates::day_words;

use crate::backend::{DAY, Listen, day};
use crate::catalog::show_by_id;

/// A bar's id, what it is called and its seconds.
pub type Bar = (SharedString, SharedString, i64);

#[derive(Debug, PartialEq)]
pub struct Stats {
    /// Seconds listened in all, and in the last seven days.
    pub total: i64,
    pub this_week: i64,
    pub finished: i64,
    /// Seconds that playing faster saved.
    pub saved: i64,
    /// The six shows heard most, the most first.
    pub shows: Vec<Bar>,
    /// The last seven days, today last.
    pub days: Vec<Bar>,
}

impl Stats {
    pub fn of(listens: &[Listen], now: i64, zone: &Zone) -> Self {
        let mut shows: Vec<Bar> = Vec::new();
        for row in listens {
            match shows.iter_mut().find(|(show, ..)| *show == row.show) {
                Some((.., seconds)) => *seconds += row.seconds,
                None => {
                    let title = show_by_id(&row.show).map_or(row.show.clone(), |show| show.title.into());
                    shows.push((row.show.clone(), title, row.seconds));
                }
            }
        }
        shows.sort_by_key(|(.., seconds)| std::cmp::Reverse(*seconds));
        shows.truncate(6);
        let day = |offset: i64| {
            let id = day(offset, now, zone);
            let seconds = listens.iter().filter(|row| row.day == id).map(|row| row.seconds).sum();
            let label = match offset {
                0 => "Today".to_owned(),
                _ => day_words(zone.day_at(now + offset * DAY), "EEEE", "en"),
            };
            (id.into(), label.into(), seconds)
        };
        let days: Vec<Bar> = (-6..=0).map(day).collect();
        Self {
            total: listens.iter().map(|row| row.seconds).sum(),
            this_week: days.iter().map(|(.., seconds)| seconds).sum(),
            finished: listens.iter().map(|row| row.finished).sum(),
            saved: listens.iter().map(|row| (row.content - row.seconds).max(0)).sum(),
            shows,
            days,
        }
    }
}
