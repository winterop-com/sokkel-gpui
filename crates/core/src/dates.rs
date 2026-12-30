//! Days and times as the fields write and read them, after sokkel-ui's `lib/dates`. A day has a
//! format such as `DD.MM.YYYY`, and a time is on a 24-hour or 12-hour clock. An instant is read as
//! its day in a zone.

use std::fmt;
use std::sync::Arc;

use crate::Day;
use crate::tongue::tongue;

/// The default format of a day in a field.
pub const ISO_DATE: &str = "YYYY-MM-DD";

/// The format's parts in their order: `Y`, `M` and `D`, each with its width as written (`MM` 2,
/// `M` 1) and the text after it.
fn tokens(format: &str) -> Vec<(char, usize, usize)> {
    // (part, width, where it starts)
    let mut out = Vec::new();
    let bytes = format.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let rest = &format[at..];
        let (part, width) = if rest.starts_with("YYYY") {
            ('Y', 4)
        } else if rest.starts_with("MM") {
            ('M', 2)
        } else if rest.starts_with('M') {
            ('M', 1)
        } else if rest.starts_with("DD") {
            ('D', 2)
        } else if rest.starts_with('D') {
            ('D', 1)
        } else {
            at += rest.chars().next().map_or(1, char::len_utf8);
            continue;
        };
        out.push((part, width, at));
        at += width;
    }
    out
}

/// Writes a day for a reader in `format`: `2026-11-09` is `09.11.2026` in `DD.MM.YYYY`. `M` and `D`
/// write the month and the day without a leading zero.
pub fn format_date(day: Day, format: &str) -> String {
    let (year, month, date) = day.ymd();
    let mut written = String::new();
    let mut last = 0;
    for (part, width, at) in tokens(format) {
        written.push_str(&format[last..at]);
        written.push_str(&match (part, width) {
            ('Y', _) => format!("{year:04}"),
            ('M', 2) => format!("{month:02}"),
            ('M', _) => month.to_string(),
            ('D', 2) => format!("{date:02}"),
            _ => date.to_string(),
        });
        last = at + width;
    }
    written.push_str(&format[last..]);
    written
}

/// Reads the day in `text`, or gives `None` when the text is not a day.
///
/// - The year, month and day are in the order of the format. The separator is one of `- . /` or
///   spaces, or there are eight digits in a row.
/// - A text that starts with the year is read as year, month, day in any format. Thus a pasted ISO
///   day is always correct.
/// - The year must have four digits, and the day must exist in its month.
pub fn read_date(text: &str, format: &str) -> Option<Day> {
    let typed = text.trim();
    let order: Vec<char> = tokens(format).into_iter().map(|(part, _, _)| part).collect();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let parts: Vec<String> = if typed.len() == 8 && digits(typed) {
        let mut at = 0;
        order
            .iter()
            .map(|part| {
                let width = if *part == 'Y' { 4 } else { 2 };
                at += width;
                typed[at - width..at].to_owned()
            })
            .collect()
    } else {
        let parts: Vec<&str> = typed
            .split(|c: char| matches!(c, '-' | '.' | '/') || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .collect();
        // only marks between the three numbers
        let marks_only = typed
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '-' | '.' | '/') || c.is_whitespace());
        if parts.len() != 3 || !parts.iter().all(|p| digits(p)) || !marks_only {
            return None;
        }
        if !typed.starts_with(|c: char| c.is_ascii_digit()) || !typed.ends_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        parts.into_iter().map(str::to_owned).collect()
    };
    if order.len() != 3 || parts.len() != 3 {
        return None;
    }
    let (mut y, mut m, mut d) = (None, None, None);
    if parts[0].len() == 4 {
        (y, m, d) = (Some(&parts[0]), Some(&parts[1]), Some(&parts[2]));
    } else {
        for (part, text) in order.iter().zip(&parts) {
            match part {
                'Y' => y = Some(text),
                'M' => m = Some(text),
                _ => d = Some(text),
            }
        }
    }
    let (y, m, d) = (y?, m?, d?);
    if y.len() != 4 || m.len() > 2 || d.len() > 2 {
        return None;
    }
    let (year, month, date): (i32, u32, u32) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
    if !(1..=12).contains(&month) || date < 1 || date > Day::days_in(year, month) {
        return None;
    }
    Some(Day::from_ymd(year, month, date))
}

