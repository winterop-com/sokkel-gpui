//! The times an event happens and those a view draws, after the web's `occurrences` and
//! `shownEvents`.

use gpui::SharedString;
use sokkel_gpui::dates::{at_clock, clock_time, day_words, on_clock};
use sokkel_gpui::{CalendarEvent, Day, SearchGroup, SearchResult, WeekStart, Zone, icons, repeat_days};

use crate::data::{CalendarId, EventRow, ME, Reply, When, zone_of};

const DAY: i64 = 86_400_000;

/// One time an event happens, as a view draws it.
#[derive(Clone, Debug)]
pub struct Shown {
    pub event: CalendarEvent,
    pub row: EventRow,
    /// Which of a series' times it is: the day of its own start.
    pub key: Day,
}

/// The id a time is shown under: its row's, with its day after it in a series.
fn shown_id(row: &EventRow, key: Day) -> SharedString {
    match row.repeat {
        None => row.id.clone().into(),
        Some(_) => format!("{}~{key}", row.id).into(),
    }
}

/// The times `row` happens on or near the days from `from` to `to`, less those taken out: the day of
/// each, and when it starts and ends in moments, whole days at their midnights in `zone`.
fn occurrences(row: &EventRow, from: Day, to: Day, zone: &Zone) -> Vec<(Day, i64, i64)> {
    let kept = |day: &Day| !row.skip.contains(day);
    let falls = |first, from, to| repeat_days(row.rule(), first, from, to, WeekStart::Monday);
    match row.when {
        When::Days { first, last } => {
            let span = last.0 - first.0;
            let days = falls(first, from.plus(-span), to.plus(1));
            let at = |day| at_clock(day, 0, zone);
            days.into_iter()
                .filter(kept)
                .map(|day| (day, at(day), at(day.plus(span))))
                .collect()
        }
        When::Timed { start, end } => {
            let own = zone_of(&row.zone);
            let (first, clock) = on_clock(start, &own);
            let length = end - start;
            // its days are its own zone's, the window's another's: two days more each way
            let reach = (length as f64 / DAY as f64).ceil() as i32 + 2;
            falls(first, from.plus(-reach), to.plus(2))
                .into_iter()
                .filter(kept)
                .map(|day| {
                    let start = at_clock(day, clock, &own);
                    (day, start, start + length)
                })
                .collect()
        }
    }
}

/// What the calendars not hidden have on the days from `from` to `to`, by `zone`'s clock.
pub fn shown<'a>(
    rows: impl IntoIterator<Item = &'a EventRow>,
    hidden: &[CalendarId],
    from: Day,
    to: Day,
    zone: &Zone,
) -> Vec<Shown> {
    let (first, last) = (at_clock(from, 0, zone), at_clock(to.plus(1), 0, zone));
    let mut list = Vec::new();
    for row in rows {
        if hidden.contains(&row.calendar) {
            continue;
        }
        let declined = row.reply_of(ME) == Some(Reply::No);
        for (key, start, end) in occurrences(row, from, to.plus(1), zone) {
            if end < first || start > last {
                continue;
            }
            let mut event =
                CalendarEvent::new(shown_id(row, key), row.title.clone(), start, end).color(row.calendar.color());
            event.detail = row.location.clone().map(Into::into);
            (event.all_day, event.muted) = (row.when.all_day(), declined);
            list.push(Shown {
                event,
                row: row.clone(),
                key,
            });
        }
    }
    list
}

/// The time an id of [`shown`] names, while the event still has it.
pub fn find(rows: &[EventRow], id: &str, zone: &Zone) -> Option<Shown> {
    let (row, key) = match id.rsplit_once('~') {
        Some((row, key)) => (row, Some(Day::parse(key)?)),
        None => (id, None),
    };
    let row = rows.iter().find(|one| one.id == row)?;
    // a day either way, as its own zone may be a day apart
    let day = key.unwrap_or_else(|| row.first_day());
    let times = shown([row], &[], day.plus(-1), day.plus(1), zone);
    times.into_iter().find(|one| one.event.id == id)
}

