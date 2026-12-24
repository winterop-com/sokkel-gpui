//! Every change a person makes to the events, and the guests who answer, after the web's `model.ts`.

use sokkel_gpui::dates::{at_clock, on_clock};
use sokkel_gpui::{Day, RepeatRule, SeriesScope, WeekStart, Zone, repeat_days};
use tidevann_shared::backend::{Answer, Collection};

use crate::data::{EventRow, Guest, ME, Reply, Rule, When};
use crate::shown::Shown;

/// How long a guest takes to answer, in ms.
const ANSWER_AFTER: i64 = 4000;

pub type Book = Collection<EventRow>;

/// A series cut short before its time on `key`: its rule ends the day before and its later skips
/// go; none when it has no time before that one.
fn cut_before(row: &EventRow, key: Day) -> Option<(RepeatRule, Vec<Day>)> {
    let rule = row.rule().filter(|_| key > row.first_day())?;
    let rule = RepeatRule {
        until: Some(key.plus(-1)),
        count: None,
        ..rule.clone()
    };
    Some((rule, row.skip.iter().copied().filter(|day| *day < key).collect()))
}

/// The rule of the series that goes on from the time on `key`: a count less the times before it.
fn rule_from(row: &EventRow, key: Day) -> Option<Rule> {
    let mut rule = row.rule()?.clone();
    if let Some(count) = rule.count {
        let first = row.first_day();
        let before = repeat_days(Some(&rule), first, first, key.plus(-1), WeekStart::Monday).len();
        rule.count = Some(count.saturating_sub(before as u32).max(1));
    }
    Some(Rule(rule))
}

/// Moves or resizes a time to be from `start` to `end`: the event itself when it does not repeat; of
/// a series that time alone, taken out of it as an event of its own, it and those after it as a
/// series of their own, or every time by the same shift.
pub fn change_times(
    book: &mut Book,
    shown: &Shown,
    (start, end): (i64, i64),
    scope: SeriesScope,
    zone: &Zone,
) -> Answer<()> {
    let row = &shown.row;
    let when = When::of(row.when.all_day(), start, end, zone);
    if row.repeat.is_none() {
        return book.update(&row.id, |row| row.when = when).map(drop);
    }
    match scope {
        SeriesScope::This => {
            book.update(&row.id, |row| row.skip.push(shown.key))?;
            book.create(|id| EventRow {
                id,
                when,
                repeat: None,
                skip: Vec::new(),
                ..row.clone()
            })?;
        }
        SeriesScope::Following => {
            let rest = EventRow {
                when,
                repeat: rule_from(row, shown.key),
                skip: Vec::new(),
                ..row.clone()
            };
            match cut_before(row, shown.key) {
                None => drop(book.update(&row.id, |row| *row = rest)?),
                Some(cut) => {
                    book.update(&row.id, |row| (row.repeat, row.skip) = (Some(Rule(cut.0)), cut.1))?;
                    book.create(|id| EventRow { id, ..rest })?;
                }
            }
        }
        SeriesScope::All => {
            let when = shifted(row.when, when, shown, zone);
            book.update(&row.id, |row| row.when = when)?;
        }
    }
    Ok(())
}

/// The first time of a series, moved by as much as the time `shown` was moved to be `to`, and as
/// long as that; one switched to or from whole days starts at `to` itself.
pub fn shifted(first: When, to: When, shown: &Shown, zone: &Zone) -> When {
    let from = When::of(shown.event.all_day, shown.event.start, shown.event.end, zone);
    match (first, from, to) {
        (When::Days { first, .. }, When::Days { first: from, .. }, When::Days { first: to, last }) => {
            let first = first.plus(to.0 - from.0);
            When::Days {
                first,
                last: first.plus(last.0 - to.0),
            }
        }
        (When::Timed { start, .. }, When::Timed { start: from, .. }, When::Timed { start: to, end }) => {
            let start = start + to - from;
            When::Timed {
                start,
                end: start + end - to,
            }
        }
        _ => to,
    }
}