/// The format of a time. It is on a 24-hour or 12-hour clock, with or without seconds. The 12-hour
/// clock has words for before and after noon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeFormat {
    pub twelve: bool,
    pub seconds: bool,
    pub periods: [String; 2],
}

impl Default for TimeFormat {
    fn default() -> Self {
        Self {
            twelve: false,
            seconds: false,
            periods: ["AM".into(), "PM".into()],
        }
    }
}

/// Writes a time (`HH:mm` or `HH:mm:ss`) for a reader: `14:30`, or `2:30 PM` on a 12-hour clock.
pub fn format_time(value: &str, format: &TimeFormat) -> String {
    let mut parts = value.split(':');
    let hours = parts.next().unwrap_or("00");
    let minutes = parts.next().unwrap_or("00");
    let seconds = parts.next().unwrap_or("00");
    let tail = if format.seconds {
        format!(":{seconds}")
    } else {
        String::new()
    };
    if !format.twelve {
        return format!("{hours}:{minutes}{tail}");
    }
    let hour: u32 = hours.parse().unwrap_or(0);
    let shown = if hour.is_multiple_of(12) { 12 } else { hour % 12 };
    format!("{shown}:{minutes}{tail} {}", format.periods[usize::from(hour >= 12)])
}

/// Reads the time in `text` as `HH:mm` (`HH:mm:ss` with seconds), or gives `None` when the text is
/// not a time.
///
/// - The separator of hours, minutes and seconds is `:` or `.`, or there are digits in a row
///   (`930`, `0930`). Minutes and seconds must have two digits.
/// - With a period word at the end (`pm`, or its first letter), the hour is on a 12-hour clock,
///   with either clock in the format. Without one, the hour is from 0 to 23. The case, dots and
///   spaces of the word have no effect. The first letter counts only when the two words start with
///   different letters.
/// - Seconds are read only when the format has seconds.
pub fn read_time_in(text: &str, format: &TimeFormat) -> Option<String> {
    let plain = |word: &str| -> String {
        let letters = word.chars().filter(|c| *c != '.' && !c.is_whitespace());
        letters.flat_map(char::to_lowercase).collect()
    };
    let typed = text.trim();
    // the time ends at its last digit, and what follows is a period word in the script of any language
    let cut = typed.rfind(|c: char| c.is_ascii_digit()).map_or(0, |at| at + 1);
    let time = &typed[..cut];
    let mut period = None;
    if cut < typed.len() {
        let said = plain(&typed[cut..]);
        let words = format.periods.each_ref().map(|word| plain(word));
        let first = |word: &str| word.chars().next();
        let whole = words.iter().position(|word| *word == said).filter(|_| !said.is_empty());
        let letter = || {
            let short = said.chars().count() == 1 && first(&words[0]) != first(&words[1]);
            words.iter().position(|word| short && first(word) == first(&said))
        };
        period = Some(whole.or_else(letter)?);
    }
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let parts: Vec<&str> = if digits(time) && time.len() <= 6 {
        match time.len() {
            0..=2 => vec![time],
            3 | 4 => vec![&time[..time.len() - 2], &time[time.len() - 2..]],
            _ => vec![
                &time[..time.len() - 4],
                &time[time.len() - 4..time.len() - 2],
                &time[time.len() - 2..],
            ],
        }
    } else {
        let parts: Vec<&str> = time.split([':', '.']).collect();
        let fine = (2..=3).contains(&parts.len())
            && digits(parts[0])
            && parts[0].len() <= 2
            && parts[1..].iter().all(|p| digits(p) && p.len() == 2);
        if !fine {
            return None;
        }
        parts
    };
    if parts.len() == 3 && !format.seconds {
        return None;
    }
    let mut hour: u32 = parts[0].parse().ok()?;
    let minute: u32 = parts.get(1).map_or(Some(0), |p| p.parse().ok())?;
    let second: u32 = parts.get(2).map_or(Some(0), |p| p.parse().ok())?;
    if let Some(period) = period {
        if !(1..=12).contains(&hour) {
            return None;
        }
        hour = hour % 12 + if period == 1 { 12 } else { 0 };
    }
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    Some(if format.seconds {
        format!("{hour:02}:{minute:02}:{second:02}")
    } else {
        format!("{hour:02}:{minute:02}")
    })
}

