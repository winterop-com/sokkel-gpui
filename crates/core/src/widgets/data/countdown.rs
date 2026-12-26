//! Countdown (sokkel-design `parts/countdown`): the time left before a deadline.

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*};

use super::pieces::progress_bar;
use crate::clock::clock_until;
use crate::icon::progress_ring_in;
use crate::seconds::format_length;
use crate::{PaintExt, TextExt, TextRole, Weight, col, phrase, row, tokens, word};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CountdownShape {
    #[default]
    Bar,
    /// A small ring in one line, for the row of a list.
    Ring,
}

type Expire = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Countdown {
    id: ElementId,
    start: i64,
    end: i64,
    now: Option<i64>,
    critical: Duration,
    label: Option<SharedString>,
    shape: CountdownShape,
    expire: Option<Expire>,
}

impl Countdown {
    /// From one time to another, in milliseconds since the epoch.
    pub fn new(id: impl Into<ElementId>, start: i64, end: i64) -> Self {
        Self {
            id: id.into(),
            start,
            end,
            now: None,
            critical: Duration::from_secs(10),
            label: None,
            shape: CountdownShape::default(),
            expire: None,
        }
    }

    /// Shows the countdown at this time. Without it, the countdown reads the clock itself until the end.
    pub fn now(mut self, now: impl Into<Option<i64>>) -> Self {
        self.now = now.into();
        self
    }

    /// The time before the end when the countdown becomes critical.
    pub fn critical(mut self, last: Duration) -> Self {
        self.critical = last;
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn shape(mut self, shape: CountdownShape) -> Self {
        self.shape = shape;
        self
    }

    /// Called one time, when no time is left.
    pub fn on_expire(mut self, expire: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.expire = Some(Rc::new(expire));
        self
    }
}

/// The whole seconds left, rounded up, and the share of the time they are.
fn time_left(start: i64, end: i64, now: i64) -> (i64, f32) {
    let left = (end - now).max(0);
    let share = left as f32 / (end - start).max(1) as f32;
    ((left + 999) / 1000, share.clamp(0.0, 1.0))
}

impl RenderOnce for Countdown {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let over = |now: i64| now >= self.end;
        let now = self.now.unwrap_or_else(|| {
            let now = crate::now(cx);
            if over(now) {
                return now;
            }
            // two hundred steps of the bar, and never slower than its seconds
            let tick = ((self.end - self.start) / 200).clamp(50, 1000) as u64;
            clock_until(
                (self.id.clone(), "clock"),
                Duration::from_millis(tick),
                self.end,
                window,
                cx,
            )
        });
        let told = window.use_keyed_state((self.id.clone(), "told"), cx, |_, _| None::<i64>);
        if over(now) && *told.read(cx) != Some(self.end) {
            told.update(cx, |told, _| *told = Some(self.end));
            if let Some(expire) = self.expire.clone() {
                window.defer(cx, move |window, cx| expire(window, cx));
            }
        }
        let (seconds, share) = time_left(self.start, self.end, now);
        let state = match () {
            () if over(now) => "ended",
            () if self.end - now <= self.critical.as_millis() as i64 => "critical",
            () => "rest",
        };
        let paint = |piece: &str| {
            t.try_paint(&format!("countdown.base.{state}.{piece}"))
                .unwrap_or_else(|| t.paint(&format!("countdown.base.rest.{piece}")))
        };
        let left = SharedString::from(format_length(seconds as f64));
        let ended = word(cx, "countdown.ended");
        let said = if over(now) {
            ended.clone()
        } else {
            phrase(cx, "countdown.left", &[("remaining", (&left).into())])
        };
        let shown = if over(now) { ended } else { left };
        let time = div()
            .flex_none()
            .text_role(&t, TextRole::Sm)
            .weight(&t, Weight::Medium)
            .tabular()
            .paint(paint("time"))
            .child(shown);
        let name = self.label.clone().unwrap_or_else(|| said.clone());
        let label = self.label.map(|label| {
            div()
                .min_w_0()
                .truncate()
                .text_role(&t, TextRole::Sm)
                .paint(paint("label"))
                .child(label)
        });
        match self.shape {
            CountdownShape::Bar => col()
                .id(self.id)
                .w_full()
                .min_w_0()
                .gap(t.px(6.0))
                .child(
                    row()
                        .min_w_0()
                        .justify_between()
                        .gap(t.px(12.0))
                        .children(label)
                        .child(time),
                )
                .child(progress_bar(
                    "bar",
                    share,
                    t.px(4.0),
                    name,
                    said,
                    paint("track"),
                    paint("fill"),
                )),
            CountdownShape::Ring => {
                let (track, fill) = (paint("track").ground, paint("fill").ground);
                row()
                    .id(self.id)
                    .role(Role::ProgressIndicator)
                    .aria_label(name)
                    .aria_value(said)
                    .aria_numeric_value(f64::from(share) * 100.0)
                    .aria_min_numeric_value(0.0)
                    .aria_max_numeric_value(100.0)
                    .min_w_0()
                    .gap(t.px(8.0))
                    .child(progress_ring_in(
                        share,
                        t.px(16.0),
                        track.unwrap_or_default(),
                        fill.unwrap_or_default(),
                    ))
                    .children(label)
                    .child(time)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_round_up_and_the_share_empties() {
        assert_eq!(time_left(0, 60_000, 0), (60, 1.0));
        assert_eq!(time_left(0, 60_000, 30_001), (30, 0.49998334));
        assert_eq!(time_left(0, 60_000, 59_999).0, 1);
        assert_eq!(time_left(0, 60_000, 61_000), (0, 0.0));
        assert_eq!(time_left(10_000, 60_000, 0), (60, 1.0), "before it starts it is full");
    }
}
