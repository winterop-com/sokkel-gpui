//! How an event repeats, after sokkel-ui's `calendar/repeat`: the rule, the days of the rule, and the rule in words.

use gpui::{App, SharedString};

use crate::{
    Arg, Day, WeekStart,
    words::{fill, word},
};

/// The unit of a repeating event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RepeatFrequency {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

impl RepeatFrequency {
    pub const ALL: [RepeatFrequency; 4] = [Self::Daily, Self::Weekly, Self::Monthly, Self::Yearly];

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
            Self::Yearly => "yearly",
        }
    }
}

/// A rule for every `interval` days, weeks, months or years, from the first day of an event. A weekly event is on
/// `weekdays`. A monthly event is on the date of its first day, and a yearly event is on its first day. The rule ends
/// on its last day (`until`), after a number of times (`count`), or never.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepeatRule {
    pub frequency: RepeatFrequency,
    /// The number of days, weeks, months or years between two events. With 1, the event is on every one.
    pub interval: u32,
    /// The weekdays of a weekly event, from 0 for Sunday to 6 for Saturday. If it is empty, the event is on the weekday
    /// of its first day.
    pub weekdays: Vec<u32>,
    /// The last day that the event can be on.
    pub until: Option<Day>,
    /// The total number of times, with the first one included.
    pub count: Option<u32>,
}

impl RepeatRule {
    /// Every day, week, month or year of `frequency`, with no end.
    pub fn new(frequency: RepeatFrequency) -> Self {
        Self {
            frequency,
            interval: 1,
            weekdays: Vec::new(),
            until: None,
            count: None,
        }
    }

    pub fn interval(mut self, interval: u32) -> Self {
        self.interval = interval;
        self
    }

    pub fn weekdays(mut self, weekdays: impl IntoIterator<Item = u32>) -> Self {
        self.weekdays = weekdays.into_iter().collect();
        self
    }

    pub fn until(mut self, until: Day) -> Self {
        self.until = Some(until);
        self
    }

    pub fn count(mut self, count: u32) -> Self {
        self.count = Some(count);
        self
    }

    pub(super) fn every(&self) -> u32 {
        self.interval.max(1)
    }

    /// A weekly rule's weekdays in the week's order from `week_start`, its first day's weekday
    /// without them.
    pub(super) fn falls_on(&self, first: Day, week_start: WeekStart) -> Vec<u32> {
        let mut days = match self.weekdays.is_empty() {
            true => vec![weekday_of(first)],
            false => self.weekdays.clone(),
        };
        days.sort_unstable_by_key(|day| into_week(*day, week_start));
        days.dedup();
        days
    }

    /// Whether a weekly rule falls on Monday to Friday, every week.
    pub(super) fn is_working_days(&self, first: Day) -> bool {
        self.frequency == RepeatFrequency::Weekly
            && self.every() == 1
            && self.falls_on(first, WeekStart::Monday) == WORKING_DAYS
    }
}

/// Monday to Friday, as the weekdays of a weekly rule.
pub const WORKING_DAYS: [u32; 5] = [1, 2, 3, 4, 5];

/// The most steps `repeat_days` walks a rule, so a rule that never ends stops.
const STEPS: i32 = 20_000;

/// A day's weekday as the rule numbers it: 0 for Sunday to 6 for Saturday.
pub(super) fn weekday_of(day: Day) -> u32 {
    (day.weekday() + 1) % 7
}

pub(super) fn first_weekday(week_start: WeekStart) -> u32 {
    match week_start {
        WeekStart::Monday => 1,
        WeekStart::Sunday => 0,
    }
}

/// How far into the week from `week_start` a weekday falls.
fn into_week(day: u32, week_start: WeekStart) -> u32 {
    (day + 7 - first_weekday(week_start)) % 7
}

/// The days of a rule, in order, from `from` and before `to`. `first` is the first day of the event. A monthly or
/// yearly rule skips a month or a year that does not have the date (the 31st, February 29). Days before `from` still
/// count toward `count`. Without a rule, the result is only the first day.
pub fn repeat_days(rule: Option<&RepeatRule>, first: Day, from: Day, to: Day, week_start: WeekStart) -> Vec<Day> {
    let Some(rule) = rule else {
        return Vec::from_iter((first >= from && first < to).then_some(first));
    };
    let every = rule.every() as i32;
    let mut found = Vec::new();
    let mut made = 0;
    // takes a day in order; false once the walk is past its end
    let mut take = |day: Day| -> bool {
        if day >= to || rule.until.is_some_and(|until| day > until) || rule.count.is_some_and(|count| made >= count) {
            return false;
        }
        made += 1;
        if day >= from {
            found.push(day);
        }
        true
    };
    if rule.frequency == RepeatFrequency::Weekly {
        let days = rule.falls_on(first, week_start);
        let monday = first.plus(-week_start.place(first));
        (0..STEPS)
            .flat_map(|step| {
                days.iter()
                    .map(move |day| monday.plus(step * every * 7 + into_week(*day, week_start) as i32))
            })
            .filter(|day| *day >= first)
            .all(&mut take);
        return found;
    }
    for step in 0..STEPS {
        let months = match rule.frequency {
            RepeatFrequency::Yearly => 12,
            RepeatFrequency::Monthly => 1,
            _ => {
                if !take(first.plus(step * every)) {
                    break;
                }
                continue;
            }
        };
        let day = first.plus_months(step * every * months);
        // a month without the date is skipped
        let skipped = day.ymd().2 != first.ymd().2;
        if skipped && day < to {
            continue;
        }
        if skipped || !take(day) {
            break;
        }
    }
    found
}

