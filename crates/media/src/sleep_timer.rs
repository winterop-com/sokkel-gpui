//! A sleep timer for a long listen: when playback stops, the menu that sets it, and the steps that
//! run it out, telling playing on from a seek and a chapter's end from a jump.

use std::rc::Rc;

use gpui::{App, ElementId, SharedString, Window, prelude::*, px};
use sokkel_gpui::{Align, Button, ControlSize, Menu, MenuItem, Side, icons, phrase, tokens, word};

use crate::chapters::chapter_index;
use sokkel_gpui::seconds::format_length;

/// When playback stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SleepTimer {
    /// After this many minutes of playing.
    Minutes(u32),
    /// At the end of the chapter playing.
    Chapter,
    /// At the end of what plays.
    End,
}

/// The minutes the menu offers unless told others.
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

/// A running sleep timer, which an app keeps beside its player and moves on with it.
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

    /// The seconds left of a timer in minutes.
    pub fn remaining(&self) -> Option<f64> {
        matches!(self.timer, Some(SleepTimer::Minutes(_))).then_some(self.left)
    }

    /// Sets or stops the timer while what plays is at `position`; `chapters` are the seconds each
    /// chapter starts at.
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

    /// Moves on by the `seconds` passed since the last step, with what plays now at `position`: true
    /// as the timer runs out, when the app pauses. A pause holds the minutes; a seek into another
    /// chapter waits for that one's end instead.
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

    /// What plays has come to its end: true when the timer waited for that, so the app stops rather
    /// than going on to the next.
    pub fn ended(&mut self) -> bool {
        self.timer
            .take_if(|timer| matches!(timer, SleepTimer::End | SleepTimer::Chapter))
            .is_some()
    }
}

type Change = Rc<dyn Fn(&Option<SleepTimer>, &mut Window, &mut App)>;

/// A moon for a player's controls that opens the choice of when it stops; while a timer runs the
/// moon is in the accent, with the time left beside it when it counts minutes.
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

    /// The timer running; none without.
    pub fn value(mut self, timer: impl Into<Option<SleepTimer>>) -> Self {
        self.timer = timer.into();
        self
    }

    /// The seconds left of a timer in minutes, as [`SleepState::remaining`] says.
    pub fn remaining(mut self, seconds: impl Into<Option<f64>>) -> Self {
        self.remaining = seconds.into();
        self
    }

    pub fn minutes(mut self, minutes: impl IntoIterator<Item = u32>) -> Self {
        self.minutes = minutes.into_iter().collect();
        self
    }

    /// Offers the end of the chapter too, for what has chapters.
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
