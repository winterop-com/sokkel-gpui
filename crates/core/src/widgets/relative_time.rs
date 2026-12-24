//! Relative time (sokkel-ui `RelativeTime`): a time said by how far it is from now, "3 minutes
//! ago", with the exact moment in its tooltip.

use std::time::Duration;

use gpui::{App, ElementId, Role, Window, div, prelude::*, px};

use crate::{
    Day, TextExt, Tooltip, Zone, clock,
    dates::{day_of_instant, moment, write_instant},
    focus, focus_outline, locale, now, probe, ring, tokens,
};

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// The units a distance is cut to, each with its short word.
const UNITS: [(&str, &str, i64); 6] = [
    ("year", "yr.", 365 * DAY),
    ("month", "mo.", 30 * DAY),
    ("week", "wk.", 7 * DAY),
    ("day", "day", DAY),
    ("hour", "hr.", HOUR),
    ("minute", "min.", MINUTE),
];

/// A distance in milliseconds, behind now below zero, in its largest whole unit: "3 minutes ago",
/// "in 2 hours", "yesterday", and "now" within a minute. In English, as `Intl` writes it; `short`
/// says "3 min. ago".
pub fn relative_time(distance: i64, short: bool) -> String {
    let Some((unit, cut, size)) = UNITS.into_iter().find(|(_, _, size)| distance.abs() >= *size) else {
        return "now".into();
    };
    let count = distance.abs() / size;
    let past = distance < 0;
    if count == 1 && size >= DAY {
        return match (unit, past) {
            ("day", true) => "yesterday".into(),
            ("day", false) => "tomorrow".into(),
            (_, true) => format!("last {}", if short { cut } else { unit }),
            (_, false) => format!("next {}", if short { cut } else { unit }),
        };
    }
    let plural = if count == 1 || (short && size != DAY) { "" } else { "s" };
    let unit = if short { cut } else { unit };
    if past {
        format!("{count} {unit}{plural} ago")
    } else {
        format!("in {count} {unit}{plural}")
    }
}

/// How often a time this far off is read again.
pub(crate) fn tick(distance: i64) -> Duration {
    Duration::from_secs(match distance.abs() {
        away if away < HOUR => 15,
        away if away < DAY => 60,
        _ => 3600,
    })
}

#[derive(IntoElement)]
pub struct RelativeTime {
    id: ElementId,
    at: i64,
    now: Option<i64>,
    short: bool,
    horizon: Option<i64>,
    zone: Option<Zone>,
    stop: bool,
}

impl RelativeTime {
    /// The moment `at`, in milliseconds since the epoch.
    pub fn new(id: impl Into<ElementId>, at: i64) -> Self {
        Self {
            id: id.into(),
            at,
            now: None,
            short: false,
            horizon: None,
            zone: None,
            stop: true,
        }
    }

    /// The moment to count from; the shared clock without one.
    pub fn now(mut self, now: i64) -> Self {
        self.now = Some(now);
        self
    }

    /// "3 min. ago" for "3 minutes ago".
    pub fn short(mut self) -> Self {
        self.short = true;
        self
    }

    /// Farther off than this many milliseconds it says its date.
    pub fn horizon(mut self, away: i64) -> Self {
        self.horizon = Some(away);
        self
    }

    /// The zone the exact moment is told in; the app's without one.
    pub fn zone(mut self, zone: Zone) -> Self {
        self.zone = Some(zone);
        self
    }

    /// Whether Tab stops at it; not in a row that is a press target itself.
    pub fn tab_stop(mut self, stop: bool) -> Self {
        self.stop = stop;
        self
    }
}

impl RenderOnce for RelativeTime {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let now = match self.now {
            Some(now) => now,
            None => clock(self.id.clone(), tick(self.at - now(cx)), window, cx),
        };
        let distance = self.at - now;
        let zone = self.zone.unwrap_or_else(|| crate::zone(cx));
        let words = match self.horizon {
            Some(horizon) if distance.abs() > horizon => day_of_instant(&write_instant(self.at), &zone)
                .map(Day::medium)
                .unwrap_or_default(),
            _ => relative_time(distance, self.short),
        };
        let exact = moment(self.at, true, locale(cx), &zone);
        let focus = focus(self.id.clone(), window, cx);
        let shown = self.stop && focus.visible;
        let time = div()
            .id(self.id.clone())
            .role(Role::Time)
            .aria_label(words.clone())
            .relative()
            .flex_none()
            .tabular()
            .whitespace_nowrap()
            .when(self.stop, |time| time.track_focus(&focus.handle.tab_stop(true)))
            .child(probe(words.clone()))
            .child(words)
            .when(shown, |time| {
                time.child(ring(focus_outline(&t), t.length("radius-mini"), px(0.0)))
            });
        Tooltip::new(exact).on(self.id, shown, time, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_as_the_web_says_them() {
        assert_eq!(relative_time(-48 * MINUTE, false), "48 minutes ago");
        assert_eq!(relative_time(-30_000, false), "now");
        assert_eq!(relative_time(-29 * HOUR, false), "yesterday");
        assert_eq!(relative_time(-3 * DAY - HOUR, false), "3 days ago");
        assert_eq!(relative_time(-9 * DAY, false), "last week");
        assert_eq!(relative_time(150 * MINUTE, false), "in 2 hours");
        assert_eq!(relative_time(-HOUR, false), "1 hour ago");
    }

    #[test]
    fn short_words_keep_their_days() {
        assert_eq!(relative_time(-3 * MINUTE, true), "3 min. ago");
        assert_eq!(relative_time(5 * HOUR, true), "in 5 hr.");
        assert_eq!(relative_time(-3 * DAY, true), "3 days ago");
        assert_eq!(relative_time(-9 * DAY, true), "last wk.");
    }
}
