//! The states of a status chip, a dot or an entry on a board. The library knows the states of a run
//! and of a health check, and an app can add its own.

use std::collections::HashMap;

use gpui::{AnimationExt as _, App, ElementId, Global, Hsla, IntoElement, Pixels, SharedString};

use crate::{Tokens, dot};

/// The colors of a state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StatusColor {
    Good,
    Critical,
    Warning,
    Info,
    #[default]
    Neutral,
    Succeeded,
    Failed,
    Running,
    Queued,
    Pending,
    Waiting,
    Cancelled,
    Skipped,
    CompletedWithErrors,
}

impl StatusColor {
    /// The chip's variant, and the color and ink tokens.
    fn keys(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Good => ("good", "good", "status-succeeded-ink"),
            Self::Critical => ("critical", "critical", "status-failed-ink"),
            Self::Warning => ("warning", "warning", "status-completed-with-errors-ink"),
            Self::Info => ("info", "info", "status-running-ink"),
            Self::Neutral => ("neutral", "faint", "muted-foreground"),
            Self::Succeeded => ("status-succeeded", "status-succeeded", "status-succeeded-ink"),
            Self::Failed => ("status-failed", "status-failed", "status-failed-ink"),
            Self::Running => ("status-running", "status-running", "status-running-ink"),
            Self::Queued => ("status-queued", "status-queued", "status-queued-ink"),
            Self::Pending => ("status-pending", "status-pending", "status-pending-ink"),
            Self::Waiting => ("status-waiting", "status-waiting", "status-waiting-ink"),
            Self::Cancelled => ("status-cancelled", "status-cancelled", "status-cancelled-ink"),
            Self::Skipped => ("status-skipped", "status-skipped", "status-skipped-ink"),
            Self::CompletedWithErrors => (
                "status-completed-with-errors",
                "status-completed-with-errors",
                "status-completed-with-errors-ink",
            ),
        }
    }

    pub(crate) fn chip(self) -> &'static str {
        self.keys().0
    }

    /// The color itself, for a dot or a bar.
    pub fn color(self, t: &Tokens) -> Hsla {
        t.color(self.keys().1)
    }

    /// The text color, for words in this color.
    pub fn ink(self, t: &Tokens) -> Hsla {
        t.color(self.keys().2)
    }
}

/// The label and the look of a state.
#[derive(Clone, Debug, PartialEq)]
pub struct StatusLook {
    pub label: SharedString,
    pub color: StatusColor,
    /// The state is in progress, so its dot pulses.
    pub live: bool,
}

impl StatusLook {
    pub fn new(label: impl Into<SharedString>, color: StatusColor) -> Self {
        Self {
            label: label.into(),
            color,
            live: color == StatusColor::Running,
        }
    }

    pub fn live(mut self, live: bool) -> Self {
        self.live = live;
        self
    }
}

#[derive(Default)]
struct Statuses(HashMap<SharedString, StatusLook>);

impl Global for Statuses {}

/// Adds the app's own states (`draft`, `review`, `published`). They replace known states with the
/// same name.
pub fn set_statuses(cx: &mut App, statuses: impl IntoIterator<Item = (impl Into<SharedString>, StatusLook)>) {
    cx.set_global(Statuses(
        statuses.into_iter().map(|(name, look)| (name.into(), look)).collect(),
    ));
}

/// The look of a state by its name. An unknown state shows its name in the neutral color.
pub fn status_look(name: &str, cx: &App) -> StatusLook {
    if let Some(look) = cx.try_global::<Statuses>().and_then(|own| own.0.get(name)) {
        return look.clone();
    }
    let color = match name {
        "succeeded" => StatusColor::Succeeded,
        "failed" => StatusColor::Failed,
        "running" => StatusColor::Running,
        "queued" => StatusColor::Queued,
        "pending" => StatusColor::Pending,
        "waiting" => StatusColor::Waiting,
        "cancelled" => StatusColor::Cancelled,
        "skipped" => StatusColor::Skipped,
        "completed_with_errors" => StatusColor::CompletedWithErrors,
        "ok" => StatusColor::Good,
        "warn" => StatusColor::Warning,
        "fail" | "error" => StatusColor::Critical,
        _ => StatusColor::Neutral,
    };
    StatusLook::new(name.replace('_', " ").to_lowercase(), color)
}

/// Makes `child` pulse, as the mark of a live state does. All of them use the same clock, and they
/// do not move with reduced motion. It draws 30 steps in a second, not one for each frame of the
/// screen.
pub fn live<E: IntoElement + gpui::Styled + 'static>(id: impl Into<ElementId>, child: E) -> impl IntoElement {
    let breath = gpui::Animation::new(std::time::Duration::from_millis(1600))
        .repeat_synced()
        .with_max_fps(crate::parts::MOTION_FPS);
    child.with_animation(id, breath, |child, share| {
        let dim = gpui::ease_in_out(1.0 - (share * 2.0 - 1.0).abs());
        child.opacity(1.0 - 0.65 * dim)
    })
}

/// The dot of a state, with the width `side`. It pulses while the state is live.
pub fn status_dot(id: impl Into<ElementId>, look: &StatusLook, side: Pixels, t: &Tokens) -> gpui::AnyElement {
    let mark = dot(side, look.color.color(t));
    if look.live {
        live(id, mark).into_any_element()
    } else {
        mark.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc, time::Duration};

    use gpui::{Context, Render, TestAppContext, Window, div, prelude::*};

    struct Page(Rc<Cell<usize>>);

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.0.set(self.0.get() + 1);
            div().size_full().child(super::live("mark", div().size_4()))
        }
    }

    #[gpui::test]
    fn a_live_mark_draws_its_view_thirty_times_a_second(cx: &mut TestAppContext) {
        let drawn = Rc::new(Cell::new(0));
        let _window = cx.add_window({
            let drawn = drawn.clone();
            move |_, _| Page(drawn)
        });
        cx.run_until_parked();
        let first = drawn.get();
        // two seconds, in the steps of a screen of 60 Hz
        for _ in 0..120 {
            cx.executor().advance_clock(Duration::from_micros(16_667));
            cx.run_until_parked();
        }
        let drawn = drawn.get() - first;
        assert!((58..=61).contains(&drawn), "{drawn} times in two seconds");
    }
}
