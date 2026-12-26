//! Cron schedules of five fields. This module reads them, describes them in words and calculates
//! the next runs, with the rules of Vixie cron and cronie.

use std::collections::BTreeSet;

use gpui::{App, SharedString};

use crate::{Day, Zone, dates::on_clock, phrase, word};

/// A day of the month named by a rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DayRule {
    /// `L`.
    Last,
    /// `LW`.
    LastWeekday,
    /// `15W`: the weekday nearest a day, in its month.
    Nearest(u8),
}

/// A day of the week named by its place in the month: `5#2` or `5L`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WeekdayRule {
    weekday: u8,
    /// The last one without it.
    nth: Option<u8>,
}

/// A cron expression of five fields: minute, hour, day of the month, month, weekday. It can contain
/// names such as `mon` and `jan`. The day fields can also contain `?`, `L`, `LW`, `15W`, `5#2` and
/// `5L`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cron {
    minutes: Vec<u8>,
    hours: Vec<u8>,
    days: Vec<u8>,
    months: Vec<u8>,
    weekdays: Vec<u8>,
    day_rules: Vec<DayRule>,
    weekday_rules: Vec<WeekdayRule>,
    any_day: bool,
    any_weekday: bool,
    /// A day must be both one of the days and one of the weekdays: when both fields are given and
    /// one is a step over the whole of it. Otherwise a day that is either runs.
    both: bool,
    /// The minute or the hour starts with `*`: it runs on both passes of an hour the clock repeats.
    wild: bool,
}

struct FieldKind {
    min: u8,
    max: u8,
    names: &'static [&'static str],
    first: u8,
}

const fn numbers(min: u8, max: u8) -> FieldKind {
    FieldKind {
        min,
        max,
        names: &[],
        first: 0,
    }
}

const MINUTES: FieldKind = numbers(0, 59);
const HOURS: FieldKind = numbers(0, 23);
const DAYS: FieldKind = numbers(1, 31);
const MONTHS: FieldKind = FieldKind {
    min: 1,
    max: 12,
    names: &[
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ],
    first: 1,
};
const WEEKDAYS: FieldKind = FieldKind {
    min: 0,
    max: 7,
    names: &["sun", "mon", "tue", "wed", "thu", "fri", "sat"],
    first: 0,
};

/// Digits alone: a sign is none of a schedule's.
fn whole(text: &str) -> Option<u32> {
    let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    digits.then(|| text.parse().ok())?
}

impl FieldKind {
    fn value(&self, text: &str) -> Option<u8> {
        let name = text.to_ascii_lowercase();
        if let Some(at) = self.names.iter().position(|own| *own == name) {
            return Some(at as u8 + self.first);
        }
        let number = whole(text)?;
        (u32::from(self.min)..=u32::from(self.max))
            .contains(&number)
            .then_some(number as u8)
    }

    fn read(&self, text: &str) -> Option<Vec<u8>> {
        let mut out = BTreeSet::new();
        for part in text.split(',') {
            let (range, step) = match part.split_once('/') {
                Some((range, step)) => (range, Some(whole(step)?)),
                None => (part, None),
            };
            // one past the largest value steps nowhere
            let every = step.unwrap_or(1);
            if every == 0 || every > u32::from(self.max) {
                return None;
            }
            let (from, to) = match range.split_once('-') {
                _ if range == "*" => (self.min, self.max),
                Some((low, high)) => (self.value(low)?, self.value(high)?),
                None => {
                    let start = self.value(range)?;
                    (start, if step.is_some() { self.max } else { start })
                }
            };
            if to < from {
                return None;
            }
            out.extend((from..=to).step_by(every as usize));
        }
        Some(out.into_iter().collect())
    }
}

/// A rule read from a part of a field: none for a plain one, an error for one out of range.
type Ruled<T> = Result<Option<T>, ()>;

