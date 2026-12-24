//! Times and counts as the pages say them.

use gpui::App;
use sokkel_gpui::{Zone, dates, locale, now, zone};

/// The moment a page is drawn at, and how its reader writes times.
#[derive(Clone)]
pub struct Clock {
    pub now: i64,
    pub zone: Zone,
    locale: String,
}

impl Clock {
    pub fn read(cx: &App) -> Self {
        Self {
            now: now(cx),
            zone: zone(cx),
            locale: locale(cx).to_owned(),
        }
    }

    /// A day and time: `Nov 30, 14:02`.
    pub fn when(&self, at: i64) -> String {
        let day = dates::short_day(self.zone.day_at(at), &self.locale);
        format!("{day}, {}", dates::clock_time(at, &self.zone))
    }

    /// A day: `Nov 30, 2026`.
    pub fn day(&self, at: i64) -> String {
        dates::medium_day(self.zone.day_at(at), &self.locale)
    }

    /// How long ago: `just now`, `4 min ago`, `3 h ago`, then the day and time.
    pub fn ago(&self, at: i64) -> String {
        let rounded = |value: i64, by: i64| (value + by / 2) / by;
        let seconds = rounded((self.now - at).max(0), 1000);
        let minutes = rounded(seconds, 60);
        let hours = rounded(minutes, 60);
        match (seconds, minutes, hours) {
            (..60, ..) => "just now".to_owned(),
            (_, ..60, _) => format!("{minutes} min ago"),
            (.., ..24) => format!("{hours} h ago"),
            _ => self.when(at),
        }
    }
}

/// A count with its noun: `1 capture`, `12 captures`.
pub fn counted(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    const NOW: i64 = 1_794_992_400_000;

    pub fn clock() -> Clock {
        Clock {
            now: NOW,
            zone: Zone::utc(),
            locale: "en-US".to_owned(),
        }
    }

    #[test]
    fn a_time_is_said_from_now_for_a_day() {
        let ago = |seconds: i64| clock().ago(NOW - seconds * 1000);
        assert_eq!([ago(-5), ago(59)], ["just now", "just now"]);
        assert_eq!([ago(89), ago(90), ago(3569)], ["1 min ago", "2 min ago", "59 min ago"]);
        assert_eq!([ago(3570), ago(23 * 3600)], ["1 h ago", "23 h ago"]);
        assert_eq!(ago(24 * 3600), "Nov 17, 09:00");
        assert_eq!(clock().day(NOW), "Nov 18, 2026");
    }
}
