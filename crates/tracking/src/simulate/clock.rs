use std::time::{Duration, Instant};

use gpui::{Context, Task};

/// A simulated clock, as an entity. Its time moves at a multiple of real time. An app can pause it,
/// move it and change its speed.
///
/// The clock moves in full ticks and notifies at each. Thus every view gets the same time until the
/// next tick. A clock that starts at the same time goes through the same times each time.
pub struct SimClock {
    time: f64,
    speed: f64,
    playing: bool,
    tick: Duration,
    /// The real moment `time` was reached at: the boundary every later tick is counted from.
    reached: Instant,
    timer: Option<Task<()>>,
}

impl SimClock {
    /// A clock that plays from a time at the speed of real time, with one tick each second.
    pub fn new(start: i64, cx: &mut Context<Self>) -> Self {
        let mut clock = Self {
            time: start as f64,
            speed: 1.0,
            playing: true,
            tick: Duration::from_secs(1),
            reached: cx.background_executor().now(),
            timer: None,
        };
        clock.run(cx);
        clock
    }

    /// The simulated time at the last tick.
    pub fn now(&self) -> i64 {
        self.time as i64
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// The number of simulated seconds in one real second.
    pub fn speed(&self) -> f64 {
        self.speed
    }

    /// Sets the real time between ticks.
    pub fn set_tick(&mut self, tick: Duration, cx: &mut Context<Self>) {
        self.advance(cx.background_executor().now());
        self.tick = tick.max(Duration::from_millis(1));
        self.told(cx);
    }

    /// Changes the speed, from the next tick.
    pub fn set_speed(&mut self, speed: f64, cx: &mut Context<Self>) {
        self.advance(cx.background_executor().now());
        self.speed = speed;
        self.told(cx);
    }

    /// Continues from the current simulated time.
    pub fn play(&mut self, cx: &mut Context<Self>) {
        if !self.playing {
            self.playing = true;
            self.reached = cx.background_executor().now();
            self.told(cx);
        }
    }

    /// Stops at the current simulated time.
    pub fn pause(&mut self, cx: &mut Context<Self>) {
        if self.playing {
            self.advance(cx.background_executor().now());
            self.playing = false;
            self.told(cx);
        }
    }

    /// Moves to a time. The clock continues from it, unless it is paused.
    pub fn seek(&mut self, to: i64, cx: &mut Context<Self>) {
        self.time = to as f64;
        self.reached = cx.background_executor().now();
        self.told(cx);
    }

    fn told(&mut self, cx: &mut Context<Self>) {
        self.run(cx);
        cx.notify();
    }

    /// Moves on by the ticks wholly past. It follows the real clock rather than counting its own
    /// timer, so a timer that comes late leaves it no later.
    fn advance(&mut self, now: Instant) -> bool {
        let ticks = (now - self.reached).as_nanos() / self.tick.as_nanos();
        if !self.playing || ticks == 0 {
            return false;
        }
        let passed = self.tick * ticks as u32;
        self.time += passed.as_secs_f64() * 1000.0 * self.speed;
        self.reached += passed;
        true
    }

    /// Waits for the next tick while it plays.
    fn run(&mut self, cx: &mut Context<Self>) {
        self.timer = self.playing.then(|| {
            let next = (self.reached + self.tick).saturating_duration_since(cx.background_executor().now());
            let wait = cx.background_executor().timer(next);
            cx.spawn(async move |this, cx| {
                wait.await;
                this.update(cx, |this, cx| {
                    if this.advance(cx.background_executor().now()) {
                        cx.notify();
                    }
                    this.run(cx);
                })
                .ok();
            })
        });
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext as _, TestAppContext};

    use super::*;

    #[gpui::test]
    fn it_plays_in_ticks_and_can_be_moved(cx: &mut TestAppContext) {
        let clock = cx.new(|cx| SimClock::new(5000, cx));
        let pass = |millis, cx: &mut TestAppContext| {
            cx.executor().advance_clock(Duration::from_millis(millis));
            cx.run_until_parked();
            clock.read_with(cx, |clock, _| clock.now())
        };
        assert_eq!(pass(900, cx), 5000);
        assert_eq!(pass(100, cx), 6000);
        assert_eq!(pass(3500, cx), 9000, "a late timer leaves it no later");
        clock.update(cx, |clock, cx| clock.set_speed(30.0, cx));
        assert_eq!(pass(500, cx), 39_000);
        clock.update(cx, |clock, cx| clock.pause(cx));
        assert_eq!(pass(5000, cx), 39_000);
        clock.update(cx, |clock, cx| clock.seek(1000, cx));
        assert_eq!(pass(5000, cx), 1000);
        clock.update(cx, |clock, cx| clock.play(cx));
        assert_eq!(pass(1000, cx), 31_000);
    }
}
