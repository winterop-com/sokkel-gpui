//! Refresh control (sokkel-design `parts/refresh-control`): a button that refreshes now, the interval of the automatic
//! refresh, and a pause.

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, ElementId, Entity, SharedString, Subscription, Task, Window, div, prelude::*, px};

use super::Breakpoint;
use crate::{
    Align, Button, ControlSize, IconButton, Menu, MenuItem, PaintExt, Side, TextExt, TextRole, icons, phrase,
    popover_state, row, tokens, widgets::values::Change, word,
};

/// The default intervals in the control. Zero means never.
pub const REFRESH_INTERVALS: [Duration; 5] = [
    Duration::ZERO,
    Duration::from_secs(10),
    Duration::from_secs(30),
    Duration::from_secs(60),
    Duration::from_secs(300),
];

/// The source of a refresh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshBy {
    Press,
    Interval,
}

#[derive(IntoElement)]
pub struct RefreshControl {
    id: ElementId,
    refresh: Change<RefreshBy>,
    refreshing: bool,
    interval: Duration,
    choose: Change<Duration>,
    intervals: Vec<Duration>,
    paused: bool,
    pause: Option<Change<bool>>,
    updated: Option<SharedString>,
}

impl RefreshControl {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            refresh: Rc::new(|_, _, _| {}),
            refreshing: false,
            interval: Duration::ZERO,
            choose: Rc::new(|_, _, _| {}),
            intervals: REFRESH_INTERVALS.to_vec(),
            paused: false,
            pause: None,
            updated: None,
        }
    }

    /// Called on a press, and automatically after each [`RefreshControl::interval`] while the control shows. Only one
    /// refresh runs at a time, and [`RefreshControl::refreshing`] tells whether one is in progress.
    pub fn on_refresh(mut self, refresh: impl Fn(&RefreshBy, &mut Window, &mut App) + 'static) -> Self {
        self.refresh = Rc::new(refresh);
        self
    }

    /// The interval of the automatic refresh. The app controls it, and zero means never.
    pub fn interval(mut self, interval: Duration) -> Self {
        self.interval = interval;
        self
    }

    /// A refresh is in progress.
    pub fn refreshing(mut self, refreshing: bool) -> Self {
        self.refreshing = refreshing;
        self
    }

    pub fn on_interval(mut self, choose: impl Fn(&Duration, &mut Window, &mut App) + 'static) -> Self {
        self.choose = Rc::new(choose);
        self
    }

    /// The intervals that the user can choose. Zero means never.
    pub fn intervals(mut self, intervals: impl IntoIterator<Item = Duration>) -> Self {
        self.intervals = intervals.into_iter().collect();
        self
    }

    /// Pauses the automatic refresh. The control keeps the interval for later.
    pub fn paused(mut self, paused: bool) -> Self {
        self.paused = paused;
        self
    }

    /// Adds the pause button. Without it, there is no pause.
    pub fn on_paused(mut self, pause: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.pause = Some(Rc::new(pause));
        self
    }

    /// The time of the last refresh, in the app's own words. It does not show on a narrow window.
    pub fn updated(mut self, words: impl Into<SharedString>) -> Self {
        self.updated = Some(words.into());
        self
    }
}

/// The clock that refreshes by itself.
#[derive(Default)]
struct Ticks {
    every: Duration,
    refreshing: bool,
    refresh: Option<Change<RefreshBy>>,
    /// One fell due while no part of the window was to be seen.
    due: bool,
    task: Option<Task<()>>,
    shown: Option<Subscription>,
}

impl Ticks {
    /// Refreshes, or once the window is seen again; one that falls while the last still runs is
    /// dropped.
    fn fall_due(ticks: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let seen = window.is_visible();
        let act = ticks.update(cx, |ticks, _| {
            ticks.due = !seen && !ticks.refreshing;
            ticks.refresh.clone().filter(|_| seen && !ticks.refreshing)
        });
        if let Some(act) = act {
            act(&RefreshBy::Interval, window, cx);
        }
    }
}

fn interval_words(interval: Duration, cx: &App) -> SharedString {
    let (unit, value) = match interval.as_secs() {
        0 => return word(cx, "refresh.off"),
        s if s % 60 == 0 => ("minute", s / 60),
        s => ("second", s),
    };
    phrase(
        cx,
        "refresh.seconds",
        &[("unit", unit.into()), ("value", (value as usize).into())],
    )
}

impl RenderOnce for RefreshControl {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // what it keeps is its own, beside another of its kind
        window.with_id(self.id.clone(), |window| self.draw(window, cx))
    }
}

impl RefreshControl {
    fn draw(self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("refresh-control.base.{state}.{piece}"));
        let pausable = self.pause.is_some() && !self.interval.is_zero();
        let held = pausable && self.paused;