/// The events that match, each at its next time from today, or its last where all are past: at most
/// eight, by their days. A result's id is the time's and its day, `id|YYYY-MM-DD`.
pub fn quick_search(rows: &[EventRow], query: &str, now: i64, zone: &Zone, locale: &str) -> SearchGroup {
    let today = zone.day_at(now);
    let mut found: Vec<(Day, SearchResult)> = Vec::new();
    for row in rows.iter().filter(|row| matches(row, query)) {
        let ahead = shown([row], &[], today, today.plus(365), zone);
        let next = ahead
            .into_iter()
            .filter(|one| one.event.end >= now)
            .min_by_key(|one| one.event.start);
        let last = || {
            let behind = shown([row], &[], today.plus(-365), today, zone);
            behind.into_iter().max_by_key(|one| one.event.start)
        };
        let Some(one) = next.or_else(last) else { continue };
        let (start, calendar) = (one.event.start, row.calendar.name());
        let day = zone.day_at(start);
        let mut detail = format!("{calendar}, {}", day_words(day, "EEEMMMd", locale));
        if !one.event.all_day {
            detail = format!("{detail}, {}", clock_time(start, zone));
        }
        let result = SearchResult::new(format!("{}|{day}", one.event.id), row.title.clone())
            .detail(SharedString::from(detail))
            .icon(icons::CALENDAR_DAYS);
        found.push((day, result));
    }
    found.sort_by_key(|(day, _)| *day);
    let total = found.len();
    SearchGroup::new("events", "Events", found.into_iter().take(8).map(|(_, result)| result)).total(total)
}

/// Whether an event matches every word of a query: its title, place, notes, calendar or people.
pub fn matches(row: &EventRow, query: &str) -> bool {
    let text = [
        Some(row.title.as_str()),
        row.location.as_deref(),
        row.notes.as_deref(),
        Some(row.calendar.name()),
        Some(&row.organizer),
    ];
    let guests = row.guests.iter().map(|guest| guest.name.as_str());
    let text = text.into_iter().flatten().chain(guests).collect::<Vec<_>>().join(" ");
    let text = text.to_lowercase();
    query.to_lowercase().split_whitespace().all(|word| text.contains(word))
}

#[cfg(test)]
mod tests {
    use sokkel_gpui::wall_clock;

    use super::*;
    use crate::data::seed;

    fn december(day: u32) -> Day {
        Day::from_ymd(2026, 12, day)
    }

    /// `id start end`, each on `zone`'s wall clock, as the web's own functions say them.
    fn said(rows: &[EventRow], from: Day, to: Day, zone: &str) -> Vec<String> {
        let zone = zone_of(zone);
        shown(rows, &[], from, to, &zone)
            .iter()
            .map(|one| {
                let at = |at| wall_clock(at, &zone);
                format!("{} {} {}", one.event.id, at(one.event.start), at(one.event.end))
            })
            .collect()
    }

    #[test]
    fn a_week_is_the_webs() {
        let rows = seed(december(3));
        let week = said(&rows, Day::from_ymd(2026, 11, 30), december(6), "Europe/Oslo");
        let wanted = "\
standup~2026-11-30 2026-11-30T09:15 2026-11-30T09:30
standup~2026-12-01 2026-12-01T09:15 2026-12-01T09:30
standup~2026-12-02 2026-12-02T09:15 2026-12-02T09:30
standup~2026-12-03 2026-12-03T09:15 2026-12-03T09:30
planning~2026-11-30 2026-11-30T10:00 2026-11-30T11:00
one-on-one~2026-12-02 2026-12-02T13:00 2026-12-02T13:30
juniper-sync~2026-12-03 2026-12-03T14:00 2026-12-03T14:45
month-review~2026-12-03 2026-12-03T15:00 2026-12-03T16:00
oncall-linus 2026-11-30T00:00 2026-12-06T00:00
oncall-margaret 2026-12-07T00:00 2026-12-13T00:00
incident-review 2026-12-02T13:00 2026-12-02T14:30
harbor-design 2026-12-03T11:00 2026-12-03T12:00
harbor-release 2026-12-01T15:00 2026-12-01T15:45
harbor-freeze 2026-12-04T00:00 2026-12-04T00:00
larkspur-plan 2026-12-03T13:00 2026-12-03T14:00
larkspur-pairing 2026-12-03T13:30 2026-12-03T15:00
focus 2026-12-04T09:30 2026-12-04T12:00
grace-away 2026-12-01T00:00 2026-12-01T00:00";
        assert_eq!(week, wanted.lines().collect::<Vec<_>>());
    }

