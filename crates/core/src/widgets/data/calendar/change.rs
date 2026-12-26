//! The move or the resize of an event: by days and minutes, to a place on the grid, and from the keyboard.

use gpui::{Bounds, Pixels, Point, SharedString};

use super::DAY;
use crate::dates::{at_clock, on_clock};
use crate::{CalendarEvent, Day, Zone};

const MINUTE: i64 = 60_000;

/// An event that the user moved or resized, with its new start and end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarChange {
    /// The event's id.
    pub id: SharedString,
    pub start: i64,
    pub end: i64,
}

impl CalendarChange {
    fn new(event: &CalendarEvent, start: i64, end: i64) -> Self {
        Self {
            id: event.id.clone(),
            start,
            end,
        }
    }
}

/// Days on the wall clock, then minutes as they pass.
fn later(at: i64, days: i32, minutes: i64, zone: &Zone) -> i64 {
    let moved = if days == 0 {
        at
    } else {
        let (day, clock) = on_clock(at, zone);
        at_clock(day.plus(days), clock, zone) + at.rem_euclid(MINUTE)
    };
    moved + minutes * MINUTE
}

/// The minutes nearest in whole steps.
pub(super) fn snap(minutes: f32, step: i64) -> i64 {
    // half a step goes up, as in JavaScript
    (f64::from(minutes) / step as f64 + 0.5).floor() as i64 * step
}

/// Moved by days and minutes, its length kept.
pub(super) fn moved_by(event: &CalendarEvent, days: i32, minutes: i64, zone: &Zone) -> CalendarChange {
    CalendarChange::new(
        event,
        later(event.start, days, minutes, zone),
        later(event.end, days, minutes, zone),
    )
}

/// Moved to start at a day's minute on the wall clock, its length kept.
pub(super) fn moved_to(event: &CalendarEvent, day: Day, minute: i64, zone: &Zone) -> CalendarChange {
    let start = at_clock(day, minute, zone);
    CalendarChange::new(event, start, start + event.end - event.start)
}

/// Its end moved: a timed event keeps at least `least` minutes, a whole-day one its first day.
pub(super) fn resized_by(event: &CalendarEvent, days: i32, minutes: i64, least: i64, zone: &Zone) -> CalendarChange {
    let end = later(event.end, days, minutes, zone);
    let shortest = event.start + if event.all_day { 0 } else { least * MINUTE };
    CalendarChange::new(event, event.start, end.max(shortest))
}

/// Which of `count` columns filling `hours` a point stands in.
pub(super) fn column_at(x: Pixels, hours: Bounds<Pixels>, count: usize) -> Option<usize> {
    let share = (x - hours.left()) / hours.size.width;
    (0.0..1.0)
        .contains(&share)
        .then_some((share * count as f32) as usize)
        .filter(|at| *at < count)
}

/// Where an event held `grab` minutes below its top lands: the column under the pointer and the
/// minute its top reaches, in steps and inside the day. `hours` holds `days` columns side by side.
pub(super) fn landing(
    at: Point<Pixels>,
    hours: Bounds<Pixels>,
    days: usize,
    grab: f32,
    step: i64,
) -> Option<(usize, i64)> {
    let day = column_at(at.x, hours, days)?;
    let minute = (at.y - hours.top()) / hours.size.height * DAY as f32;
    Some((day, snap(minute - grab, step).clamp(0, DAY - step)))
}

/// What the arrow keys go by: a week's hours, or a month's days.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyView {
    Week,
    Month,
}

