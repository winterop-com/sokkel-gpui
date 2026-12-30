//! The clock for age marks, countdowns and boards, and the zone and the current day of the app.

use std::time::Duration;

use gpui::{App, ElementId, Global, Task, Window};

use crate::{Day, Zone};

/// A span in milliseconds, for a sum with a time. A span that is too long for the type, such as `Duration::MAX`, gives
/// the longest one.
pub fn millis(span: std::time::Duration) -> i64 {
    i64::try_from(span.as_millis()).unwrap_or(i64::MAX)
}

/// The current time of the computer, in milliseconds since the epoch. [`set_now`] does not change
/// it.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

struct Here {
    zone: Zone,
    today: Option<Day>,
    now: Option<i64>,
}

impl Global for Here {}

pub(crate) fn init(cx: &mut App) {
    cx.set_global(Here {
        zone: Zone::system(),
        today: None,
        now: None,
    });
}

/// The zone for the days and clock times of the app. It is the zone of the computer until a call to
/// [`set_zone`].
pub fn zone(cx: &App) -> Zone {
    cx.global::<Here>().zone.clone()
}

/// Sets another zone for every part, such as the one that the user chose, and draws every window
/// again.
pub fn set_zone(zone: Zone, cx: &mut App) {
    cx.global_mut::<Here>().zone = zone;
    cx.refresh_windows();
}

/// The current time, in milliseconds since the epoch. It is the clock of the computer, unless
/// [`set_now`] sets a fixed time.
pub fn now(cx: &App) -> i64 {
    cx.global::<Here>().now.unwrap_or_else(now_ms)
}

/// Sets a fixed time for the clock of every part, and sets today to the day of that time. Use it
/// for tests and pictures. `None` lets the clock run.
pub fn set_now(now: Option<i64>, cx: &mut App) {
    let here = cx.global_mut::<Here>();
    (here.now, here.today) = (now, None);
    cx.refresh_windows();
}

/// The current day in the app's [`zone`]. A part uses it as today, unless the app gives the part a
/// day.
pub fn today(cx: &App) -> Day {
    let here = cx.global::<Here>();
    here.today.unwrap_or_else(|| here.zone.day_at(now(cx)))
}

/// Sets a fixed day for today, for tests and pictures. `None` uses the clock.
pub fn set_today(day: Option<Day>, cx: &mut App) {
    cx.global_mut::<Here>().today = day;
    cx.refresh_windows();
}

#[derive(Default)]
struct Wake {
    due: i64,
    waiting: Option<Task<()>>,
}

/// The current time. It also draws the view again when the next full `tick` starts.
///
/// The ticks are those of the wall clock, so all marks on a page change on the same frame. A clock
/// with a fixed time from [`set_now`] does not tick.
pub fn clock(id: impl Into<ElementId>, tick: Duration, window: &mut Window, cx: &mut App) -> i64 {
    clock_until(id, tick, i64::MAX, window, cx)
}

/// The same, which draws again at `end` too, wherever that falls among the ticks.
pub(crate) fn clock_until(
    id: impl Into<ElementId>,
    tick: Duration,
    end: i64,
    window: &mut Window,
    cx: &mut App,
) -> i64 {
    if let Some(held) = cx.global::<Here>().now {
        return held;
    }
    let now = now_ms();
    let due = next_wake(now, tick, end);
    let wake = window.use_keyed_state(ElementId::from((id.into(), "clock")), cx, |_, _| Wake::default());
    if wake.read(cx).due != due {
        wake.update(cx, |wake, cx| {
            wake.due = due;
            wake.waiting = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis((due - now) as u64))
                    .await;
                this.update(cx, |wake, cx| {
                    // the wall clock may have been set back meanwhile, and this moment come again
                    wake.due = 0;
                    cx.notify();
                })
                .ok();
            }));
        });
    }
    now
}

fn next_wake(now: i64, tick: Duration, end: i64) -> i64 {
    let tick = millis(tick).max(1);
    let next = (now.div_euclid(tick) + 1) * tick;
    if end > now { next.min(end) } else { next }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_wakes_at_the_next_tick_or_at_the_end() {
        let second = Duration::from_secs(1);
        assert_eq!(next_wake(1_200, second, i64::MAX), 2_000);
        assert_eq!(next_wake(1_200, second, 1_700), 1_700);
        assert_eq!(next_wake(1_800, second, 1_700), 2_000, "the end is past");
    }

    #[test]
    fn a_span_that_is_too_long_is_the_longest_one() {
        let span = std::time::Duration::from_millis;
        assert_eq!(millis(span(1500)), 1500);
        assert_eq!(millis(std::time::Duration::MAX), i64::MAX);
    }
}
