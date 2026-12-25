//! Days and times as the fields write and read them, after sokkel-ui's `lib/dates`: a day in a
//! format such as `DD.MM.YYYY`, a time on a 24 or a 12-hour clock, and an instant read as the day
//! it falls on in a zone.

use std::fmt;
use std::sync::Arc;

use crate::Day;
use crate::tongue::tongue;

/// The way a field writes a day unless told otherwise.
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

/// A day written for a reader in `format`: `2026-11-09` as `09.11.2026` in `DD.MM.YYYY`. `M` and
/// `D` write the month and the day without a leading zero.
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

/// The day typed in `text`, or `None` when it is not one: the year, month and day read in the
/// format's order, split by any of `- . /` or spaces, or as eight digits in a row; a year written
/// first is read as year, month, day in any format, so a pasted ISO day always reads. The year takes
/// four digits, and the day must be in its month.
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

/// How a time is written: on a 24 or a 12-hour clock, with or without seconds, and the 12-hour
/// clock's words for before and after noon.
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

/// A time (`HH:mm` or `HH:mm:ss`) written for a reader: `14:30`, or `2:30 PM` on a 12-hour clock.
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

/// The time typed in `text`, as `HH:mm` (`HH:mm:ss` with seconds), or `None` when it is not one.
/// Hours, minutes and seconds are split by `:` or `.`, or typed as digits in a row (`930`, `0930`);
/// minutes and seconds take two digits. A period word at the end (`pm`, or its first letter) reads
/// the hour on a 12-hour clock, whichever clock the field writes; without one the hour is read from
/// 0 to 23. Seconds are read only when the time takes them.
pub fn read_time_in(text: &str, format: &TimeFormat) -> Option<String> {
    let plain = |word: &str| word.to_lowercase().replace('.', "");
    let typed = text.trim().to_lowercase();
    // a word the clock itself writes, whatever letters it is in, before the short forms
    let own = format.periods.iter().enumerate().filter_map(|(at, word)| {
        let word = word.trim().to_lowercase();
        let time = typed.strip_suffix(&word).filter(|_| !word.is_empty())?;
        Some((word.len(), at, time.len()))
    });
    let own = own.max().map(|(_, at, cut)| (at, cut));
    let ascii = typed
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_ascii_alphabetic() || *c == '.')
        .last()
        .map_or(typed.len(), |(at, _)| at);
    let cut = own.map_or(ascii, |(_, cut)| cut);
    let time = typed[..cut].trim_end();
    let mut period = own.map(|(at, _)| at);
    if own.is_none() && cut < typed.len() {
        let said = plain(&typed[cut..]);
        period = Some(format.periods.iter().position(|word| {
            let word = plain(word);
            word == said || word.chars().next().is_some_and(|c| c.to_string() == said)
        })?);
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

/// A time with seconds when `seconds` and without them when not: `08:00` as `08:00:00`.
pub fn fit_seconds(value: &str, seconds: bool) -> String {
    let short = value.len() == 5;
    match (seconds, short) {
        (true, true) => format!("{value}:00"),
        (false, false) => value[..5.min(value.len())].to_owned(),
        _ => value.to_owned(),
    }
}

/// Whether time `a` comes before time `b`, each `HH:mm` or `HH:mm:ss`.
pub fn time_before(a: &str, b: &str) -> bool {
    fit_seconds(a, true) < fit_seconds(b, true)
}

/// A date and a time (`YYYY-MM-DDTHH:mm`, `:ss` optional) written for a reader, a space between
/// them, each as its format says.
pub fn format_date_time(value: &str, date: &str, time: &TimeFormat) -> String {
    let (day, clock) = value.split_once('T').unwrap_or((value, "00:00"));
    let day = Day::parse(day).map_or_else(|| day.to_owned(), |day| format_date(day, date));
    format!("{day} {}", format_time(clock, time))
}

/// The date and the time typed in `text`, as `YYYY-MM-DDTHH:mm`, or `None` when it is not both: a
/// date as [`read_date`] reads it, a space, a comma or a `T`, then a time as [`read_time_in`] does.
pub fn read_date_time(text: &str, date: &str, time: &TimeFormat) -> Option<String> {
    let text = text.trim();
    // no date holds one of these, so the first ends it
    let cut = text.find(|c: char| c.is_whitespace() || matches!(c, 'T' | 't' | ','))?;
    let clock = text[cut..].trim_start();
    let clock = clock.strip_prefix(['T', 't', ',']).unwrap_or(clock).trim_start();
    let (day, clock) = (read_date(&text[..cut], date)?, read_time_in(clock, time)?);
    Some(format!("{day}T{clock}"))
}

/// The times of a day every `step` minutes from midnight, as `HH:mm`.
pub fn times_of_day(step: u32) -> Vec<String> {
    let step = step.max(1);
    (0..24 * 60)
        .step_by(step as usize)
        .map(|minutes| format!("{:02}:{:02}", minutes / 60, minutes % 60))
        .collect()
}

const DAY_MS: i64 = 86_400_000;

/// A zone a moment is read in: its name and how far its wall clock runs ahead of UTC at each
/// moment. The parts read the app's ([`crate::set_zone`]) unless given one of their own.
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
    /// UTC, whose wall clock is UTC's.
    pub fn utc() -> Self {
        Self::fixed("UTC", 0)
    }

    /// The zone this machine is set to; UTC where that cannot be told.
    pub fn system() -> Self {
        Self::of(jiff::tz::TimeZone::system())
    }

    /// A zone by its IANA name, such as `Europe/Oslo`; `None` for one the machine does not know.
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

    /// A zone whose clock runs `minutes` ahead of UTC all year.
    pub fn fixed(name: impl Into<String>, minutes: i64) -> Self {
        Self {
            name: name.into(),
            offset: Arc::new(move |_| minutes * 60_000),
        }
    }

    /// A zone by a name and rules of the app's own: how far its wall clock runs ahead of UTC,
    /// in milliseconds, at a moment given as milliseconds since the epoch.
    pub fn with_rules(name: impl Into<String>, offset: impl Fn(i64) -> i64 + Send + Sync + 'static) -> Self {
        Self {
            name: name.into(),
            offset: Arc::new(offset),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The day `ms` falls on, on its wall clock.
    pub fn day_at(&self, ms: i64) -> Day {
        Day((ms + self.offset_at(ms)).div_euclid(DAY_MS) as i32)
    }

    /// How far the wall clock runs ahead of UTC at `ms`, in milliseconds.
    pub fn offset_at(&self, ms: i64) -> i64 {
        (self.offset)(ms)
    }
}

/// A moment, as milliseconds since the epoch, read from an ISO 8601 instant: `2026-11-08T23:00:00Z`
/// or with an offset, `2026-11-09T00:00:00+01:00`; seconds and their fraction may be left out.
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

/// An instant written in UTC, as `2026-11-08T23:00:00Z`.
pub fn write_instant(ms: i64) -> String {
    let day = Day(ms.div_euclid(DAY_MS) as i32);
    let rest = ms.rem_euclid(DAY_MS) / 1000;
    format!("{day}T{:02}:{:02}:{:02}Z", rest / 3600, rest / 60 % 60, rest % 60)
}

/// The day an instant falls on, on `zone`'s wall clock.
pub fn day_of_instant(instant: &str, zone: &Zone) -> Option<Day> {
    Some(zone.day_at(instant_ms(instant)?))
}

/// The instant a day's first moment on `zone`'s wall clock stands for, written in UTC: 9 November
/// in Oslo is `2026-11-08T23:00:00Z`. A first moment the clock skips when it springs forward is
/// moved on by the gap; one it shows twice is its first, as the web's `instantOf` reads it.
pub fn instant_of_day(day: Day, zone: &Zone) -> String {
    write_instant(at_clock(day, 0, zone))
}

/// The moment `zone`'s wall clock shows `minutes` past midnight on a day, as [`on_clock`] reads it
/// back; a time the clock skips or shows twice as [`instant_of_day`] says.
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

/// A moment on `zone`'s wall clock: its day, and the minutes since that day's midnight.
pub fn on_clock(at: i64, zone: &Zone) -> (Day, i64) {
    let at = at + zone.offset_at(at);
    (Day(at.div_euclid(DAY_MS) as i32), at.rem_euclid(DAY_MS) / 60_000)
}

/// The time a moment has on `zone`'s wall clock: `14:05`.
pub fn clock_time(at: i64, zone: &Zone) -> String {
    let (_, minutes) = on_clock(at, zone);
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// A day of this year as `Intl.DateTimeFormat`'s short month and day in `locale`: `Nov 20`,
/// `20 Nov` in en-GB, `20. nov.` in nb-NO.
pub fn short_day(day: Day, locale: &str) -> String {
    tongue(locale).day(day, "MMMd")
}

/// A day as `Intl.DateTimeFormat`'s medium date in `locale`: `Nov 20, 2026`, `20. nov. 2026` in nb-NO.
pub fn medium_day(day: Day, locale: &str) -> String {
    tongue(locale).day(day, "MMMdyyyy")
}

/// A day with the parts ICU's `skeleton` names, in the order and the words of `locale`: `EEEMMMd` is
/// `Thu, Dec 3` in en-US and `tor. 3. des.` in nb-NO, `MMMMyyyy` is `December 2026`.
pub fn day_words(day: Day, skeleton: &str, locale: &str) -> String {
    tongue(locale).day(day, skeleton)
}

/// A moment in milliseconds since the epoch as `Intl.DateTimeFormat`'s medium time in `locale` on
/// `zone`'s wall clock, and its medium date before it with `date`: `Nov 20, 2026, 2:29:59 PM` in
/// en-US, `20. nov. 2026, 14:29:59` in nb-NO.
pub fn moment(at: i64, date: bool, locale: &str, zone: &Zone) -> String {
    let seconds = (at + zone.offset_at(at)).div_euclid(1000);
    let day = Day(seconds.div_euclid(86_400) as i32);
    tongue(locale).moment(day, seconds.rem_euclid(86_400) as u32, date)
}

/// A moment as `Intl.DateTimeFormat`'s hour and minute in `locale` on `zone`'s wall clock:
/// `2:29 PM` in en-US, `14:29` in nb-NO.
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