/// A time with seconds when `seconds` is true, and without them when it is false: `08:00` becomes
/// `08:00:00`.
pub fn fit_seconds(value: &str, seconds: bool) -> String {
    let short = value.len() == 5;
    match (seconds, short) {
        (true, true) => format!("{value}:00"),
        (false, false) => value[..5.min(value.len())].to_owned(),
        _ => value.to_owned(),
    }
}

/// Whether time `a` is before time `b`. Each is `HH:mm` or `HH:mm:ss`.
pub fn time_before(a: &str, b: &str) -> bool {
    fit_seconds(a, true) < fit_seconds(b, true)
}

/// Writes a date and a time (`YYYY-MM-DDTHH:mm`, `:ss` optional) for a reader. Each has its own
/// format, with a space between them.
pub fn format_date_time(value: &str, date: &str, time: &TimeFormat) -> String {
    let (day, clock) = value.split_once('T').unwrap_or((value, "00:00"));
    let day = Day::parse(day).map_or_else(|| day.to_owned(), |day| format_date(day, date));
    format!("{day} {}", format_time(clock, time))
}

/// Reads the date and the time in `text` as `YYYY-MM-DDTHH:mm`, or gives `None` when one of them is
/// not correct. The text is a date for [`read_date`], a space, a comma or a `T`, then a time for
/// [`read_time_in`].
pub fn read_date_time(text: &str, date: &str, time: &TimeFormat) -> Option<String> {
    let text = text.trim();
    // no date holds one of these, so the first ends it
    let cut = text.find(|c: char| c.is_whitespace() || matches!(c, 'T' | 't' | ','))?;
    let clock = text[cut..].trim_start();
    let clock = clock.strip_prefix(['T', 't', ',']).unwrap_or(clock).trim_start();
    let (day, clock) = (read_date(&text[..cut], date)?, read_time_in(clock, time)?);
    Some(format!("{day}T{clock}"))
}

/// The times of a day at each `step` minutes from midnight, as `HH:mm`.
pub fn times_of_day(step: u32) -> Vec<String> {
    let step = step.max(1);
    (0..24 * 60)
        .step_by(step as usize)
        .map(|minutes| format!("{:02}:{:02}", minutes / 60, minutes % 60))
        .collect()
}

const DAY_MS: i64 = 86_400_000;

/// A time zone: its name, and the offset of its wall clock from UTC at each moment. The parts use
/// the zone of the app ([`crate::set_zone`]), unless they get their own zone.
#[derive(Clone)]
pub struct Zone {
    name: String,
    offset: Arc<dyn Fn(i64) -> i64 + Send + Sync>,
}

impl fmt::Debug for Zone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Zone").field("name", &self.name).finish()
    }
}

impl PartialEq for Zone {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl Zone {
    /// The UTC zone. Its wall clock is UTC.
    pub fn utc() -> Self {
        Self::fixed("UTC", 0)
    }

    /// The zone of this computer. It is UTC when the zone is not known.
    pub fn system() -> Self {
        Self::of(jiff::tz::TimeZone::system())
    }

