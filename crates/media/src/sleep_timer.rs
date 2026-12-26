//! A sleep timer for a long listen: the time when playback stops, the menu that sets it, and the
//! steps that count it down. The steps know the difference between playback and a seek, and between
//! the end of a chapter and a jump.

use std::rc::Rc;

use gpui::{App, ElementId, SharedString, Window, prelude::*, px};
use sokkel_gpui::{Align, Button, ControlSize, Menu, MenuItem, Side, icons, phrase, tokens, word};

use crate::chapters::chapter_index;
use sokkel_gpui::seconds::format_length;

/// The time when playback stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SleepTimer {
    /// After this number of minutes of playback.
    Minutes(u32),
    /// At the end of the current chapter.
    Chapter,
    /// At the end of the current item.
    End,
}

/// The default minutes in the menu.
pub const SLEEP_MINUTES: [u32; 6] = [5, 10, 15, 30, 45, 60];

/// The fastest a listener plays, and the seconds a report may lag.
const FASTEST: f64 = 4.0;
const LAG: f64 = 1.0;

/// Whether a position reported `seconds` after the last plays on from it, rather than seeking:
/// forward, and no further than playing at any speed could go.
fn played_on(from: f64, to: f64, seconds: f64) -> bool {
    let step = to - from;
    step >= 0.0 && step <= seconds.max(0.0) * FASTEST + LAG
}

/// A sleep timer that runs. The app keeps it beside its player and updates it during playback.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SleepState {
    timer: Option<SleepTimer>,
    left: f64,
    /// The chapter whose end is waited for.
    chapter: Option<usize>,
    position: f64,
}

impl SleepState {
    pub fn timer(&self) -> Option<SleepTimer> {
        self.timer
    }

    /// The number of seconds left, for a timer in minutes.
    pub fn remaining(&self) -> Option<f64> {
        matches!(self.timer, Some(SleepTimer::Minutes(_))).then_some(self.left)
    }

    /// Sets or stops the timer while the item is at `position`. `chapters` has the start of each
    /// chapter in seconds.
    pub fn set(&mut self, timer: Option<SleepTimer>, position: f64, chapters: &[f64]) {
        *self = Self {
            timer,
            left: match timer {
                Some(SleepTimer::Minutes(minutes)) => f64::from(minutes) * 60.0,
                _ => 0.0,
            },
            chapter: chapter_index(chapters, position),
            position,
        };
    }

    /// Updates the timer with the `seconds` since the last step and the current `position`. It
    /// returns true when the timer ends, and the app must then pause. The minutes do not count
    /// during a pause. After a seek to another chapter, the timer waits for the end of that
    /// chapter.
    pub fn step(&mut self, seconds: f64, playing: bool, position: f64, chapters: &[f64]) -> bool {
        let from = std::mem::replace(&mut self.position, position);
        let out = match self.timer {
            Some(SleepTimer::Minutes(_)) if playing => {
                self.left -= seconds;
                self.left <= 0.0
            }
            Some(SleepTimer::Chapter) => {
                let was = std::mem::replace(&mut self.chapter, chapter_index(chapters, position));
                playing && self.chapter > was && played_on(from, position, seconds)
            }
            _ => false,
        };
        if out {
            self.timer = None;
        }
        out
    }

    /// Call it at the end of the current item. It returns true when the timer waited for this end.
    /// The app must then stop and not go to the next item.
    pub fn ended(&mut self) -> bool {
        self.timer
            .take_if(|timer| matches!(timer, SleepTimer::End | SleepTimer::Chapter))
            .is_some()
    }
}

type Change = Rc<dyn Fn(&Option<SleepTimer>, &mut Window, &mut App)>;

/// A moon button for the controls of a player, which opens the choice of when playback stops. While
/// a timer runs, the moon has the accent color. For a timer in minutes, the time left is beside it.
#[derive(IntoElement)]
pub struct SleepTimerMenu {
    id: ElementId,
    timer: Option<SleepTimer>,
    remaining: Option<f64>,
    minutes: Vec<u32>,
    chapters: bool,
    open: bool,
    change: Option<Change>,
}