fn day_rule(part: &str) -> Ruled<DayRule> {
    let part = part.to_ascii_uppercase();
    match part.as_str() {
        "L" => return Ok(Some(DayRule::Last)),
        "LW" => return Ok(Some(DayRule::LastWeekday)),
        _ => {}
    }
    let Some(day) = part.strip_suffix('W').and_then(whole) else {
        return Ok(None);
    };
    match day {
        1..=31 => Ok(Some(DayRule::Nearest(day as u8))),
        _ => Err(()),
    }
}

fn weekday_rule(part: &str) -> Ruled<WeekdayRule> {
    let (name, nth) = match part.split_once('#') {
        Some((name, nth)) => (name, Some(whole(nth).filter(|_| nth.len() == 1).ok_or(())?)),
        None => match part.strip_suffix(['L', 'l']) {
            Some(name) if !name.is_empty() => (name, None),
            _ => return Ok(None),
        },
    };
    let weekday = WEEKDAYS.value(name).ok_or(())? % 7;
    match nth {
        Some(nth @ 1..=5) => Ok(Some(WeekdayRule {
            weekday,
            nth: Some(nth as u8),
        })),
        Some(_) => Err(()),
        None => Ok(Some(WeekdayRule { weekday, nth: None })),
    }
}

/// The values and the rules of a day field.
fn ruled<T>(text: &str, kind: &FieldKind, rule: impl Fn(&str) -> Ruled<T>) -> Option<(Vec<u8>, Vec<T>)> {
    let (mut plain, mut rules) = (Vec::new(), Vec::new());
    for part in text.split(',') {
        match rule(part).ok()? {
            Some(rule) => rules.push(rule),
            None => plain.push(part),
        }
    }
    let values = match plain.is_empty() {
        true => Vec::new(),
        false => kind.read(&plain.join(","))?,
    };
    Some((values, rules))
}

impl DayRule {
    /// Whether the day `at` of a month of `length` days, which falls on `weekday`, is the one named.
    fn names(self, at: i32, weekday: i32, length: i32) -> bool {
        let on = |day: i32| (weekday + day - at).rem_euclid(7);
        match self {
            Self::Last => at == length,
            Self::LastWeekday => {
                at == length
                    - match on(length) {
                        6 => 1,
                        0 => 2,
                        _ => 0,
                    }
            }
            Self::Nearest(day) => {
                let day = i32::from(day);
                // it never leaves the month: Saturday the 1st runs Monday the 3rd
                let runs = match on(day) {
                    6 if day == 1 => 3,
                    6 => day - 1,
                    0 if day == length => day - 2,
                    0 => day + 1,
                    _ => day,
                };
                day <= length && at == runs
            }
        }
    }
}

const MINUTE: i64 = 60_000;
/// How far ahead a run is looked for: a leap day's comes within eight years.
const DAYS_AHEAD: i32 = 366 * 8;

impl Cron {
    /// Reads an expression. It is `None` for text that is not an expression of five fields.
    pub fn parse(expression: &str) -> Option<Self> {
        let parts: Vec<&str> = expression.split_whitespace().collect();
        let [minute, hour, day, month, weekday] = parts[..] else {
            return None;
        };
        let any = |part| if part == "?" { "*" } else { part };
        let (day, weekday) = (any(day), any(weekday));
        let (days, day_rules) = ruled(day, &DAYS, day_rule)?;
        let (weekdays, weekday_rules) = ruled(weekday, &WEEKDAYS, weekday_rule)?;
        let weekdays: BTreeSet<u8> = weekdays.into_iter().map(|day| day % 7).collect();
        Some(Self {
            minutes: MINUTES.read(minute)?,
            hours: HOURS.read(hour)?,
            days,
            months: MONTHS.read(month)?,
            weekdays: weekdays.into_iter().collect(),
            day_rules,
            weekday_rules,
            any_day: day == "*",
            any_weekday: weekday == "*",
            both: day != "*" && weekday != "*" && (day.starts_with('*') || weekday.starts_with('*')),
            wild: minute.starts_with('*') || hour.starts_with('*'),
        })
    }