/// The change an arrow with Alt makes, and whether it is of the event's end, as with Shift.
pub(super) fn key_change(
    event: &CalendarEvent,
    key: &str,
    shift: bool,
    view: KeyView,
    step: i64,
    zone: &Zone,
) -> Option<(CalendarChange, bool)> {
    let (right, down) = match key {
        "left" => (-1, 0),
        "right" => (1, 0),
        "up" => (0, -1),
        "down" => (0, 1),
        _ => return None,
    };
    let minutes = i64::from(down) * step;
    let moved = |days, minutes| Some((moved_by(event, days, minutes, zone), false));
    let resized = |days, minutes| Some((resized_by(event, days, minutes, step, zone), true));
    match (view, shift, event.all_day) {
        (KeyView::Week, false, _) if right != 0 => moved(right, 0),
        (KeyView::Week, false, false) => moved(0, minutes),
        (KeyView::Week, true, false) if down != 0 => resized(0, minutes),
        (KeyView::Week, true, true) if right != 0 => resized(right, 0),
        (KeyView::Month, false, _) => moved(right + down * 7, 0),
        (KeyView::Month, true, _) if right != 0 => resized(right, 0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use gpui::{point, px, size};

    use super::*;

    fn at(day: u32, hour: i64, minute: i64) -> i64 {
        at_clock(Day::from_ymd(2026, 11, day), hour * 60 + minute, &Zone::utc())
    }

    fn review() -> CalendarEvent {
        CalendarEvent::new("review", "Release review", at(5, 9, 0), at(5, 10, 30))
    }

    fn away() -> CalendarEvent {
        CalendarEvent::new("away", "Grace away", at(5, 0, 0), at(6, 0, 0)).all_day()
    }

    fn times(change: CalendarChange) -> (i64, i64) {
        (change.start, change.end)
    }

    #[test]
    fn a_moved_event_keeps_its_length() {
        let utc = Zone::utc();
        assert_eq!(times(moved_by(&review(), 1, 30, &utc)), (at(6, 9, 30), at(6, 11, 0)));
        let friday = Day::from_ymd(2026, 11, 7);
        assert_eq!(
            times(moved_to(&review(), friday, 840, &utc)),
            (at(7, 14, 0), at(7, 15, 30))
        );
        assert_eq!((snap(52.0, 15), snap(53.0, 15), snap(-7.5, 15)), (45, 60, 0));
    }

    #[test]
    fn an_end_never_comes_before_its_start() {
        let utc = Zone::utc();
        let by = |event: &CalendarEvent, days, minutes| resized_by(event, days, minutes, 15, &utc).end;
        assert_eq!(
            (by(&review(), 0, 30), by(&review(), 0, -120)),
            (at(5, 11, 0), at(5, 9, 15))
        );
        assert_eq!((by(&away(), 2, 0), by(&away(), -3, 0)), (at(8, 0, 0), at(5, 0, 0)));
    }

    #[test]
    fn an_event_lands_in_the_column_under_the_pointer() {
        let hours = Bounds::new(point(px(0.0), px(50.0)), size(px(300.0), px(24.0 * 48.0)));
        let land = |x: f32, y: f32, grab| landing(point(px(x), px(y)), hours, 3, grab, 15);
        assert_eq!(land(150.0, 50.0 + 480.0, 30.0), Some((1, 570)));
        assert_eq!(land(250.0, 40.0, 0.0), Some((2, 0)));
        assert_eq!(land(250.0, 50.0 + 25.0 * 48.0, 0.0), Some((2, DAY - 15)));
        assert_eq!(land(320.0, 100.0, 0.0), None);
    }

    #[test]
    fn a_day_the_clocks_change_is_told_by_the_wall_clock() {
        let oslo = Zone::named("Europe/Oslo").expect("a zone");
        for day in [Day::from_ymd(2026, 3, 29), Day::from_ymd(2026, 10, 25)] {
            let change = moved_to(&review(), day, 600, &oslo);
            assert_eq!(on_clock(change.start, &oslo), (day, 600));
            assert_eq!(change.end - change.start, 90 * MINUTE);
            let start = at_clock(day.plus(-1), 600, &oslo);
            let before = CalendarEvent::new("sync", "sync", start, start + 60 * MINUTE);
            assert_eq!(on_clock(moved_by(&before, 1, 0, &oslo).start, &oslo), (day, 600));
        }
    }

    #[test]
    fn the_keys_move_by_steps_and_days() {
        let press = |event: &CalendarEvent, key: &str, shift, view| {
            key_change(event, key, shift, view, 15, &Zone::utc()).map(|(change, end)| (change.start, change.end, end))
        };
        let (week, month) = (KeyView::Week, KeyView::Month);
        let (review, away) = (review(), away());
        assert_eq!(
            press(&review, "down", false, week),
            Some((at(5, 9, 15), at(5, 10, 45), false))
        );
        assert_eq!(
            press(&review, "left", false, week),
            Some((at(4, 9, 0), at(4, 10, 30), false))
        );
        assert_eq!(
            press(&review, "up", true, week),
            Some((at(5, 9, 0), at(5, 10, 15), true))
        );
        assert_eq!(press(&review, "enter", false, week), None);
        assert_eq!(press(&away, "down", false, week), None);
        assert_eq!(
            press(&away, "right", true, week),
            Some((at(5, 0, 0), at(7, 0, 0), true))
        );
        assert_eq!(
            press(&review, "down", false, month),
            Some((at(12, 9, 0), at(12, 10, 30), false))
        );
        assert_eq!(
            press(&review, "right", true, month),
            Some((at(5, 9, 0), at(6, 10, 30), true))
        );
        assert_eq!(press(&review, "up", true, month), None);
    }
}
