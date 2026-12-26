//! Freshness (sokkel-design `parts/freshness`): the age of a reading, from one shared clock.

use std::time::Duration;

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*};

use crate::{
    PaintExt, TextExt, TextRole, Tooltip, Zone, clock, dates::moment, live, locale, phrase, row, tokens, word,
};

const SECOND: i64 = 1000;
const MINUTE: i64 = 60 * SECOND;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreshnessState {
    /// The reading arrived a moment ago.
    Live,
    /// The reading arrived a short time ago.
    Recent,
    /// The reading becomes old.
    Stale,
    /// The reading is too old to be reliable, or there was never one.
    Lost,
}

impl FreshnessState {
    fn key(self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::Recent => "rest",
            Self::Stale => "stale",
            Self::Lost => "lost",
        }
    }
}

/// The ages at which a reading changes from one state to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FreshnessThresholds {
    pub live: Duration,
    pub stale: Duration,
    pub lost: Duration,
}

impl Default for FreshnessThresholds {
    fn default() -> Self {
        Self {
            live: Duration::from_secs(5),
            stale: Duration::from_secs(60),
            lost: Duration::from_secs(5 * 60),
        }
    }
}

/// The state of a reading at an age in milliseconds. If there is no reading, the state is lost.
pub fn freshness_of(age: Option<i64>, thresholds: FreshnessThresholds) -> FreshnessState {
    let under = |age: i64, limit: Duration| age < limit.as_millis() as i64;
    match age {
        Some(age) if under(age, thresholds.live) => FreshnessState::Live,
        Some(age) if under(age, thresholds.stale) => FreshnessState::Recent,
        Some(age) if under(age, thresholds.lost) => FreshnessState::Stale,
        _ => FreshnessState::Lost,
    }
}

/// An age in words, in the largest full unit: "2 min ago".
pub fn freshness_text(age: Option<i64>, live: Duration, cx: &App) -> SharedString {
    let Some(age) = age else {
        return word(cx, "freshness.never");
    };
    let past = age.max(0);
    let (id, unit) = match past {
        _ if past < live.as_millis() as i64 => return word(cx, "freshness.live"),
        _ if past < MINUTE => ("freshness.seconds", SECOND),
        _ if past < HOUR => ("freshness.minutes", MINUTE),
        _ if past < DAY => ("freshness.hours", HOUR),
        _ => ("freshness.days", DAY),
    };
    phrase(cx, id, &[("count", ((past / unit) as usize).into())])
}

/// How often a mark of this age is read again: each second under a minute, every five under an
/// hour, then each minute.
fn tick(age: i64) -> Duration {
    Duration::from_millis(match age {
        _ if age < MINUTE => SECOND,
        _ if age < HOUR => 5 * SECOND,
        _ => MINUTE,
    } as u64)
}

#[derive(IntoElement)]
pub struct Freshness {
    id: ElementId,
    at: Option<i64>,
    now: Option<i64>,
    thresholds: FreshnessThresholds,
    dot: bool,
    zone: Option<Zone>,
}

impl Freshness {
    /// A reading from the time `at`, in milliseconds since the epoch, or `None` if there is no reading yet.
    pub fn new(id: impl Into<ElementId>, at: impl Into<Option<i64>>) -> Self {
        Self {
            id: id.into(),
            at: at.into(),
            now: None,
            thresholds: FreshnessThresholds::default(),
            dot: true,
            zone: None,
        }
    }

    /// The current time for the age. The default is the shared clock.
    pub fn now(mut self, now: impl Into<Option<i64>>) -> Self {
        self.now = now.into();
        self
    }

    pub fn thresholds(mut self, thresholds: FreshnessThresholds) -> Self {
        self.thresholds = thresholds;
        self
    }

    pub fn no_dot(mut self) -> Self {
        self.dot = false;
        self
    }

    /// The time zone for the time in the tooltip. The default is the app's zone.
    pub fn zone(mut self, zone: Zone) -> Self {
        self.zone = Some(zone);
        self
    }
}

impl RenderOnce for Freshness {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        // without a reading there is no age to keep up with
        let age = self.at.map(|at| {
            let now = self.now.unwrap_or_else(|| {
                let every = tick(crate::now(cx) - at);
                clock(self.id.clone(), every, window, cx)
            });
            now - at
        });
        let state = freshness_of(age, self.thresholds);
        let paint = |piece: &str| {
            t.try_paint(&format!("freshness.base.{}.{piece}", state.key()))
                .unwrap_or_default()
        };
        let words = freshness_text(age, self.thresholds.live, cx);
        let dot = paint("dot");
        let mark = (self.dot && (dot.ground.is_some() || dot.edge.is_some())).then(|| {
            let mark = div()
                .flex_none()
                .size(t.px(6.0))
                .rounded_full()
                .when(dot.ground.is_none(), |mark| mark.border_1())
                .paint(dot);
            if state == FreshnessState::Live {
                live("live", mark).into_any_element()
            } else {
                mark.into_any_element()
            }
        });
        let line = row()
            .id(self.id.clone())
            .role(Role::Time)
            .aria_label(words.clone())
            .flex_none()
            .gap(t.px(6.0))
            .text_role(&t, TextRole::Help)
            .tabular()
            .whitespace_nowrap()
            .paint(paint("words"))
            .children(mark)
            .child(words);
        let Some(at) = self.at else {
            return line.into_any_element();
        };
        let time = moment(
            at,
            age.is_some_and(|age| age >= DAY),
            locale(cx),
            &self.zone.unwrap_or_else(|| crate::zone(cx)),
        );
        Tooltip::new(phrase(cx, "freshness.updated", &[("time", time.into())]))
            .on(self.id, false, line, window, cx)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reading_ages_through_its_states() {
        let of = |age| freshness_of(age, FreshnessThresholds::default());
        assert_eq!(of(Some(0)), FreshnessState::Live);
        assert_eq!(of(Some(5 * SECOND)), FreshnessState::Recent);
        assert_eq!(of(Some(MINUTE)), FreshnessState::Stale);
        assert_eq!(of(Some(5 * MINUTE)), FreshnessState::Lost);
        assert_eq!(of(None), FreshnessState::Lost);
    }
}