    fn runs_on(&self, date: Day) -> bool {
        let (year, month, at) = date.ymd();
        if !self.months.contains(&(month as u8)) {
            return false;
        }
        // cron's weeks start on Sunday
        let (at, weekday) = (at as i32, (date.weekday() as i32 + 1) % 7);
        let length = Day::days_in(year, month) as i32;
        let day = self.days.contains(&(at as u8)) || self.day_rules.iter().any(|rule| rule.names(at, weekday, length));
        let week = self.weekdays.contains(&(weekday as u8))
            || self.weekday_rules.iter().any(|rule| {
                i32::from(rule.weekday) == weekday
                    && match rule.nth {
                        None => at + 7 > length,
                        Some(nth) => (at + 6) / 7 == i32::from(nth),
                    }
            });
        match (self.any_day, self.any_weekday) {
            (true, true) => true,
            (true, false) => week,
            (false, true) => day,
            _ if self.both => day && week,
            _ => day || week,
        }
    }

    /// The next `count` run times after `from`, on the wall clock of `zone`. There are fewer when
    /// no more runs occur within eight years.
    ///
    /// A time that the clock skips in spring runs one time, when the clock changes. For a time that
    /// occurs twice in autumn, the schedule runs the first time. It runs both times when the minute
    /// or the hour starts with `*`.
    pub fn next_runs(&self, from: i64, count: usize, zone: &Zone) -> Vec<i64> {
        let mut runs: Vec<i64> = Vec::new();
        let (start, _) = on_clock(from, zone);
        for ahead in 0..DAYS_AHEAD {
            if runs.len() >= count {
                break;
            }
            let day = Day(start.0 + ahead);
            if !self.runs_on(day) {
                continue;
            }
            let midnight = i64::from(day.0) * 1440 * MINUTE;
            let times = self
                .hours
                .iter()
                .flat_map(|hour| self.minutes.iter().map(move |minute| (hour, minute)));
            let mut today: Vec<i64> = times
                .flat_map(|(hour, minute)| {
                    let wall = midnight + (i64::from(*hour) * 60 + i64::from(*minute)) * MINUTE;
                    moments(wall, midnight, zone, self.wild)
                })
                .collect();
            today.sort_unstable();
            today.dedup();
            let last = runs.last().copied().unwrap_or(from).max(from);
            runs.extend(today.into_iter().filter(|at| *at > last));
        }
        runs.truncate(count);
        runs
    }
}

/// The moments a wall clock in `zone` shows `wall`, a time of the day that starts at `midnight`: one,
/// or with `both` the two passes of an hour the clock repeats; the moment it jumps for one it skips.
fn moments(wall: i64, midnight: i64, zone: &Zone, both: bool) -> Vec<i64> {
    let before = zone.offset_at(midnight - 720 * MINUTE);
    let after = zone.offset_at(midnight + 2160 * MINUTE);
    if before == after {
        return vec![wall - before];
    }
    let (first, second) = (wall - before.max(after), wall - before.min(after));
    let mut passes: Vec<i64> = [first, second]
        .into_iter()
        .filter(|at| at + zone.offset_at(*at) == wall)
        .collect();
    if passes.is_empty() {
        let (mut low, mut high) = (first, second);
        while high - low > MINUTE {
            let middle = low + (high - low) / 2 / MINUTE * MINUTE;
            match zone.offset_at(middle) == after {
                true => high = middle,
                false => low = middle,
            }
        }
        return vec![high];
    }
    if !both {
        passes.truncate(1);
    }
    passes
}

/// The even step values go on by from a field's first to its last, as `*/n` writes it.
fn step(values: &[u8], min: u8, max: u8) -> Option<u8> {
    let [first, second, ..] = values else { return None };
    let step = second - first;
    let even = values
        .iter()
        .enumerate()
        .all(|(at, value)| usize::from(*value) == usize::from(min) + at * usize::from(step));
    (even && max - values[values.len() - 1] < step).then_some(step)
}

/// Whether they go on without a gap, one alone included.
fn runs_on(values: &[u8]) -> bool {
    !values.is_empty() && values.windows(2).all(|pair| pair[1] == pair[0] + 1)
}