    #[test]
    fn another_zone_moves_the_hours_but_not_the_whole_days() {
        let rows = seed(december(3));
        let tokyo = said(&rows, december(3), december(4), "Asia/Tokyo");
        assert!(tokyo.contains(&"month-review~2026-12-03 2026-12-03T23:00 2026-12-04T00:00".to_owned()));
        assert!(tokyo.contains(&"harbor-freeze 2026-12-04T00:00 2026-12-04T00:00".to_owned()));
    }

    #[test]
    fn a_series_keeps_to_the_clock_it_was_made_on() {
        // Oslo's summer time starts two weeks after New York's
        let rows = seed(december(3));
        let days = (Day::from_ymd(2027, 3, 26), Day::from_ymd(2027, 3, 29));
        let standup = said(&rows[..1], days.0, days.1, "America/New_York");
        let wanted = [
            "standup~2027-03-26 2027-03-26T04:15 2027-03-26T04:30",
            "standup~2027-03-29 2027-03-29T03:15 2027-03-29T03:30",
        ];
        assert_eq!(standup, wanted);
    }

    #[test]
    fn a_year_has_as_many_as_on_the_web() {
        let rows = seed(december(3));
        let zone = zone_of("Europe/Oslo");
        let to = Day::from_ymd(2027, 12, 2);
        let count = |id: &str| {
            let row = rows.iter().filter(|row| row.id == id);
            shown(row, &[], december(3), to, &zone).len()
        };
        let counts = [
            "standup",
            "planning",
            "retro",
            "juniper-sync",
            "month-review",
            "oncall-grace",
        ]
        .map(count);
        assert_eq!(counts, [260, 52, 26, 7, 12, 0]);
        assert_eq!(
            shown(&rows, &CalendarId::ALL, december(3), to, &zone).len(),
            0,
            "hidden"
        );
    }

    #[test]
    fn a_search_finds_the_next_time_of_each() {
        let rows = seed(december(3));
        let zone = zone_of("Europe/Oslo");
        let now = at_clock(december(3), 9 * 60 + 30, &zone);
        let group = quick_search(&rows, "harbor", now, &zone, "en-US");
        let said: Vec<_> = group
            .results
            .iter()
            .map(|one| format!("{}: {}", one.id, one.detail.clone().unwrap_or_default()))
            .collect();
        let wanted = [
            "harbor-release|2026-12-01: harbor, Tue, Dec 1, 15:00",
            "harbor-design|2026-12-03: harbor, Thu, Dec 3, 11:00",
            "harbor-freeze|2026-12-04: harbor, Fri, Dec 4",
            "harbor-release-2|2026-12-09: harbor, Wed, Dec 9, 11:00",
        ];
        assert_eq!(said, wanted);
        // this morning's standup is over, and tomorrow's is taken out
        let standup = quick_search(&rows, "standup", now + 60_000, &zone, "en-US");
        assert_eq!(standup.results[0].id, "standup~2026-12-07|2026-12-07");
        let all = quick_search(&rows, "a", now, &zone, "en-US");
        assert_eq!((all.results.len(), all.total), (8, Some(23)));
    }

    #[test]
    fn a_time_is_found_by_its_id() {
        let rows = seed(december(3));
        let tokyo = zone_of("Asia/Tokyo");
        let found = |id: &str| find(&rows, id, &tokyo).map(|one| one.key);
        assert_eq!(found("planning~2026-12-07"), Some(december(7)));
        assert_eq!(found("planning~2026-12-08"), None);
        assert_eq!(found("harbor-design"), Some(december(3)));
        assert_eq!(found("oncall-ada"), Some(december(14)));
        assert_eq!(found("gone"), None);
    }

    #[test]
    fn a_query_matches_every_word_somewhere() {
        let rows = seed(december(3));
        let found = |query: &str| {
            let rows = rows.iter().filter(|row| matches(row, query));
            rows.map(|row| row.id.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(found("Fjord margaret palette"), ["harbor-design"]);
        assert_eq!(found("on call ada"), ["oncall-ada", "incident-review"]);
        assert_eq!(found("bicycle"), [""; 0]);
    }
}