/// What a deletion took, for the words that say so and to put it back.
#[derive(Clone, Debug, PartialEq)]
pub enum Deleted {
    Whole(EventRow),
    /// The times from `on` on; the row as it was.
    From(EventRow, Day),
    One(EventRow, Day),
}

/// Deletes a time from its series, it and those after it, or the whole event.
pub fn delete(book: &mut Book, shown: &Shown, scope: SeriesScope) -> Answer<Deleted> {
    let row = shown.row.clone();
    let cut = cut_before(&row, shown.key);
    match (scope, cut) {
        (SeriesScope::This, _) if row.repeat.is_some() => {
            book.update(&row.id, |row| row.skip.push(shown.key))?;
            Ok(Deleted::One(row, shown.key))
        }
        (SeriesScope::Following, Some((rule, skip))) => {
            book.update(&row.id, |row| (row.repeat, row.skip) = (Some(Rule(rule)), skip))?;
            Ok(Deleted::From(row, shown.key))
        }
        _ => {
            book.remove(&row.id)?;
            Ok(Deleted::Whole(row))
        }
    }
}

pub fn put_back(book: &mut Book, deleted: &Deleted) -> Answer<()> {
    match deleted {
        Deleted::Whole(row) => book.upsert(row.clone()),
        Deleted::From(was, _) => book.update(&was.id, |row| {
            (row.repeat, row.skip) = (was.repeat.clone(), was.skip.clone());
        }),
        Deleted::One(was, key) => book.update(&was.id, |row| row.skip.retain(|day| day != key)),
    }
    .map(drop)
}

/// Answers an invitation for the person signed in.
pub fn reply(book: &mut Book, id: &str, answer: Reply) -> Answer<()> {
    let answered = book.update(id, |row| {
        for guest in row.guests.iter_mut().filter(|guest| guest.name == ME) {
            *guest = Guest::new(ME, answer);
        }
    });
    answered.map(drop)
}

/// Saves a new event, its id empty, or the changes to one. A guest newly invited is asked `now`, and
/// answers a few seconds later.
pub fn save(book: &mut Book, row: EventRow, now: i64) -> Answer<()> {
    let before = book.get(&row.id).map(|row| row.guests.clone()).unwrap_or_default();
    let ask = |guest: Guest| {
        let known = before.iter().find(|one| one.name == guest.name).cloned();
        known.unwrap_or(Guest {
            asked: Some(now),
            ..Guest::new(&guest.name, Reply::Waiting)
        })
    };
    let guests = row.guests.iter().cloned().map(ask).collect();
    let row = EventRow { guests, ..row };
    if row.id.is_empty() {
        book.create(|id| EventRow { id, ..row }).map(drop)
    } else {
        let id = row.id.clone();
        book.update(&id, |one| *one = row).map(drop)
    }
}

/// What a guest answers: the same guest to the same event always the same.
fn answer_of(id: &str, name: &str) -> Reply {
    let units = format!("{id}:{name}");
    let hash = units
        .encode_utf16()
        .fold(0_u32, |hash, unit| hash.wrapping_mul(31).wrapping_add(unit.into()));
    [Reply::Yes, Reply::Yes, Reply::Yes, Reply::Maybe, Reply::No][hash as usize % 5]
}

/// The guests asked long enough ago answer: each with the title of the event.
pub fn answer(book: &mut Book, now: i64) -> Vec<(String, Guest)> {
    let due =
        |guest: &Guest| guest.reply == Reply::Waiting && guest.asked.is_some_and(|asked| now - asked >= ANSWER_AFTER);
    let asked: Vec<String> = book
        .rows()
        .iter()
        .filter(|row| row.guests.iter().any(due))
        .map(|row| row.id.clone())
        .collect();
    let mut answered = Vec::new();
    for id in asked {
        let _ = book.update(&id, |row| {
            for guest in row.guests.iter_mut().filter(|guest| due(guest)) {
                *guest = Guest::new(&guest.name, answer_of(&id, &guest.name));
                answered.push((row.title.clone(), guest.clone()));
            }
        });
    }
    answered
}