fn listed(items: Vec<SharedString>, cx: &App) -> SharedString {
    let Some((last, before)) = items.split_last() else {
        return SharedString::default();
    };
    if before.is_empty() {
        return last.clone();
    }
    let before = before.join(word(cx, "cron.separator").as_ref());
    format!("{before}{}{last}", word(cx, "cron.lastSeparator")).into()
}

fn figures(values: &[u8], cx: &App) -> SharedString {
    listed(values.iter().map(|value| value.to_string().into()).collect(), cx)
}

fn ordinal(day: u8, cx: &App) -> SharedString {
    phrase(cx, "cron.ordinal", &[("number", usize::from(day).into())])
}

fn weekday(day: u8, cx: &App) -> SharedString {
    word(cx, &format!("cron.dayNames.{day}"))
}

impl Cron {
    /// The schedule in the words of the app: "At 02:00 on weekdays".
    pub fn describe(&self, cx: &App) -> SharedString {
        let (time, recurs) = self.time_words(cx);
        let day = self.day_words(cx);
        let lead = match day.is_empty() && !recurs {
            true => phrase(cx, "cron.daily", &[("time", time.into())]),
            false => time,
        };
        let mut parts = vec![lead];
        parts.extend(Some(day).filter(|day| !day.is_empty()));
        if self.months.len() < 12 {
            let names = self.months.iter();
            let names = names.map(|month| word(cx, &format!("cron.monthNames.{}", month - 1)));
            let names = listed(names.collect(), cx);
            parts.push(phrase(cx, "cron.inMonths", &[("months", names.into())]));
        }
        let line = parts.join(" ");
        let mut letters = line.chars();
        let first = letters.next().into_iter().flat_map(char::to_uppercase);
        first.chain(letters).collect::<String>().into()
    }

    /// When in a day it runs, and whether that says how often by itself.
    fn time_words(&self, cx: &App) -> (SharedString, bool) {
        let clock = |hour: u8, minute: u8| SharedString::from(format!("{hour:02}:{minute:02}"));
        let (first, last) = (self.hours[0], self.hours[self.hours.len() - 1]);
        let between = |from: u8, to: u8| [("from", clock(first, from).into()), ("to", clock(last, to).into())];
        let every_minute = self.minutes.len() == 60;
        let every_hour = self.hours.len() == 24;
        let minutes = step(&self.minutes, 0, 59).map(usize::from);
        let hours = step(&self.hours, 0, 23).map(usize::from);
        let one = (self.minutes.len() == 1).then(|| self.minutes[0]);
        let times = self.hours.len() * self.minutes.len();
        let time = match (one, minutes) {
            _ if every_minute && every_hour => word(cx, "cron.everyMinute"),
            _ if every_minute && runs_on(&self.hours) => phrase(cx, "cron.everyMinuteBetween", &between(0, 59)),
            _ if every_minute => {
                let hours = figures(&self.hours, cx);
                phrase(cx, "cron.everyMinuteOfHours", &[("hours", hours.into())])
            }
            (_, Some(step)) if every_hour => phrase(cx, "cron.everyMinutes", &[("step", step.into())]),
            (Some(minute), _) if every_hour => phrase(cx, "cron.everyHour", &[("minute", usize::from(minute).into())]),
            (Some(minute), _) if hours.is_some() => {
                let step = hours.unwrap_or_default();
                let args = [("step", step.into()), ("minute", usize::from(minute).into())];
                phrase(cx, "cron.everyHours", &args)
            }
            (Some(minute), _) if self.hours.len() > 2 && runs_on(&self.hours) => {
                phrase(cx, "cron.hourly", &between(minute, minute))
            }
            (_, Some(step)) if times > 4 && runs_on(&self.hours) => {
                let [from, to] = between(0, 59);
                phrase(cx, "cron.minutesBetween", &[("step", step.into()), from, to])
            }
            _ if times <= 4 => {
                let times = self.hours.iter();
                let times = times.flat_map(|hour| self.minutes.iter().map(|minute| clock(*hour, *minute)));
                let times = listed(times.collect(), cx);
                return (phrase(cx, "cron.at", &[("times", times.into())]), false);
            }
            _ => {
                let (minutes, hours) = (figures(&self.minutes, cx), figures(&self.hours, cx));
                let args = [("minutes", minutes.into()), ("hours", hours.into())];
                return (phrase(cx, "cron.minutesOfHours", &args), false);
            }
        };
        (time, true)
    }

