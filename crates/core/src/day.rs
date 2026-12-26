//! A calendar day, without a clock or a zone, such as a due date. It follows the `YYYY-MM-DD` days
//! of sokkel-ui and the calendar arithmetic of date-fns.

use std::fmt;

/// A day, as the number of days since 1970-01-01.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day(pub i32);

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

impl Day {
    /// The day from a year, a month (1 to 12) and a day of the month, with the algorithm of Howard
    /// Hinnant's `days_from_civil`.
    pub fn from_ymd(year: i32, month: u32, day: u32) -> Self {
        let y = if month <= 2 { year - 1 } else { year };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let m = month as i32;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day as i32 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        Day(era * 146_097 + doe - 719_468)
    }

    /// The year, the month and the day of the month.
    pub fn ymd(self) -> (i32, u32, u32) {
        let z = self.0 + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = yoe + era * 400 + i32::from(month <= 2);
        (year, month, day)
    }

    /// The number of days in a month (1 to 12).
    pub fn days_in(year: i32, month: u32) -> u32 {
        Self::from_ymd(year, month, 1).plus_months(1).plus(-1).ymd().2
    }

    /// Reads a `YYYY-MM-DD` day. It is `None` when the text is not a day of its month.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('-');
        let year = parts.next()?.parse().ok()?;
        let month = parts.next()?.parse().ok()?;
        let day = parts.next()?.parse().ok()?;
        ((1..=12).contains(&month) && (1..=Self::days_in(year, month)).contains(&day))
            .then(|| Day::from_ymd(year, month, day))
    }

    pub fn plus(self, days: i32) -> Self {
        Day(self.0 + days)
    }

    /// The day of the week, from 0 for Monday to 6 for Sunday.
    pub fn weekday(self) -> u32 {
        // 1970-01-01 was a Thursday
        ((self.0 + 3).rem_euclid(7)) as u32
    }

    /// The short form `Nov 15`, as `MMM d` of date-fns.
    pub fn short(self) -> String {
        let (_, month, day) = self.ymd();
        format!("{} {day}", MONTHS[month as usize - 1])
    }

    /// The full form `Monday, November 16`, as the long weekday, long month and day of
    /// `Intl.DateTimeFormat` in English.
    pub fn full(self) -> String {
        let (_, month, day) = self.ymd();
        format!(
            "{}, {} {day}",
            WEEKDAYS[self.weekday() as usize],
            MONTH_NAMES[month as usize - 1]
        )
    }

    /// The long form `November 16`, as the long month and day of `Intl.DateTimeFormat` in English.
    pub fn long(self) -> String {
        let (_, month, day) = self.ymd();
        format!("{} {day}", MONTH_NAMES[month as usize - 1])
    }

    /// The number of months since January of year 0. Use it to count and compare months.
    pub fn month(self) -> i32 {
        let (year, month, _) = self.ymd();
        year * 12 + month as i32 - 1
    }

    /// The first day of a month. The month is a number from [`Day::month`].
    pub fn first_of(month: i32) -> Self {
        Self::from_ymd(month.div_euclid(12), month.rem_euclid(12) as u32 + 1, 1)
    }

    /// The same day `months` later, or the last day of the month when the month is shorter.
    pub fn plus_months(self, months: i32) -> Self {
        let first = Self::first_of(self.month() + months);
        let last = Self::first_of(self.month() + months + 1).plus(-1);
        first.plus(self.ymd().2 as i32 - 1).min(last)
    }

    /// The medium form `Nov 3, 2026`, as the medium date of `Intl.DateTimeFormat` in English.
    pub fn medium(self) -> String {
        let (year, _, _) = self.ymd();
        format!("{}, {year}", self.short())
    }
}

impl fmt::Display for Day {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month, day) = self.ymd();
        write!(f, "{year:04}-{month:02}-{day:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_round_trip_and_name_themselves() {
        let day = Day::parse("2026-11-16").unwrap();
        assert_eq!(day.to_string(), "2026-11-16");
        assert_eq!(day.weekday(), 0, "2026-11-16 is a Monday");
        assert_eq!(day.plus(-1).short(), "Nov 15");
        assert_eq!(day.plus(-1).full(), "Sunday, November 15");
        assert_eq!(Day::parse("2024-03-01").unwrap().plus(-1).to_string(), "2024-02-29");
        let last = Day::parse("2026-12-31").unwrap();
        assert_eq!(last.plus_months(2).to_string(), "2027-02-28");
        assert_eq!(last.plus_months(-12).to_string(), "2025-12-31");
        assert_eq!(Day::days_in(2024, 2), 29);
        for text in ["2026-02-31", "2026-02-00", "2026-13-01", "-1-02-03"] {
            assert_eq!(Day::parse(text), None, "{text}");
        }
    }
}