    /// A zone by its IANA name, such as `Europe/Oslo`. It is `None` for a name that the computer
    /// does not know.
    pub fn named(name: &str) -> Option<Self> {
        jiff::tz::TimeZone::get(name).ok().map(Self::of)
    }

    fn of(zone: jiff::tz::TimeZone) -> Self {
        let name = zone.iana_name().unwrap_or("UTC").to_owned();
        Self::with_rules(name, move |ms| {
            let at = jiff::Timestamp::from_millisecond(ms).unwrap_or_default();
            i64::from(zone.to_offset(at).seconds()) * 1000
        })
    }

    /// A zone whose clock is `minutes` ahead of UTC all year.
    pub fn fixed(name: impl Into<String>, minutes: i64) -> Self {
        Self {
            name: name.into(),
            offset: Arc::new(move |_| minutes * 60_000),
        }
    }

    /// A zone with a name and rules from the app. The rule gives the offset of the wall clock ahead
    /// of UTC, in milliseconds, for a moment in milliseconds since the epoch.
    pub fn with_rules(name: impl Into<String>, offset: impl Fn(i64) -> i64 + Send + Sync + 'static) -> Self {
        Self {
            name: name.into(),
            offset: Arc::new(offset),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The day of the moment `ms` on the wall clock of the zone.
    pub fn day_at(&self, ms: i64) -> Day {
        Day((ms + self.offset_at(ms)).div_euclid(DAY_MS) as i32)
    }

    /// The offset of the wall clock ahead of UTC at `ms`, in milliseconds.
    pub fn offset_at(&self, ms: i64) -> i64 {
        (self.offset)(ms)
    }
}

/// Reads an ISO 8601 instant as milliseconds since the epoch. The instant is
/// `2026-11-08T23:00:00Z`, or has an offset, `2026-11-09T00:00:00+01:00`. Seconds and their
/// fraction are optional.
pub fn instant_ms(instant: &str) -> Option<i64> {
    let text = instant.trim();
    let day = read_date(text.get(..10)?, ISO_DATE).filter(|_| text.as_bytes().get(4) == Some(&b'-'))?;
    let rest = text.get(10..)?;
    let rest = rest.strip_prefix(['T', 't', ' '])?;
    let (clock, offset_ms) = if let Some(clock) = rest.strip_suffix(['Z', 'z']) {
        (clock, 0)
    } else {
        let at = rest.rfind(['+', '-'])?;
        let (clock, zone) = rest.split_at(at);
        let sign = if zone.starts_with('-') { -1 } else { 1 };
        let zone = &zone[1..];
        let (h, m) = zone
            .split_once(':')
            .unwrap_or((zone.get(..2)?, zone.get(2..).unwrap_or("0")));
        let (h, m): (i64, i64) = (h.parse().ok()?, if m.is_empty() { 0 } else { m.parse().ok()? });
        (clock, sign * (h * 60 + m) * 60_000)
    };
    let (clock, fraction) = clock.split_once('.').unwrap_or((clock, ""));
    let mut parts = clock.split(':');
    let hour: i64 = parts.next()?.parse().ok()?;
    let minute: i64 = parts.next()?.parse().ok()?;
    let second: i64 = parts.next().map_or(Some(0), |s| s.parse().ok())?;
    let millis: i64 = if fraction.is_empty() {
        0
    } else {
        format!("{fraction:0<3}").get(..3)?.parse().ok()?
    };
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    Some(i64::from(day.0) * DAY_MS + ((hour * 60 + minute) * 60 + second) * 1000 + millis - offset_ms)
}

/// Writes an instant in UTC, as `2026-11-08T23:00:00Z`.
pub fn write_instant(ms: i64) -> String {
    let day = Day(ms.div_euclid(DAY_MS) as i32);
    let rest = ms.rem_euclid(DAY_MS) / 1000;
    format!("{day}T{:02}:{:02}:{:02}Z", rest / 3600, rest / 60 % 60, rest % 60)
}

/// The day of an instant on the wall clock of `zone`.
pub fn day_of_instant(instant: &str, zone: &Zone) -> Option<Day> {
    Some(zone.day_at(instant_ms(instant)?))
}

/// The instant of the first moment of a day on the wall clock of `zone`, in UTC: 9 November in Oslo
/// is `2026-11-08T23:00:00Z`.
///
/// If the clock skips this moment in spring, the result moves forward by the gap. If the clock
/// shows it twice, the result is the first one, as with `instantOf` on the web.
pub fn instant_of_day(day: Day, zone: &Zone) -> String {
    write_instant(at_clock(day, 0, zone))
}

/// The moment when the wall clock of `zone` shows `minutes` after midnight on a day. [`on_clock`]
/// is the opposite. For a time that the clock skips or shows twice, see [`instant_of_day`].
pub fn at_clock(day: Day, minutes: i64, zone: &Zone) -> i64 {
    let local = i64::from(day.0) * DAY_MS + minutes * 60_000;
    let before = zone.offset_at(local - DAY_MS);
    let after = zone.offset_at(local + DAY_MS);
    let fits = |ms: i64| zone.offset_at(ms) == local - ms;
    let earlier = local - before.max(after);
    let later = local - before.min(after);
    if fits(earlier) {
        earlier
    } else if fits(later) {
        later
    } else {
        local - before
    }
}

/// The day of a moment on the wall clock of `zone`, and the number of minutes since the midnight of
/// that day.
pub fn on_clock(at: i64, zone: &Zone) -> (Day, i64) {
    let at = at + zone.offset_at(at);
    (Day(at.div_euclid(DAY_MS) as i32), at.rem_euclid(DAY_MS) / 60_000)
}

/// The time of a moment on the wall clock of `zone`: `14:05`.
pub fn clock_time(at: i64, zone: &Zone) -> String {
    let (_, minutes) = on_clock(at, zone);
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// A day of this year in `locale`, as the short month and day of `Intl.DateTimeFormat`: `Nov 20`,
/// `20 Nov` in en-GB, `20. nov.` in nb-NO.
pub fn short_day(day: Day, locale: &str) -> String {
    tongue(locale).day(day, "MMMd")
}

/// A day in `locale`, as the medium date of `Intl.DateTimeFormat`: `Nov 20, 2026`, `20. nov. 2026`
/// in nb-NO.
pub fn medium_day(day: Day, locale: &str) -> String {
    tongue(locale).day(day, "MMMdyyyy")
}

/// A day with the parts of an ICU `skeleton`, in the order and the words of `locale`. `EEEMMMd` is
/// `Thu, Dec 3` in en-US and `tor. 3. des.` in nb-NO. `MMMMyyyy` is `December 2026`.
pub fn day_words(day: Day, skeleton: &str, locale: &str) -> String {
    tongue(locale).day(day, skeleton)
}

/// A moment on the wall clock of `zone`, as the medium time of `Intl.DateTimeFormat` in `locale`.
/// The moment is in milliseconds since the epoch. With `date`, the medium date comes before the
/// time: `Nov 20, 2026, 2:29:59 PM` in en-US, `20. nov. 2026, 14:29:59` in nb-NO.
pub fn moment(at: i64, date: bool, locale: &str, zone: &Zone) -> String {
    let seconds = (at + zone.offset_at(at)).div_euclid(1000);
    let day = Day(seconds.div_euclid(86_400) as i32);
    tongue(locale).moment(day, seconds.rem_euclid(86_400) as u32, date)
}

/// A moment on the wall clock of `zone`, as the hour and minute of `Intl.DateTimeFormat` in
/// `locale`: `2:29 PM` in en-US, `14:29` in nb-NO.
pub fn hour_minute(at: i64, locale: &str, zone: &Zone) -> String {
    let (_, minutes) = on_clock(at, zone);
    tongue(locale).minute(minutes as u32 * 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_written_and_read_in_its_format() {
        let day = Day::from_ymd(2026, 11, 9);
        assert_eq!(format_date(day, "DD.MM.YYYY"), "09.11.2026");
        assert_eq!(format_date(day, "MM/DD/YYYY"), "11/09/2026");
        assert_eq!(format_date(day, "D.M.YYYY"), "9.11.2026");
        assert_eq!(read_date("09.11.2026", "DD.MM.YYYY"), Some(day));
        assert_eq!(read_date("9/11/2026", "DD.MM.YYYY"), Some(day));
        assert_eq!(
            read_date("2026-11-09", "MM/DD/YYYY"),
            Some(day),
            "a pasted ISO day reads"
        );
        assert_eq!(read_date("11092026", "MM/DD/YYYY"), Some(day));
        assert_eq!(read_date("31.11.2026", "DD.MM.YYYY"), None);
        assert_eq!(read_date("2026-11", ISO_DATE), None);
        assert_eq!(read_date("09.11.26", "DD.MM.YYYY"), None);
    }

    #[test]
    fn a_date_and_a_time_read_together() {
        let plain = TimeFormat::default();
        let read = |text: &str| read_date_time(text, "DD.MM.YYYY", &plain);
        let both = Some("2026-11-09T02:30".to_owned());
        assert_eq!(read("09.11.2026 02:30"), both);
        assert_eq!(read("9.11.2026, 230"), both);
        assert_eq!(read("2026-11-09T02:30"), both);
        assert_eq!(read("09.11.2026"), None);
        assert_eq!(read("09.11.2026 25:00"), None);
        assert_eq!(
            format_date_time("2026-11-09T02:30", "DD.MM.YYYY", &plain),
            "09.11.2026 02:30"
        );
    }

    #[test]
    fn a_wall_clock_goes_to_its_moment_and_back() {
        // two hours ahead until 01:00 UTC on 2026-10-25, one hour after
        let zone = Zone::with_rules("Oslo", |ms| if ms < 1_792_890_000_000 { 7_200_000 } else { 3_600_000 });
        let day = Day::from_ymd(2026, 11, 9);
        assert_eq!(on_clock(at_clock(day, 125, &zone), &zone), (day, 125));
        let twice = at_clock(Day::from_ymd(2026, 10, 25), 150, &zone);
        assert_eq!(write_instant(twice), "2026-10-25T00:30:00Z", "the first of the two");
    }

    #[test]
    fn a_time_reads_as_it_is_typed() {
        let plain = TimeFormat::default();
        assert_eq!(read_time_in("930", &plain).as_deref(), Some("09:30"));
        assert_eq!(read_time_in("9.30", &plain).as_deref(), Some("09:30"));
        assert_eq!(read_time_in("9:30 pm", &plain).as_deref(), Some("21:30"));
        assert_eq!(read_time_in("12a", &plain).as_deref(), Some("00:00"));
        assert_eq!(read_time_in("9", &plain).as_deref(), Some("09:00"));
        assert_eq!(read_time_in("24:00", &plain), None);
        assert_eq!(read_time_in("9:3", &plain), None);
        assert_eq!(read_time_in("23:59:30", &plain), None, "no seconds unless taken");
        let seconds = TimeFormat {
            seconds: true,
            ..TimeFormat::default()
        };
        assert_eq!(read_time_in("235930", &seconds).as_deref(), Some("23:59:30"));
        let twelve = TimeFormat {
            twelve: true,
            ..TimeFormat::default()
        };
        assert_eq!(format_time("17:30", &twelve), "5:30 PM");
        assert_eq!(format_time("00:15", &twelve), "12:15 AM");
        assert_eq!(format_time("23:59:30", &seconds), "23:59:30");
    }

    #[test]
    fn a_time_reads_with_the_words_it_is_written_with() {
        for words in [
            ["\u{5348}\u{524d}", "\u{5348}\u{5f8c}"],
            ["\u{3c0}.\u{3bc}.", "\u{3bc}.\u{3bc}."],
        ] {
            let format = TimeFormat {
                twelve: true,
                periods: words.map(Into::into),
                ..TimeFormat::default()
            };
            for time in ["09:30", "17:30"] {
                let written = format_time(time, &format);
                assert_eq!(read_time_in(&written, &format).as_deref(), Some(time), "{written}");
            }
        }
    }

    #[test]
    fn a_period_word_reads_in_its_short_forms() {
        let format = |words: [&str; 2]| TimeFormat {
            periods: words.map(Into::into),
            ..TimeFormat::default()
        };
        let read = |text: &str, words| read_time_in(text, &format(words));
        for text in ["2:30 pm", "2:30 P.M", "2:30p", "2:30 p.\u{a0}m."] {
            assert_eq!(read(text, ["a. m.", "p. m."]).as_deref(), Some("14:30"), "{text}");
        }
        assert_eq!(read("2:30 下", ["上午", "下午"]).as_deref(), Some("14:30"));
        assert_eq!(read("2:30 오", ["오전", "오후"]), None, "both words start with it");
        assert_eq!(read("2:30 .", ["AM", "PM"]), None);
        assert_eq!(read("pm", ["AM", "PM"]), None);
    }

    #[test]
    fn an_instant_falls_on_its_day_in_the_zone() {
        // Oslo in winter, an hour ahead
        let oslo = Zone::fixed("Europe/Oslo", 60);
        assert_eq!(
            day_of_instant("2026-11-08T23:00:00Z", &oslo),
            Some(Day::from_ymd(2026, 11, 9))
        );
        assert_eq!(
            instant_of_day(Day::from_ymd(2026, 11, 9), &oslo),
            "2026-11-08T23:00:00Z"
        );
        assert_eq!(
            day_of_instant("2026-11-09T00:30:00+01:00", &Zone::utc()),
            Some(Day::from_ymd(2026, 11, 8))
        );
        assert_eq!(instant_ms("2026-11-09"), None);
    }

    #[test]
    fn a_named_zone_keeps_its_summer_time() {
        let oslo = Zone::named("Europe/Oslo").expect("a zone every machine knows");
        let at = |instant: &str| oslo.offset_at(instant_ms(instant).expect("an instant")) / 60_000;
        assert_eq!((at("2026-01-15T12:00:00Z"), at("2026-07-15T12:00:00Z")), (60, 120));
        assert_eq!(oslo.name(), "Europe/Oslo");
        assert!(Zone::named("Harbor/Tidevann").is_none());
    }

    #[test]
    fn a_moment_is_written_as_its_locale_does() {
        let at = instant_ms("2026-11-20T14:29:59Z").unwrap();
        let utc = Zone::utc();
        assert_eq!(moment(at, false, "en-US", &utc), "2:29:59 PM");
        assert_eq!(moment(at, true, "en-US", &utc), "Nov 20, 2026, 2:29:59 PM");
        assert_eq!(moment(at, true, "nb-NO", &utc), "20. nov. 2026, 14:29:59");
        assert_eq!(short_day(utc.day_at(at), "en-US"), "Nov 20");
        assert_eq!(short_day(utc.day_at(at), "en-GB"), "20 Nov");
        assert_eq!(short_day(utc.day_at(at), "nb"), "20. nov.");
        assert_eq!(
            moment(at, true, "sv-SE", &Zone::fixed("CET", 60)),
            "20 nov. 2026 15:29:59"
        );
        assert_eq!(moment(at, true, "en-GB", &utc), "20 Nov 2026, 14:29:59");
        assert_eq!(moment(at, true, "de-DE", &utc), "20.11.2026, 14:29:59");
        assert_eq!(moment(0, true, "pt-BR", &utc), "1 de jan. de 1970, 00:00:00");
        let day = Day::from_ymd(2026, 11, 20);
        assert_eq!(short_day(day, "en-US"), "Nov 20");
        assert_eq!(short_day(day, "nb"), "20. nov.");
        assert_eq!(short_day(day, "ja-JP"), "11月20日");
    }
}