/// When a new event on `day` starts and ends: from the next half hour when that day is today and
/// inside the working hours, else from their start.
pub fn new_at(day: Day, now: i64, (from, to): (u32, u32), zone: &Zone) -> (i64, i64) {
    let (today, clock) = on_clock(now, zone);
    let inside = (i64::from(from) * 60..(i64::from(to) - 1) * 60).contains(&clock);
    let minute = if day == today && inside {
        (clock / 30 + 1) * 30
    } else {
        i64::from(from) * 60
    };
    let start = at_clock(day, minute, zone);
    (start, start + 3_600_000)
}

#[cfg(test)]
mod tests {
    use sokkel_gpui::{RepeatFrequency, wall_clock};
    use tidevann_shared::backend::Row as _;

    use super::*;
    use crate::data::{CalendarId, HOME_ZONE, seed, zone_of};
    use crate::shown::shown;

    const HOUR: i64 = 3_600_000;
    const DAY: i64 = 24 * HOUR;

    fn oslo() -> Zone {
        zone_of(HOME_ZONE)
    }

    fn december(day: u32) -> Day {
        Day::from_ymd(2026, 12, day)
    }

    fn book() -> Book {
        Collection::new("calendar", seed(december(3)))
    }

    /// The time an event is shown at on `day`.
    fn time(book: &Book, id: &str, day: Day) -> Shown {
        let row = book.rows().iter().filter(|row| row.id == id);
        let mut found = shown(row, &[], day, day, &oslo()).into_iter();
        found.next().expect("the event happens that day")
    }

    /// Moves a time a day and an hour on and makes it half an hour longer.
    fn moved(book: &mut Book, id: &str, day: Day, scope: SeriesScope) {
        let one = time(book, id, day);
        let to = (one.event.start + DAY + HOUR, one.event.end + DAY + HOUR + HOUR / 2);
        change_times(book, &one, to, scope, &oslo()).expect("the event is there");
    }

    fn said(row: &EventRow) -> String {
        match row.when {
            When::Timed { start, end } => {
                format!("{} to {}", wall_clock(start, &oslo()), wall_clock(end, &oslo()))
            }
            When::Days { first, last } => format!("{first} to {last}"),
        }
    }

    #[test]
    fn one_time_moved_leaves_its_series() {
        let mut book = book();
        moved(&mut book, "planning", december(7), SeriesScope::This);
        assert_eq!(
            book.get("planning").map(|row| row.skip.clone()),
            Some(vec![december(7)])
        );
        let alone = &book.rows()[0];
        assert_eq!(said(alone), "2026-12-08T11:00 to 2026-12-08T12:30");
        assert_eq!((alone.repeat.clone(), alone.title.as_str()), (None, "Planning"));
    }

    #[test]
    fn it_and_those_after_become_a_series_of_their_own() {
        let mut book = book();
        moved(&mut book, "planning", december(14), SeriesScope::Following);
        let before = book.get("planning").and_then(EventRow::rule).cloned();
        assert_eq!(before.and_then(|rule| rule.until), Some(december(13)));
        let rest = &book.rows()[0];
        assert_eq!(said(rest), "2026-12-15T11:00 to 2026-12-15T12:30");
        assert_eq!(rest.rule(), Some(&RepeatRule::new(RepeatFrequency::Weekly)));
        // from its first time on there is nothing before to keep
        let first = Day::from_ymd(2026, 11, 2);
        let mut book = self::book();
        moved(&mut book, "planning", first, SeriesScope::Following);
        assert_eq!(book.rows().len(), 23);
        assert_eq!(
            book.get("planning").map(said),
            Some("2026-11-03T11:00 to 2026-11-03T12:30".into())
        );
    }

    #[test]
    fn every_time_moves_by_the_same() {
        let mut book = book();
        moved(&mut book, "one-on-one", december(9), SeriesScope::All);
        let first = book.get("one-on-one").map(said);
        assert_eq!(first, Some("2026-11-05T14:00 to 2026-11-05T15:00".into()));
        let one = time(&book, "oncall-linus", december(3));
        let to = (one.event.start + DAY, one.event.end + 2 * DAY);
        change_times(&mut book, &one, to, SeriesScope::This, &oslo()).expect("it is there");
        let days = book.get("oncall-linus").map(said);
        assert_eq!(days, Some("2026-12-01 to 2026-12-08".into()));
    }