    fn day_words(&self, cx: &App) -> SharedString {
        let mut days = Vec::new();
        match step(&self.days, 1, 31).filter(|step| *step > 1) {
            _ if self.days.is_empty() => {}
            Some(step) => days.push(phrase(cx, "cron.everyNthDay", &[("nth", ordinal(step, cx).into())])),
            None => {
                let names = listed(self.days.iter().map(|day| ordinal(*day, cx)).collect(), cx);
                days.push(phrase(cx, "cron.onDays", &[("days", names.into())]));
            }
        }
        days.extend(self.day_rules.iter().map(|rule| match rule {
            DayRule::Last => word(cx, "cron.lastDay"),
            DayRule::LastWeekday => word(cx, "cron.lastWeekday"),
            DayRule::Nearest(day) => phrase(cx, "cron.nearestWeekday", &[("day", ordinal(*day, cx).into())]),
        }));
        let mut week = Vec::new();
        if !self.weekdays.is_empty() {
            week.push(self.weekday_words(cx));
        }
        week.extend(self.weekday_rules.iter().map(|rule| {
            let day = weekday(rule.weekday, cx);
            match rule.nth {
                None => phrase(cx, "cron.lastOf", &[("day", day.into())]),
                Some(nth) => {
                    let args = [("nth", ordinal(nth, cx).into()), ("day", day.into())];
                    phrase(cx, "cron.nthOf", &args)
                }
            }
        }));
        match (self.any_day, self.any_weekday) {
            (true, true) => SharedString::default(),
            (true, false) => listed(week, cx),
            (false, true) => listed(days, cx),
            (false, false) => {
                let args = [("days", listed(days, cx).into()), ("weekdays", listed(week, cx).into())];
                phrase(cx, if self.both { "cron.both" } else { "cron.either" }, &args)
            }
        }
    }

