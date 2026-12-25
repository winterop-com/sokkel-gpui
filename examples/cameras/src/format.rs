//! Times as the pages say them.

use gpui::App;
use sokkel_gpui::{Zone, dates, locale, now, zone};

use crate::sim::world::js_round;

/// The moment a page is drawn at, in scene seconds, and how its reader writes times.
#[derive(Clone)]
pub struct Clock {
    pub now: f64,
    zone: Zone,
    locale: String,
}

impl Clock {
    pub fn read(cx: &App) -> Self {
        Self {
            now: seconds(cx),
            zone: zone(cx),
            locale: locale(cx).to_owned(),
        }
    }

    /// The whole minute before now, which the last half hour is counted from.
    pub fn minute(&self) -> f64 {
        (self.now / 60.0).floor() * 60.0
    }

    /// The clock on the wall, to the second: `14:03:22`.
    pub fn time(&self, at: f64) -> String {
        let ms = at.floor() as i64 * 1000;
        let second = (at.floor() as i64).rem_euclid(60);
        format!("{}:{second:02}", dates::clock_time(ms, &self.zone))
    }

    /// A day and a time: `Nov 30, 14:03`.
    pub fn stamp(&self, at: f64) -> String {
        let ms = at.floor() as i64 * 1000;
        let day = dates::short_day(self.zone.day_at(ms), &self.locale);
        format!("{day}, {}", dates::clock_time(ms, &self.zone))
    }

    /// How long ago: `just now`, `4 min ago`, `2 h ago`.
    pub fn ago(&self, at: f64) -> String {
        let seconds = js_round(self.now - at).max(0.0);
        let minutes = js_round(seconds / 60.0);
        if seconds < 45.0 {
            "just now".to_owned()
        } else if minutes < 60.0 {
            format!("{minutes} min ago")
        } else {
            format!("{} h ago", js_round(minutes / 60.0))
        }
    }
}

/// Now, in scene seconds.
pub fn seconds(cx: &App) -> f64 {
    now(cx) as f64 / 1000.0
}

/// Seconds into a review as minutes and seconds: `12:05`.
pub fn offset(seconds: f64) -> String {
    let whole = seconds.max(0.0) as i64;
    format!("{}:{:02}", whole / 60, whole % 60)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// The clock at `now` as a reader of `locale` in UTC has it.
    pub fn clock(now: f64, locale: &str) -> Clock {
        Clock {
            now,
            zone: Zone::utc(),
            locale: locale.to_owned(),
        }
    }

    #[test]
    fn a_day_is_written_the_readers_way() {
        let at = 1_794_992_400.0;
        assert_eq!(clock(at, "en-US").stamp(at), "Nov 18, 09:00");
        assert_eq!(clock(at + 59.0, "en-US").minute(), at);
    }
}
