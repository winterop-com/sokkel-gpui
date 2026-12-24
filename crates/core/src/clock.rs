//! The clock that marks of age, countdowns and boards read, and the zone and the day of the app.

use std::time::Duration;

use gpui::{App, ElementId, Global, Task, Window};

use crate::{Day, Zone};

/// Now by the machine, in milliseconds since the epoch, whatever [`set_now`] holds.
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

/// The zone the app's days and clock times are told in: the machine's own until [`set_zone`].
pub fn zone(cx: &App) -> Zone {
    cx.global::<Here>().zone.clone()
}

/// Tells every part another zone, such as the one the person chose, and draws every window again.
pub fn set_zone(zone: Zone, cx: &mut App) {
    cx.global_mut::<Here>().zone = zone;
    cx.refresh_windows();
}

/// Now, in milliseconds since the epoch: the machine's clock unless [`set_now`] holds it.
pub fn now(cx: &App) -> i64 {
    cx.global::<Here>().now.unwrap_or_else(now_ms)
}

/// Holds the clock every part reads at one moment, and today at its day, as tests and pictures need
/// it; `None` lets it run.
pub fn set_now(now: Option<i64>, cx: &mut App) {
    let here = cx.global_mut::<Here>();
    (here.now, here.today) = (now, None);
    cx.refresh_windows();
}

/// Today in the app's [`zone`]: what a part takes for today unless told a day.
pub fn today(cx: &App) -> Day {
    let here = cx.global::<Here>();
    here.today.unwrap_or_else(|| here.zone.day_at(now(cx)))
}

/// Holds today at one day, as tests and pictures need it; `None` goes by the clock.
pub fn set_today(day: Option<Day>, cx: &mut App) {
    cx.global_mut::<Here>().today = day;
    cx.refresh_windows();
}

#[derive(Default)]
struct Wake {
    due: i64,
    waiting: Option<Task<()>>,
}

/// Now, and a promise to draw again when the next whole `tick` begins. The ticks are the wall
/// clock's, so every mark on a page changes on the same frame. A clock [`set_now`] holds does not tick.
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
    let tick = (tick.as_millis() as i64).max(1);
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
}
