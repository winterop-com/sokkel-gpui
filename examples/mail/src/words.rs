//! Moments and counts as the mail says them, and a letter's markdown as one line.

use sokkel_gpui::dates::{at_clock, clock_time, on_clock};
use sokkel_gpui::{Day, Zone};

/// Now, on the reader's own clock.
#[derive(Clone)]
pub struct Clock {
    pub now: i64,
    pub zone: Zone,
}

impl Clock {
    fn today(&self) -> Day {
        self.zone.day_at(self.now)
    }

    /// How many days ahead of today `at` is.
    fn days(&self, at: i64) -> i32 {
        self.zone.day_at(at).0 - self.today().0
    }

    fn date(&self, at: i64) -> String {
        self.zone.day_at(at).short()
    }

    /// When a conversation was last active, as a list row says it: `09:42`, `Yesterday`, `Nov 3`.
    pub fn listed(&self, at: i64) -> String {
        match self.days(at) {
            0.. => clock_time(at, &self.zone),
            -1 => "Yesterday".to_owned(),
            _ => self.date(at),
        }
    }

    /// When a letter was sent, as its head says it: `Today, 09:42`, `Nov 3, 16:20`.
    pub fn sent(&self, at: i64) -> String {
        let day = match self.days(at) {
            0.. => "Today".to_owned(),
            -1 => "Yesterday".to_owned(),
            _ => self.date(at),
        };
        format!("{day}, {}", clock_time(at, &self.zone))
    }

    /// A moment ahead, as a snooze says it: `Today, 18:00`, `Mon, 08:00`, `Dec 12, 08:00`.
    pub fn ahead(&self, at: i64) -> String {
        let day = match self.days(at) {
            ..=0 => "Today".to_owned(),
            1 => "Tomorrow".to_owned(),
            2..7 => {
                let names = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
                names[self.zone.day_at(at).weekday() as usize % 7].to_owned()
            }
            _ => self.date(at),
        };
        format!("{day}, {}", clock_time(at, &self.zone))
    }

    /// The moments a snooze offers.
    pub fn snoozes(&self) -> Vec<(&'static str, i64)> {
        let (today, minutes) = on_clock(self.now, &self.zone);
        let at = |days: i32, hour: i64| at_clock(today.plus(days), hour * 60, &self.zone);
        // the next one after today
        let next = |weekday: u32| match (weekday + 7 - today.weekday()) % 7 {
            0 => 7,
            days => days as i32,
        };
        let later = minutes / 60 + 3;
        // late in the day, later today is tomorrow
        let today = (later < 24).then(|| ("Later today", at(0, later)));
        let after = [
            ("Tomorrow", at(1, 8)),
            ("This weekend", at(next(SATURDAY), 9)),
            ("Next week", at(next(MONDAY), 8)),
        ];
        today.into_iter().chain(after).collect()
    }
}

const MONDAY: u32 = 0;
const SATURDAY: u32 = 5;

/// `1 letter`, `3 letters`.
pub fn counted(count: usize, one: &str) -> String {
    let s = if count == 1 { "" } else { "s" };
    format!("{count} {one}{s}")
}

/// Every run of blanks and line breaks as one blank.
pub fn on_one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A letter's markdown as one plain line, for a row's snippet.
pub fn plain(text: &str) -> String {
    let lines = text.lines().map(|line| {
        let line = line.trim_start();
        let number = line.trim_start_matches(|c: char| c.is_ascii_digit());
        let mark = match number.strip_prefix('.') {
            Some(rest) if number.len() < line.len() => Some(rest),
            _ => line.strip_prefix(['-', '*', '>']),
        };
        mark.filter(|rest| rest.starts_with(char::is_whitespace))
            .unwrap_or(line)
    });
    on_one_line(&lines.collect::<Vec<_>>().join("\n").replace(['*', '`', '#'], ""))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3_600_000;

    /// Wednesday 18 November 2026 at `hour`, an hour ahead of UTC.
    fn clock(hour: i64) -> Clock {
        let zone = Zone::fixed("CET", 60);
        let now = at_clock(Day::from_ymd(2026, 11, 18), hour * 60 + 20, &zone);
        Clock { now, zone }
    }

    #[test]
    fn a_moment_is_told_by_how_near_its_day_is() {
        let clock = clock(9);
        let at = |hours: i64| clock.now + hours * HOUR;
        assert_eq!(
            [0, -10, -40].map(|hours| clock.listed(at(hours))),
            ["09:20", "Yesterday", "Nov 16"]
        );
        assert_eq!(clock.sent(at(-9)), "Today, 00:20", "by the reader's midnight");
        assert_eq!(clock.sent(at(-10)), "Yesterday, 23:20");
        assert_eq!(clock.sent(at(-240)), "Nov 8, 09:20");
        assert_eq!(
            [3, 24, 72, 24 * 6, 24 * 7].map(|hours| clock.ahead(at(hours))),
            [
                "Today, 12:20",
                "Tomorrow, 09:20",
                "Sat, 09:20",
                "Tue, 09:20",
                "Nov 25, 09:20"
            ]
        );
    }

    #[test]
    fn a_snooze_offers_the_usual_moments() {
        let said = |clock: Clock| {
            let times = clock.snoozes().into_iter();
            times
                .map(|(name, at)| format!("{name}: {}", clock.ahead(at)))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            said(clock(9)),
            [
                "Later today: Today, 12:00",
                "Tomorrow: Tomorrow, 08:00",
                "This weekend: Sat, 09:00",
                "Next week: Mon, 08:00"
            ]
        );
        assert_eq!(said(clock(21)).len(), 3, "three hours on is tomorrow");
        let saturday = Clock {
            now: clock(9).now + 72 * HOUR,
            ..clock(9)
        };
        assert_eq!(said(saturday)[2], "This weekend: Nov 28, 09:00", "the next one");
    }

    #[test]
    fn a_letter_reads_as_one_plain_line() {
        assert_eq!(
            plain("The **plan**:\n\n1. **06:00** run `sync`\n- then\n> 2.5 hours\n"),
            "The plan: 06:00 run sync then 2.5 hours"
        );
        assert_eq!(counted(1, "letter"), "1 letter");
        assert_eq!(counted(0, "draft"), "0 drafts");
    }
}
