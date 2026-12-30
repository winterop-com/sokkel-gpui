//! The positions of a calendar's events: side by side in a day where they overlap, and in rows above the day.

use crate::dates::{at_clock, on_clock};
use crate::{CalendarEvent, Day, WeekStart, Zone};

/// The minutes of a day.
pub(super) const DAY: i64 = 24 * 60;

/// An empty period on a calendar that the user pressed or dragged across, for a new event. For an event with times, it
/// has the start and the end. For a full-day event, it has the midnights of the first and the last day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CalendarSlot {
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
}

impl CalendarSlot {
    pub(super) fn days(from: Day, to: Day, zone: &Zone) -> Self {
        Self {
            start: at_clock(from.min(to), 0, zone),
            end: at_clock(from.max(to), 0, zone),
            all_day: true,
        }
    }
}

/// The working day. A week grid shades the hours outside it.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkingHours {
    /// The hour of the start, such as 8, or 8.5 for half past eight.
    pub start: f32,
    /// The hour of the end.
    pub end: f32,
    /// The working days, with 0 for Sunday, as in a [`RepeatRule`](crate::RepeatRule).
    pub days: Vec<u32>,
}

impl WorkingHours {
    /// From one hour to another, Monday to Friday.
    pub fn new(start: f32, end: f32) -> Self {
        Self {
            start,
            end,
            days: vec![1, 2, 3, 4, 5],
        }
    }

    pub fn days(mut self, days: impl IntoIterator<Item = u32>) -> Self {
        self.days = days.into_iter().collect();
        self
    }

    /// The periods of a day outside the working hours, in hours from midnight. For a day that is not a working day,
    /// this is the full day.
    pub fn off(&self, day: Day) -> Vec<(f32, f32)> {
        if !self.days.contains(&((day.weekday() + 1) % 7)) {
            return vec![(0.0, 24.0)];
        }
        let start = self.start.clamp(0.0, 24.0);
        let end = self.end.clamp(start, 24.0);
        let mut off = vec![(0.0, start), (end, 24.0)];
        off.retain(|(from, to)| to > from);
        off
    }
}

/// The stretch a press at minute `anchor` dragged to minute `at` covers, in steps: down to where
/// the pointer is, or from there to the end of the step pressed.
pub(super) fn stretch_of(anchor: f32, at: f32, step: i64) -> (i64, i64) {
    let steps = |minute: f32| f64::from(minute) / step as f64;
    let start = (steps(anchor).floor() as i64 * step).clamp(0, DAY - step);
    let end = (steps(at).round() as i64 * step).clamp(0, DAY);
    if end > start {
        (start, end)
    } else {
        (end.min(start), start + step)
    }
}

/// An event with times, at its position in the column of a day.
#[derive(Clone, Debug)]
pub struct PlacedEvent<'a> {
    pub event: &'a CalendarEvent,
    /// Minutes from the day's midnight on the wall clock, limited to the day.
    pub from: i64,
    pub to: i64,
    /// The lane of the event, and the number of lanes that the events which overlap share.
    pub lane: usize,
    pub lanes: usize,
}

/// The events with times that touch `day`. Events that overlap, directly or through others, share the width between
/// them. Each one gets the first lane that is free when it starts. An event shorter than `least` minutes gets the
/// layout of an event of that length, because that is its height on the screen.
pub fn layout_day<'a>(events: &'a [CalendarEvent], day: Day, least: i64, zone: &Zone) -> Vec<PlacedEvent<'a>> {
    let (midnight, next) = (at_clock(day, 0, zone), at_clock(day.plus(1), 0, zone));
    let minute = |at: i64| on_clock(at, zone).1;
    let mut touching: Vec<PlacedEvent> = events
        .iter()
        // one with no length at midnight is on the day that begins there
        .filter(|event| !event.all_day && event.start < next && (event.end > midnight || event.start >= midnight))
        .map(|event| PlacedEvent {
            event,
            from: if event.start < midnight { 0 } else { minute(event.start) },
            to: if event.end >= next { DAY } else { minute(event.end) },
            lane: 0,
            lanes: 1,
        })
        .collect();
    touching.sort_by_key(|placed| (placed.from, -placed.to));

    // where the cluster began, when each of its lanes is free again, and when all of them are
    let (mut first, mut ends, mut over) = (0, Vec::<i64>::new(), i64::MIN);
    for at in 0..touching.len() {
        let (from, to) = (touching[at].from, touching[at].to);
        let shown = to.max(from + least).min(DAY);
        if from >= over {
            touching[first..at]
                .iter_mut()
                .for_each(|placed| placed.lanes = ends.len());
            (first, ends) = (at, Vec::new());
        }
        let lane = ends.iter().position(|end| *end <= from).unwrap_or(ends.len());
        if lane == ends.len() {
            ends.push(shown);
        } else {
            ends[lane] = shown;
        }
        touching[at].lane = lane;
        over = over.max(shown);
    }
    touching[first..]
        .iter_mut()
        .for_each(|placed| placed.lanes = ends.len());
    touching
}