        let ticks = window.use_keyed_state("ticks", cx, |_, _| Ticks::default());
        let every = if held { Duration::ZERO } else { self.interval };
        ticks.update(cx, |ticks, cx| {
            ticks.refresh = Some(self.refresh.clone());
            ticks.refreshing = self.refreshing;
            if ticks.shown.is_none() {
                ticks.shown = Some(cx.observe_window_visibility(window, |ticks, _, window, cx| {
                    if std::mem::take(&mut ticks.due) {
                        let ticks = cx.entity();
                        window.defer(cx, move |window, cx| Ticks::fall_due(&ticks, window, cx));
                    }
                }));
            }
            if ticks.every == every {
                return;
            }
            ticks.every = every;
            ticks.due = false;
            ticks.task = (!every.is_zero()).then(|| {
                cx.spawn_in(window, async move |ticks, cx| {
                    loop {
                        cx.background_executor().timer(every).await;
                        let Some(ticks) = ticks.upgrade() else { return };
                        if cx.update(|window, cx| Ticks::fall_due(&ticks, window, cx)).is_err() {
                            return;
                        }
                    }
                })
            });
        });

        let rule = |state: &str, piece: &str| {
            let color = paint(state, piece).rule.unwrap_or_else(|| t.color("border"));
            div().w(px(1.0)).self_stretch().flex_none().bg(color)
        };
        let refresh = self.refresh;
        let now = IconButton::new("refresh", icons::REFRESH_CW, word(cx, "refresh.refresh"))
            .size(ControlSize::Sm)
            .turning(self.refreshing)
            .joined(Side::Right)
            .on_click(move |_, window, cx| refresh(&RefreshBy::Press, window, cx));
        let paused = self.paused;
        let pause = self.pause.filter(|_| pausable).map(|pause| {
            let (icon, name) = if paused {
                (icons::PLAY, "refresh.resume")
            } else {
                (icons::PAUSE, "refresh.pause")
            };
            IconButton::new("pause", icon, word(cx, name))
                .size(ControlSize::Sm)
                .pressed(paused)
                .joined(Side::Left)
                .joined(Side::Right)
                .on_click(move |_, window, cx| pause(&!paused, window, cx))
        });

        let handle = popover_state("interval", window, cx);
        let (chosen, choose) = (self.interval, self.choose);
        let items: Vec<MenuItem> = self
            .intervals
            .iter()
            .map(|&interval| {
                let (choose, handle) = (choose.clone(), handle.clone());
                MenuItem::radio(
                    interval_words(interval, cx),
                    interval == chosen,
                    move |_, window, cx| {
                        handle.hide(window, cx);
                        choose(&interval, window, cx);
                    },
                )
            })
            .collect();
        let label = interval_words(chosen, cx);
        let every = word(cx, "refresh.every");
        let ink = held.then(|| paint("paused", "interval").ink).flatten();
        let interval = Menu::new("interval", items)
            .align(Align::End)
            .min_width(px(144.0))
            .held_by(&handle)
            .trigger(move |handle, _, cx| {
                Button::new("every", label.clone())
                    .ghost()
                    .size(ControlSize::Sm)
                    .chevron()
                    .named(format!("{every}: {label}"))
                    .ink(ink)
                    .joined(Side::Left)
                    .menu(handle.is_open(cx))
                    .on_click(handle.toggles())
            });

        let narrow = window.viewport_size().width < Breakpoint::Sm.width(&t);
        row()
            .id(self.id)
            .flex_none()
            .gap(px(8.0))
            .children(self.updated.filter(|_| !narrow).map(|words| {
                div()
                    .text_role(&t, TextRole::Xs)
                    .tabular()
                    .paint(paint("rest", "updated"))
                    .child(words)
            }))
            .child(
                row()
                    .border_1()
                    .rounded(t.radius("control"))
                    .paint(paint("rest", "group"))
                    .child(now)
                    .when_some(pause, |g, pause| g.child(rule("rest", "pause")).child(pause))
                    .child(rule("rest", "interval"))
                    .child(div().tabular().child(interval)),
            )
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gpui::{Context, Render, TestAppContext, WindowVisibility};

    use super::*;

    struct Page(Rc<Cell<usize>>);

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let count = self.0.clone();
            RefreshControl::new("refresh")
                .interval(Duration::from_secs(10))
                .on_refresh(move |_, _, _| count.set(count.get() + 1))
        }
    }

    #[gpui::test]
    fn a_hidden_window_waits_and_then_refreshes_once(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let count = Rc::new(Cell::new(0));
        let held = count.clone();
        let (_page, cx) = cx.add_window_view(|_, _| Page(held));
        let wait = |cx: &mut gpui::VisualTestContext, seconds| {
            cx.executor().advance_clock(Duration::from_secs(seconds));
            cx.run_until_parked();
            count.get()
        };
        assert_eq!(wait(cx, 10), 1);
        cx.simulate_visibility_change(WindowVisibility::Hidden);
        assert_eq!(wait(cx, 35), 1, "none while hidden");
        cx.simulate_visibility_change(WindowVisibility::Visible);
        assert_eq!(wait(cx, 0), 2, "the one that fell due");
        cx.simulate_visibility_change(WindowVisibility::Hidden);
        cx.simulate_visibility_change(WindowVisibility::Visible);
        assert_eq!(wait(cx, 0), 2, "none was due");
    }
}