    #[test]
    fn a_count_goes_on_with_what_is_left_of_it() {
        let mut book = book();
        let weekly = RepeatRule::new(RepeatFrequency::Weekly).count(10);
        book.update("planning", |row| row.repeat = Some(Rule(weekly)))
            .expect("planning is there");
        // its seventh time, six before it
        moved(&mut book, "planning", december(14), SeriesScope::Following);
        assert_eq!(book.rows()[0].rule().and_then(|rule| rule.count), Some(4));
        assert_eq!(
            book.get("planning")
                .and_then(EventRow::rule)
                .and_then(|rule| rule.count),
            None
        );
    }

    #[test]
    fn what_is_deleted_comes_back() {
        for scope in [SeriesScope::This, SeriesScope::Following, SeriesScope::All] {
            let mut book = book();
            let before = book.get("standup").cloned();
            let one = time(&book, "standup", december(7));
            let gone = delete(&mut book, &one, scope).expect("the standup is there");
            let left = shown(book.rows(), &[], december(7), december(8), &oslo());
            let left = left.iter().filter(|one| one.row.id == "standup").count();
            assert_eq!(left, usize::from(scope == SeriesScope::This));
            put_back(&mut book, &gone).expect("and comes back");
            assert_eq!(book.get("standup").cloned(), before);
        }
    }

    #[test]
    fn a_guest_answers_four_seconds_after_being_asked() {
        let mut book = book();
        let mut row = book.get("focus").cloned().expect("focus is there");
        row.guests = vec![Guest::new("grace", Reply::Waiting)];
        save(&mut book, row, 1000).expect("saved");
        assert!(answer(&mut book, 4999).is_empty());
        let answered = answer(&mut book, 5000);
        assert_eq!(
            answered,
            [("Focus: export formats".into(), Guest::new("grace", Reply::Yes))]
        );
        assert!(answer(&mut book, 9000).is_empty(), "once");
        // the web's own answers
        assert_eq!(answer_of("planning", "grace"), Reply::No);
        assert_eq!(answer_of("focus", "ada"), Reply::No);
        assert_eq!(answer_of("event-1", "margaret"), Reply::No);
        assert_eq!(answer_of("event-1", "linus"), Reply::Yes);
    }

    #[test]
    fn a_guest_already_asked_keeps_the_answer() {
        let mut book = book();
        let mut row = book.get("planning").cloned().expect("planning is there");
        row.guests.remove(0);
        row.guests.push(Guest::new("ada", Reply::Waiting));
        save(&mut book, row, 7).expect("saved");
        let guests = &book.get("planning").expect("planning is there").guests;
        let replies: Vec<_> = guests.iter().map(|guest| (guest.reply, guest.asked)).collect();
        let wanted = [(Reply::Yes, None), (Reply::Maybe, None), (Reply::Waiting, Some(7))];
        assert_eq!(replies, wanted);
        let made = EventRow {
            id: String::new(),
            calendar: CalendarId::Harbor,
            ..book.rows()[0].clone()
        };
        save(&mut book, made, 8).expect("made");
        assert_eq!(book.rows()[0].id(), "calendar-new-1");
    }

    #[test]
    fn a_new_event_starts_at_the_next_half_hour() {
        let zone = oslo();
        let at = |day, minute| at_clock(day, minute, &zone);
        let start = |day, now| new_at(day, now, (8, 17), &zone).0;
        assert_eq!(start(december(3), at(december(3), 570)), at(december(3), 600));
        assert_eq!(start(december(3), at(december(3), 569)), at(december(3), 570));
        // the last hour of the day, before it, and another day
        assert_eq!(start(december(3), at(december(3), 16 * 60)), at(december(3), 480));
        assert_eq!(start(december(3), at(december(3), 60)), at(december(3), 480));
        assert_eq!(start(december(4), at(december(3), 570)), at(december(4), 480));
    }
}