/// A full-day event on a strip of days: the first day that it is on, the number of days, and its row.
#[derive(Clone, Debug)]
pub struct PlacedSpan<'a> {
    pub event: &'a CalendarEvent,
    pub start: usize,
    pub span: usize,
    pub row: usize,
}

/// The full-day events that touch `days`, each in the first row with space. The days must follow each other.
pub fn layout_spans<'a>(events: &'a [CalendarEvent], days: &[Day], zone: &Zone) -> Vec<PlacedSpan<'a>> {
    let Some(first) = days.first() else {
        return Vec::new();
    };
    let last = days.len() as i32 - 1;
    let mut spans: Vec<PlacedSpan> = events
        .iter()
        .filter(|event| event.all_day)
        .filter_map(|event| {
            let start = (zone.day_at(event.start).0 - first.0).max(0);
            let end = (zone.day_at(event.end).0 - first.0).min(last);
            (end >= start && start <= last).then(|| PlacedSpan {
                event,
                start: start as usize,
                span: (end - start + 1) as usize,
                row: 0,
            })
        })
        .collect();
    spans.sort_by_key(|placed| (placed.start, std::cmp::Reverse(placed.span)));
    let mut rows: Vec<usize> = Vec::new();
    for placed in &mut spans {
        placed.row = rows.iter().position(|free| *free <= placed.start).unwrap_or(rows.len());
        if placed.row == rows.len() {
            rows.push(0);
        }
        rows[placed.row] = placed.start + placed.span;
    }
    spans
}

/// The days of the week that contains `day`.
pub fn week_of(day: Day, start: WeekStart) -> Vec<Day> {
    let first = day.plus(-start.place(day));
    (0..7).map(|at| first.plus(at)).collect()
}