    fn weekday_words(&self, cx: &App) -> SharedString {
        match self.weekdays[..] {
            [1, 2, 3, 4, 5] => return word(cx, "cron.weekdays"),
            [0, 6] => return word(cx, "cron.weekends"),
            _ => {}
        }
        // a week as it is said starts on Monday
        let mut places: Vec<u8> = self.weekdays.iter().map(|day| (day + 6) % 7).collect();
        places.sort_unstable();
        let name = |place: u8| weekday((place + 1) % 7, cx);
        if places.len() > 2 && runs_on(&places) {
            let args = [
                ("from", name(places[0]).into()),
                ("to", name(places[places.len() - 1]).into()),
            ];
            return phrase(cx, "cron.weekdayRange", &args);
        }
        let days = listed(places.into_iter().map(name).collect(), cx);
        phrase(cx, "cron.onWeekdays", &[("days", days.into())])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::{instant_ms, write_instant};

    fn runs(expression: &str, from: &str, count: usize, zone: &Zone) -> Vec<String> {
        let cron = Cron::parse(expression).expect("an expression");
        let runs = cron.next_runs(instant_ms(from).unwrap(), count, zone);
        runs.into_iter().map(|at| write_instant(at)[..16].to_owned()).collect()
    }

    #[test]
    fn what_is_no_schedule_is_refused() {
        for text in [
            "",
            "* * * *",
            "* * * * * *",
            "60 * * * *",
            "* * 0 * *",
            "*/0 * * * *",
            "*/60 * * * *",
            "5-2 * * * *",
            "+5 * * * *",
            "* * 32W * *",
            "* * * * 5#6",
            "a * * * *",
        ] {
            assert_eq!(Cron::parse(text), None, "{text}");
        }
        assert!(Cron::parse("0 2 ? jan-mar mon,5#2,friL").is_some());
    }

    #[test]
    fn the_next_runs_are_counted() {
        let utc = Zone::utc();
        let from = "2026-11-06T01:30:00Z";
        assert_eq!(
            runs("0 2 * * 1-5", from, 3, &utc),
            ["2026-11-06T02:00", "2026-11-09T02:00", "2026-11-10T02:00"]
        );
        assert_eq!(runs("0 0 29 2 *", from, 1, &utc), ["2028-02-29T00:00"]);
        assert!(runs("0 0 30 2 *", from, 5, &utc).is_empty());
        assert_eq!(
            runs("0 9 L * *", from, 2, &utc),
            ["2026-11-30T09:00", "2026-12-31T09:00"]
        );
        assert_eq!(runs("0 9 * * 5#2", from, 1, &utc), ["2026-11-13T09:00"]);
        // the 1st of August 2026 is a Saturday
        assert_eq!(
            runs("0 9 1W * *", "2026-07-31T10:00:00Z", 1, &utc),
            ["2026-08-03T09:00"]
        );
        // either field, but both where one steps over the whole
        assert_eq!(runs("0 0 13 * fri", from, 2, &utc).len(), 2);
        assert_eq!(runs("0 0 */2 * sun", from, 1, &utc), ["2026-11-15T00:00"]);
    }

    /// An hour ahead of UTC, and two from the last Sunday of March to that of October 2026.
    fn north() -> Zone {
        Zone::with_rules("North", |ms| {
            let summer = instant_ms("2026-03-29T01:00:00Z").unwrap()..instant_ms("2026-10-25T01:00:00Z").unwrap();
            if summer.contains(&ms) { 7_200_000 } else { 3_600_000 }
        })
    }

    #[test]
    fn a_change_of_clocks_neither_drops_a_run_nor_repeats_it() {
        let spring = "2026-03-28T12:00:00Z";
        assert_eq!(
            runs("30 2 * * *", spring, 2, &north()),
            ["2026-03-29T01:00", "2026-03-30T00:30"]
        );
        let autumn = "2026-10-24T23:30:00Z";
        assert_eq!(
            runs("30 2 * * *", autumn, 2, &north()),
            ["2026-10-25T00:30", "2026-10-26T01:30"]
        );
        assert_eq!(
            runs("0 * * * *", autumn, 3, &north()),
            ["2026-10-25T00:00", "2026-10-25T01:00", "2026-10-25T02:00"]
        );
    }

    #[gpui::test]
    fn a_schedule_is_said_in_words(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            for (expression, words) in [
                ("* * * * *", "Every minute"),
                ("*/15 * * * *", "Every 15 minutes"),
                ("0 * * * *", "Every hour, on the hour"),
                ("5 */6 * * *", "Every 6 hours at 5 minutes past"),
                ("0 2 * * *", "Every day at 02:00"),
                ("0 2,14 * * 1-5", "At 02:00 and 14:00 on weekdays"),
                ("0 9-17 * * *", "Every hour from 09:00 to 17:00"),
                ("*/10 9-17 * * *", "Every 10 minutes from 09:00 to 17:59"),
                ("* 2,14 * * *", "Every minute of hours 2 and 14"),
                ("0 9 * * 5#2", "At 09:00 on the 2nd Friday of the month"),
                ("0 9 L * *", "At 09:00 on the last day of the month"),
                ("0 6 1,15 * *", "At 06:00 on the 1st and 15th"),
                ("0 6 */2 * *", "At 06:00 on every 2nd day of the month"),
                (
                    "0 6 * jan,jul 1-4",
                    "At 06:00 on Monday to Thursday in January and July",
                ),
                ("0 6 13 * fri", "At 06:00 on the 13th or on Friday"),
            ] {
                let cron = Cron::parse(expression).expect("an expression");
                assert_eq!(cron.describe(cx).as_ref(), words, "{expression}");
            }
        });
    }
}
