//! Refresh control (sokkel-design `parts/refresh-control`): refresh now, how often it refreshes by
//! itself, and a pause.

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, ElementId, SharedString, Task, Window, div, prelude::*, px};

use super::Breakpoint;
use crate::{
    Align, Button, ControlSize, IconButton, Menu, MenuItem, PaintExt, Side, TextExt, TextRole, icons, phrase,
    popover_state, row, tokens, widgets::values::Change, word,
};

/// The intervals it offers unless the app says others; zero is never.
pub const REFRESH_INTERVALS: [Duration; 5] = [
    Duration::ZERO,
    Duration::from_secs(10),
    Duration::from_secs(30),
    Duration::from_secs(60),
    Duration::from_secs(300),
];

/// What asked for a refresh.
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

    /// Asked on a press, and by itself every [`RefreshControl::interval`] while it is drawn: one at a
    /// time, as [`RefreshControl::refreshing`] says.
    pub fn on_refresh(mut self, refresh: impl Fn(&RefreshBy, &mut Window, &mut App) + 'static) -> Self {
        self.refresh = Rc::new(refresh);
        self
    }

    /// How often it refreshes by itself, held by the app; zero is never.
    pub fn interval(mut self, interval: Duration) -> Self {
        self.interval = interval;
        self
    }

    /// A refresh is under way.
    pub fn refreshing(mut self, refreshing: bool) -> Self {
        self.refreshing = refreshing;
        self
    }

    pub fn on_interval(mut self, choose: impl Fn(&Duration, &mut Window, &mut App) + 'static) -> Self {
        self.choose = Rc::new(choose);
        self
    }

    /// The intervals it offers; zero is never.
    pub fn intervals(mut self, intervals: impl IntoIterator<Item = Duration>) -> Self {
        self.intervals = intervals.into_iter().collect();
        self
    }

    /// Holds it, keeping the interval for when it goes on.
    pub fn paused(mut self, paused: bool) -> Self {
        self.paused = paused;
        self
    }

    /// Without it there is no pause.
    pub fn on_paused(mut self, pause: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.pause = Some(Rc::new(pause));
        self
    }

    /// When it was last read, in the app's words; left out on a narrow window.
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
    task: Option<Task<()>>,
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
            if ticks.every == every {
                return;
            }
            ticks.every = every;
            ticks.task = (!every.is_zero()).then(|| {
                cx.spawn_in(window, async move |ticks, cx| {
                    loop {
                        cx.background_executor().timer(every).await;
                        // one that falls while the last still runs is dropped
                        let act = ticks.update(cx, |ticks, _| ticks.refresh.clone().filter(|_| !ticks.refreshing));
                        let Ok(act) = act else { return };
                        if let Some(act) = act
                            && cx.update(|window, cx| act(&RefreshBy::Interval, window, cx)).is_err()
                        {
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
