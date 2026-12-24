//! Days and moments as the web's `model.ts` counts them: a moment is milliseconds since 1970, a day
//! its number since then on the wall clock of a zone. Dates read as the web writes them, in American
//! English whatever the machine speaks, as all of the app does.

use sokkel_gpui::dates::{Zone, at_clock};
use sokkel_gpui::{Day, numbers::locale_number};

/// A day in milliseconds.
pub const DAY: i64 = 86_400_000;

/// An hour in milliseconds.
pub const HOUR: i64 = 3_600_000;

/// A day by its number.
pub fn named(day: i64) -> Day {
    Day(day as i32)
}

/// The day a moment falls on.
pub fn day_of(at: i64, zone: &Zone) -> i64 {
    zone.day_at(at).0.into()
}

/// The midnight a day starts at.
pub fn start_of(day: i64, zone: &Zone) -> i64 {
    at_clock(named(day), 0, zone)
}

/// The year, month (1 to 12) and day of a day number.
pub fn civil(day: i64) -> (i32, i32, i32) {
    let (year, month, day) = named(day).ymd();
    (year, month as i32, day as i32)
}

/// The day number of a date, as `Date.UTC` reads one: a month past twelve or below one runs into the
/// next or the last year, and a day of zero is the last of the month before.
pub fn day_from(year: i32, month: i32, date: i32) -> i64 {
    i64::from(Day::first_of(year * 12 + month - 1).0 + date - 1)
}

pub fn weekend(day: i64) -> bool {
    named(day).weekday() >= 5
}

/// `Nov 8`.
pub fn short_day(day: i64) -> String {
    named(day).short()
}

/// `Nov 8, 2026`.
pub fn long_day(day: i64) -> String {
    named(day).medium()
}

/// `Nov 2026`.
pub fn month_name(day: i64) -> String {
    let short = named(day).short();
    let month = short.split(' ').next().unwrap_or_default();
    format!("{month} {}", civil(day).0)
}

/// `3 teams`, `1 team`, the count written with its thousands.
pub fn counted(count: usize, word: &str) -> String {
    let ending = if count == 1 { "" } else { "s" };
    format!("{} {word}{ending}", locale_number(count as f64))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_read_as_the_web_reads_them() {
        assert_eq!(day_from(2026, 1, 1), 20_454);
        assert_eq!(civil(20_775), (2026, 11, 18));
        assert_eq!(day_from(2026, 11 - 12, 1), day_from(2025, 11, 1));
        assert_eq!(day_from(2026, 13, 1), day_from(2027, 1, 1));
        assert_eq!(day_from(2026, 3, 0), day_from(2026, 2, 28));
        assert!(!weekend(20_775) && weekend(20_778));
        assert_eq!(short_day(20_775), "Nov 18");
        assert_eq!(long_day(20_775), "Nov 18, 2026");
        assert_eq!(month_name(20_775), "Nov 2026");
        assert_eq!(counted(1234, "team"), "1,234 teams");
        assert_eq!(counted(1, "team"), "1 team");
    }

    #[test]
    fn a_day_starts_at_midnight_where_the_reader_is() {
        let oslo = Zone::fixed("Oslo in winter", 60);
        assert_eq!(start_of(20_775, &oslo), 20_775 * DAY - HOUR);
        assert_eq!(day_of(20_775 * DAY - 1, &oslo), 20_775);
    }
}