impl SleepTimerMenu {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            timer: None,
            remaining: None,
            minutes: SLEEP_MINUTES.to_vec(),
            chapters: false,
            open: false,
            change: None,
        }
    }

    /// The timer that runs. The default is none.
    pub fn value(mut self, timer: impl Into<Option<SleepTimer>>) -> Self {
        self.timer = timer.into();
        self
    }

    /// The number of seconds left of a timer in minutes, from [`SleepState::remaining`].
    pub fn remaining(mut self, seconds: impl Into<Option<f64>>) -> Self {
        self.remaining = seconds.into();
        self
    }

    pub fn minutes(mut self, minutes: impl IntoIterator<Item = u32>) -> Self {
        self.minutes = minutes.into_iter().collect();
        self
    }

    /// Whether the menu also has the end of the chapter, for an item with chapters.
    pub fn chapters(mut self, chapters: bool) -> Self {
        self.chapters = chapters;
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn on_change(mut self, change: impl Fn(&Option<SleepTimer>, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for SleepTimerMenu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let label = word(cx, "sleepTimer.label");
        let in_minutes = |minutes: u32| phrase(cx, "sleepTimer.minutes", &[("minutes", (minutes as usize).into())]);
        let left = match self.timer {
            Some(SleepTimer::Minutes(_)) => self.remaining.map(|left| format_length(left.ceil())),
            _ => None,
        };
        let state: Option<SharedString> = match (self.timer, &left) {
            (None, _) => None,
            (_, Some(left)) => Some(phrase(cx, "sleepTimer.left", &[("time", left.clone().into())])),
            (Some(SleepTimer::Minutes(minutes)), _) => Some(in_minutes(minutes)),
            (Some(SleepTimer::Chapter), _) => Some(word(cx, "sleepTimer.chapter")),
            (Some(SleepTimer::End), _) => Some(word(cx, "sleepTimer.end")),
        };
        let name: SharedString = match state {
            Some(state) => format!("{label}: {state}").into(),
            None => label,
        };
        let choice = |label: SharedString, timer: Option<SleepTimer>| {
            let change = self.change.clone();
            MenuItem::radio(label, self.timer == timer, move |_, window, cx| {
                if let Some(change) = &change {
                    change(&timer, window, cx);
                }
            })
        };
        let mut items = vec![choice(word(cx, "sleepTimer.off"), None), MenuItem::Separator];
        for minutes in &self.minutes {
            items.push(choice(in_minutes(*minutes), Some(SleepTimer::Minutes(*minutes))));
        }
        items.push(MenuItem::Separator);
        if self.chapters {
            items.push(choice(word(cx, "sleepTimer.chapter"), Some(SleepTimer::Chapter)));
        }
        items.push(choice(word(cx, "sleepTimer.end"), Some(SleepTimer::End)));
        let ink = t.color(if self.timer.is_some() {
            "primary-ink"
        } else {
            "muted-foreground"
        });
        let id = self.id.clone();
        Menu::new((self.id, "menu"), items)
            .side(Side::Top)
            .align(Align::End)
            .min_width(px(96.0))
            .default_open(self.open)
            .trigger(move |menu, _, cx| {
                Button::new((id, "button"), left.unwrap_or_default())
                    .named(name)
                    .ghost()
                    .size(ControlSize::Sm)
                    .icon(icons::MOON)
                    .ink(ink)
                    .menu(menu.is_open(cx))
                    .on_click(menu.toggles())
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHAPTERS: [f64; 3] = [0.0, 100.0, 200.0];

    fn set(timer: SleepTimer, position: f64) -> SleepState {
        let mut state = SleepState::default();
        state.set(Some(timer), position, &CHAPTERS);
        state
    }

    #[test]
    fn minutes_run_only_while_playing() {
        let mut state = set(SleepTimer::Minutes(1), 0.0);
        assert!(!state.step(50.0, true, 50.0, &CHAPTERS));
        assert!(!state.step(50.0, false, 50.0, &CHAPTERS));
        assert_eq!(state.remaining(), Some(10.0));
        assert!(state.step(10.0, true, 60.0, &CHAPTERS));
        assert_eq!(state.timer(), None);
        assert!(!state.step(1.0, true, 61.0, &CHAPTERS));
    }

    #[test]
    fn a_chapter_ends_by_playing_on_and_not_by_a_seek() {
        let mut state = set(SleepTimer::Chapter, 98.0);
        assert!(!state.step(1.0, true, 99.0, &CHAPTERS));
        assert!(state.step(1.5, true, 100.5, &CHAPTERS));

        let mut state = set(SleepTimer::Chapter, 20.0);
        // a seek into the second waits for the second's end
        assert!(!state.step(0.25, true, 150.0, &CHAPTERS));
        assert!(!state.step(0.25, true, 40.0, &CHAPTERS));
        assert!(!state.step(0.25, true, 199.0, &CHAPTERS));
        assert!(state.step(1.0, true, 200.0, &CHAPTERS));
    }

    #[test]
    fn the_end_of_what_plays_runs_out_the_timers_that_wait_for_it() {
        assert!(set(SleepTimer::End, 0.0).ended());
        assert!(set(SleepTimer::Chapter, 250.0).ended());
        assert!(!set(SleepTimer::Minutes(5), 0.0).ended());
    }
}