/// The days in the grid of a month, in full weeks. The number of the month is the one from [`Day::month`].
pub fn month_days(month: i32, start: WeekStart) -> Vec<Day> {
    let first = week_of(Day::first_of(month), start)[0];
    let last = Day::first_of(month + 1).plus(-1);
    let weeks = (last.0 - first.0) / 7 + 1;
    (0..weeks * 7).map(|at| first.plus(at)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn november(day: u32) -> Day {
        Day::from_ymd(2026, 11, day)
    }

    fn at(day: u32, hour: i64, minute: i64) -> i64 {
        at_clock(november(day), hour * 60 + minute, &Zone::utc())
    }

    fn timed(id: &'static str, start: i64, end: i64) -> CalendarEvent {
        CalendarEvent::new(id, id, start, end)
    }

    fn lanes(events: &[CalendarEvent]) -> Vec<(String, usize, usize)> {
        let placed = layout_day(events, november(5), 30, &Zone::utc());
        placed
            .iter()
            .map(|placed| (placed.event.id.to_string(), placed.lane, placed.lanes))
            .collect()
    }

    fn named(all: &[(&str, usize, usize)]) -> Vec<(String, usize, usize)> {
        all.iter().map(|(id, lane, of)| (id.to_string(), *lane, *of)).collect()
    }

    #[test]
    fn events_that_do_not_overlap_have_the_whole_width() {
        let events = [
            timed("a", at(5, 9, 0), at(5, 10, 0)),
            timed("b", at(5, 10, 0), at(5, 11, 0)),
        ];
        assert_eq!(lanes(&events), named(&[("a", 0, 1), ("b", 0, 1)]));
    }

    #[test]
    fn an_event_of_no_length_at_midnight_is_on_the_day_that_begins() {
        let events = [timed("backup", at(5, 0, 0), at(5, 0, 0))];
        assert_eq!(lanes(&events), named(&[("backup", 0, 1)]));
        let before = [
            timed("backup", at(6, 0, 0), at(6, 0, 0)),
            timed("late", at(4, 23, 0), at(5, 0, 0)),
        ];
        assert_eq!(lanes(&before), named(&[]));
    }

    #[test]
    fn those_that_overlap_split_it_and_a_lane_is_used_again() {
        let events = [
            timed("review", at(5, 13, 0), at(5, 14, 0)),
            timed("one-on-one", at(5, 13, 0), at(5, 13, 30)),
            timed("deploy", at(5, 13, 30), at(5, 14, 15)),
            timed("later", at(5, 15, 0), at(5, 16, 0)),
        ];
        let wanted = [
            ("review", 0, 2),
            ("one-on-one", 1, 2),
            ("deploy", 1, 2),
            ("later", 0, 1),
        ];
        assert_eq!(lanes(&events), named(&wanted));
    }

    #[test]
    fn a_short_event_takes_the_room_it_is_drawn_with() {
        let events = [
            timed("blip", at(5, 9, 0), at(5, 9, 5)),
            timed("next", at(5, 9, 15), at(5, 10, 0)),
        ];
        assert_eq!(lanes(&events), named(&[("blip", 0, 2), ("next", 1, 2)]));
    }

    #[test]
    fn one_over_midnight_is_cut_at_the_day() {
        let events = [timed("overnight", at(4, 23, 0), at(5, 2, 0))];
        let cut = |day| {
            let placed = layout_day(&events, november(day), 30, &Zone::utc());
            (placed[0].from, placed[0].to)
        };
        assert_eq!((cut(4), cut(5)), ((23 * 60, DAY), (0, 120)));
    }

    #[test]
    fn the_wall_clock_places_an_event_on_a_day_the_clocks_change() {
        let oslo = Zone::named("Europe/Oslo").expect("a zone");
        for day in [Day::from_ymd(2026, 3, 29), Day::from_ymd(2026, 10, 25)] {
            let event = timed("standup", at_clock(day, 600, &oslo), at_clock(day, 660, &oslo));
            let events = [event];
            let placed = layout_day(&events, day, 30, &oslo);
            assert_eq!((placed[0].from, placed[0].to), (600, 660), "{day}");
        }
    }

    #[test]
    fn whole_days_stack_into_the_fewest_rows() {
        let week = week_of(november(5), WeekStart::Monday);
        assert_eq!((week[0], week.len()), (november(2), 7));
        let days = |id, from, to| timed(id, at(from, 0, 0), at(to, 0, 0)).all_day();
        let events = [
            days("call", 2, 4),
            days("away", 5, 9),
            days("release", 3, 3),
            days("past", 1, 1),
        ];
        let spans = layout_spans(&events, &week, &Zone::utc());
        let placed: Vec<_> = spans
            .iter()
            .map(|s| (s.event.id.as_ref(), s.start, s.span, s.row))
            .collect();
        assert_eq!(placed, [("call", 0, 3, 0), ("release", 1, 1, 1), ("away", 3, 4, 0)]);
    }

    #[test]
    fn a_stretch_drawn_goes_by_steps_and_stays_in_the_day() {
        assert_eq!(stretch_of(547.0, 640.0, 15), (540, 645));
        assert_eq!(stretch_of(547.0, 500.0, 15), (495, 555));
        assert_eq!(stretch_of(547.0, 542.0, 15), (540, 555));
        assert_eq!(stretch_of(1435.0, 1500.0, 15), (1425, DAY));
    }

    #[test]
    fn hours_off_are_the_ends_of_a_day_worked_and_all_of_another() {
        let work = WorkingHours::new(8.0, 17.0);
        assert_eq!(work.off(november(16)), [(0.0, 8.0), (17.0, 24.0)]);
        assert_eq!(work.off(november(21)), [(0.0, 24.0)]);
        assert_eq!(WorkingHours::new(0.0, 24.0).days([6]).off(november(21)), []);
    }

    #[test]
    fn a_month_shows_whole_weeks() {
        let days = month_days(november(1).month(), WeekStart::Monday);
        assert_eq!((days[0], days.len()), (Day::from_ymd(2026, 10, 26), 42));
        assert_eq!(month_days(november(1).month(), WeekStart::Sunday).len(), 35);
    }
}