/// Names as en-US's conjunction list joins them: `Monday, Wednesday, and Friday`.
fn joined(names: &[SharedString]) -> String {
    match names {
        [] => String::new(),
        [one] => one.to_string(),
        [a, b] => format!("{a} and {b}"),
        [head @ .., last] => format!("{}, and {last}", head.join(", ")),
    }
}

/// The rule in one line with its end, as below an event: `Every week on Monday and Thursday, until January 14, 2027`,
/// `Every 2 months on the 5th, 10 times`.
pub fn describe_repeat(rule: &RepeatRule, first: Day, week_start: WeekStart, cx: &App) -> SharedString {
    describe(&|id| word(cx, id), rule, first, week_start).into()
}

fn describe(message: &dyn Fn(&str) -> SharedString, rule: &RepeatRule, first: Day, week_start: WeekStart) -> String {
    let say = |name: &str, args: &[(&str, Arg)]| fill(&message(&format!("repeatField.{name}")), args);
    let frequency = match rule.is_working_days(first) {
        true => "weekdays",
        false => rule.frequency.id(),
    };
    let names: Vec<SharedString> = rule
        .falls_on(first, week_start)
        .iter()
        .map(|day| say("weekdayName", &[("day", day.to_string().into())]).into())
        .collect();
    let line = say(
        "describe",
        &[
            ("frequency", frequency.into()),
            ("every", (rule.every() as usize).into()),
            ("days", joined(&names).into()),
            ("day", (first.ymd().2 as usize).into()),
            ("date", first.into()),
        ],
    );
    let end = if let Some(until) = rule.until {
        say(
            "endsUntil",
            &[("day", say("lastDay", &[("date", until.into())]).into())],
        )
    } else if let Some(count) = rule.count {
        say("endsCount", &[("count", (count as usize).into())])
    } else {
        return line;
    };
    say("withEnd", &[("line", line.into()), ("end", end.into())])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::english;

    fn day(text: &str) -> Day {
        Day::parse(text).expect("a day")
    }

    /// Thursday, December 3, 2026.
    fn first() -> Day {
        day("2026-12-03")
    }

    fn custom() -> RepeatRule {
        RepeatRule::new(RepeatFrequency::Weekly)
            .interval(2)
            .weekdays([1, 4])
            .count(10)
    }

    fn said(rule: &RepeatRule) -> String {
        describe(&|id| english()[id].clone(), rule, first(), WeekStart::Monday)
    }

    #[test]
    fn a_rule_is_said_with_its_end() {
        assert_eq!(said(&custom()), "Every 2 weeks on Monday and Thursday, 10 times");
        assert_eq!(
            said(&RepeatRule::new(RepeatFrequency::Monthly).until(day("2027-03-03"))),
            "Every month on the 3rd, until March 3, 2027"
        );
        assert_eq!(
            said(&RepeatRule::new(RepeatFrequency::Daily).count(1)),
            "Every day, once"
        );
        assert_eq!(
            said(&RepeatRule::new(RepeatFrequency::Yearly)),
            "Every year on December 3"
        );
        assert_eq!(
            said(&RepeatRule::new(RepeatFrequency::Weekly).weekdays(WORKING_DAYS)),
            "Every weekday"
        );
        assert_eq!(
            said(&RepeatRule::new(RepeatFrequency::Weekly).weekdays([5, 1, 3])),
            "Every week on Monday, Wednesday, and Friday"
        );
    }

    #[test]
    fn a_rule_falls_on_its_days() {
        let to = day("2028-01-01");
        let written = |days: Vec<Day>| days.iter().map(ToString::to_string).collect::<Vec<_>>();
        let days = repeat_days(Some(&custom()), first(), first(), to, WeekStart::Monday);
        assert_eq!(days.len(), 10, "ten times");
        assert_eq!(
            written(days)[..4],
            ["2026-12-03", "2026-12-14", "2026-12-17", "2026-12-28"]
        );
        // the 31st skips the months without it
        let days = repeat_days(
            Some(&RepeatRule::new(RepeatFrequency::Monthly)),
            day("2027-01-31"),
            day("2027-01-01"),
            day("2027-06-01"),
            WeekStart::Monday,
        );
        assert_eq!(written(days), ["2027-01-31", "2027-03-31", "2027-05-31"]);
        // a last day is the last it may fall on
        let daily = RepeatRule::new(RepeatFrequency::Daily).until(day("2026-12-05"));
        assert_eq!(
            repeat_days(Some(&daily), first(), first(), to, WeekStart::Monday).len(),
            3
        );
        assert_eq!(repeat_days(None, first(), first(), to, WeekStart::Monday), [first()]);
    }
}
