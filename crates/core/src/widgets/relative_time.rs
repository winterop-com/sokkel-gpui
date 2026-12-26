//! Relative time (sokkel-ui `RelativeTime`): a time as its distance from now, "3 minutes ago", with the exact time in
//! its tooltip.

use std::time::Duration;

use gpui::{App, ElementId, Role, Window, div, prelude::*, px};

use crate::{
    TextExt, Tooltip, Zone, clock,
    dates::{day_of_instant, medium_day, moment, write_instant},
    focus, focus_outline, locale, now, probe, ring, tokens,
    tongue::tongue,
};

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// The sizes of the units that a distance is cut to, from the year to the minute.
const UNITS: [i64; 6] = [365 * DAY, 30 * DAY, 7 * DAY, DAY, HOUR, MINUTE];

/// A distance in milliseconds as words, in its largest full unit: "3 minutes ago", "in 2 hours", "yesterday". Within a
/// minute, it is "now". A distance below zero is in the past.
///
/// The words are in English, as `Intl` writes them. With `short`, they are "3 min. ago". [`relative_time_in`] uses the
/// words of a locale.
pub fn relative_time(distance: i64, short: bool) -> String {
    relative_time_in(distance, short, "en-US")
}

/// The same as [`relative_time`], in the words of `locale`, as `Intl.RelativeTimeFormat` with `numeric: auto` writes
/// them: "for 3 minutter siden" in nb-NO. For a language that has no words here, the result is in English.
pub fn relative_time_in(distance: i64, short: bool, locale: &str) -> String {
    let tongue = tongue(locale);
    match UNITS.iter().position(|size| distance.abs() >= *size) {
        Some(unit) => tongue.relative(distance / UNITS[unit], unit, short),
        None => tongue.now().to_owned(),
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
    /// The time `at`, in milliseconds since the epoch.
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

    /// The time to count from. The default is the shared clock.
    pub fn now(mut self, now: i64) -> Self {
        self.now = Some(now);
        self
    }

    /// Shows "3 min. ago" for "3 minutes ago".
    pub fn short(mut self) -> Self {
        self.short = true;
        self
    }

    /// Shows the date in place of the distance, if the time is farther away than this number of milliseconds.
    pub fn horizon(mut self, away: i64) -> Self {
        self.horizon = Some(away);
        self
    }

    /// The time zone for the exact time. The default is the app's zone.
    pub fn zone(mut self, zone: Zone) -> Self {
        self.zone = Some(zone);
        self
    }

    /// Whether Tab stops at the time. Use false in a row that is itself a button.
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
                .map(|day| medium_day(day, locale(cx)))
                .unwrap_or_default(),
            _ => relative_time_in(distance, self.short, locale(cx)),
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
    use gpui::{Context, Render, TestAppContext, VisualTestContext};

    use super::*;
    use crate::{Catalog, Probe};

    /// The distances that the words below are for, behind now and ahead of it.
    const AWAY: [i64; 19] = [
        30_000,
        MINUTE,
        2 * MINUTE,
        48 * MINUTE,
        HOUR,
        150 * MINUTE,
        23 * HOUR,
        29 * HOUR,
        2 * DAY,
        3 * DAY + HOUR,
        4 * DAY,
        9 * DAY,
        14 * DAY,
        30 * DAY,
        64 * DAY,
        365 * DAY,
        800 * DAY,
        4 * 365 * DAY,
        1500 * 365 * DAY,
    ];

    /// What `relativeTime` of sokkel-ui writes for each distance, with `Intl.RelativeTimeFormat` of
    /// bun 1.5.0 (ICU 78.1). A line has the long words behind now and ahead, then the short words.
    const WEB: [(&str, &str); 4] = [
        (
            "en-US",
            "now | now | now | now
            1 minute ago | in 1 minute | 1 min. ago | in 1 min.
            2 minutes ago | in 2 minutes | 2 min. ago | in 2 min.
            48 minutes ago | in 48 minutes | 48 min. ago | in 48 min.
            1 hour ago | in 1 hour | 1 hr. ago | in 1 hr.
            2 hours ago | in 2 hours | 2 hr. ago | in 2 hr.
            23 hours ago | in 23 hours | 23 hr. ago | in 23 hr.
            yesterday | tomorrow | yesterday | tomorrow
            2 days ago | in 2 days | 2 days ago | in 2 days
            3 days ago | in 3 days | 3 days ago | in 3 days
            4 days ago | in 4 days | 4 days ago | in 4 days
            last week | next week | last wk. | next wk.
            2 weeks ago | in 2 weeks | 2 wk. ago | in 2 wk.
            last month | next month | last mo. | next mo.
            2 months ago | in 2 months | 2 mo. ago | in 2 mo.
            last year | next year | last yr. | next yr.
            2 years ago | in 2 years | 2 yr. ago | in 2 yr.
            4 years ago | in 4 years | 4 yr. ago | in 4 yr.
            1,500 years ago | in 1,500 years | 1,500 yr. ago | in 1,500 yr.",
        ),
        (
            "nb-NO",
            "nå | nå | nå | nå
            for 1 minutt siden | om 1 minutt | for 1 min siden | om 1 min
            for 2 minutter siden | om 2 minutter | for 2 min siden | om 2 min
            for 48 minutter siden | om 48 minutter | for 48 min siden | om 48 min
            for 1 time siden | om 1 time | for 1 t siden | om 1 t
            for 2 timer siden | om 2 timer | for 2 t siden | om 2 t
            for 23 timer siden | om 23 timer | for 23 t siden | om 23 t
            i går | i morgen | i går | i morgen
            i forgårs | i overmorgen | i forgårs | i overmorgen
            for 3 dager siden | om 3 dager | for 3 d. siden | om 3 d.
            for 4 dager siden | om 4 dager | for 4 d. siden | om 4 d.
            forrige uke | neste uke | forrige uke | neste uke
            for 2 uker siden | om 2 uker | for 2 u. siden | om 2 u.
            forrige måned | neste måned | forrige md. | neste md.
            for 2 måneder siden | om 2 måneder | for 2 md. siden | om 2 md.
            i fjor | neste år | i fjor | neste år
            for 2 år siden | om 2 år | for 2 år siden | om 2 år
            for 4 år siden | om 4 år | for 4 år siden | om 4 år
            for 1\u{a0}500 år siden | om 1\u{a0}500 år | for 1\u{a0}500 år siden | om 1\u{a0}500 år",
        ),
        (
            "nn-NO",
            "no | no | no | no
            for 1 minutt sidan | om 1 minutt | for 1 min sidan | om 1 min
            for 2 minutt sidan | om 2 minutt | for 2 min sidan | om 2 min
            for 48 minutt sidan | om 48 minutt | for 48 min sidan | om 48 min
            for 1 time sidan | om 1 time | for 1 t sidan | om 1 t
            for 2 timar sidan | om 2 timar | for 2 t sidan | om 2 t
            for 23 timar sidan | om 23 timar | for 23 t sidan | om 23 t
            i går | i morgon | i går | i morgon
            i førgår | i overmorgon | i forgårs | i overmorgen
            for 3 døgn sidan | om 3 dager | for 3 d. sidan | om 3 d.
            for 4 døgn sidan | om 4 dager | for 4 d. sidan | om 4 d.
            førre veke | neste veke | førre veke | neste veke
            for 2 veker sidan | om 2 veker | for 2 v. sidan | om 2 v.
            førre månad | neste månad | førre md. | neste md.
            for 2 månadar sidan | om 2 månadar | for 2 md. sidan | om 2 md.
            i fjor | neste år | i fjor | neste år
            for 2 år sidan | om 2 år | for 2 år sidan | om 2 år
            for 4 år sidan | om 4 år | for 4 år sidan | om 4 år
            for 1\u{a0}500 år sidan | om 1\u{a0}500 år | for 1\u{a0}500 år sidan | om 1\u{a0}500 år",
        ),
        (
            "fil-PH",
            "ngayon | ngayon | ngayon | ngayon
            1 minuto ang nakalipas | sa 1 minuto | 1 min. ang nakalipas | sa 1 min.
            2 minuto ang nakalipas | sa 2 minuto | 2 min. ang nakalipas | sa 2 min.
            48 minuto ang nakalipas | sa 48 minuto | 48 min. ang nakalipas | sa 48 min.
            1 oras ang nakalipas | sa 1 oras | 1 oras ang nakalipas | sa 1 oras
            2 oras ang nakalipas | sa 2 oras | 2 oras ang nakalipas | sa 2 oras
            23 oras ang nakalipas | sa 23 oras | 23 oras ang nakalipas | sa 23 oras
            kahapon | bukas | kahapon | bukas
            Araw bago ang kahapon | Samakalawa | Araw bago ang kahapon | Samakalawa
            3 araw ang nakalipas | sa 3 araw | 3 araw ang nakalipas | sa 3 (na) araw
            4 araw ang nakalipas | sa 4 araw | 4 (na) araw ang nakalipas | sa 4 araw
            nakalipas na linggo | susunod na linggo | nakaraang linggo | susunod na linggo
            2 linggo ang nakalipas | sa 2 linggo | 2 linggo ang nakalipas | sa 2 linggo
            nakaraang buwan | susunod na buwan | nakaraang buwan | susunod na buwan
            2 buwan ang nakalipas | sa 2 buwan | 2 buwan ang nakalipas | sa 2 buwan
            nakaraang taon | susunod na taon | nakaraang taon | susunod na taon
            2 taon ang nakalipas | sa 2 taon | 2 taon ang nakalipas | sa 2 taon
            4 taon ang nakalipas | sa 4 taon | 4 taon ang nakalipas | sa 4 taon
            1,500 taon ang nakalipas | sa 1,500 taon | 1,500 taon ang nakalipas | sa 1,500 taon",
        ),
    ];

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

    #[test]
    fn each_locale_says_a_distance_as_the_web_does() {
        for (locale, said) in WEB {
            assert_eq!(said.lines().count(), AWAY.len(), "{locale}");
            for (away, line) in AWAY.into_iter().zip(said.lines()) {
                let written = [(-away, false), (away, false), (-away, true), (away, true)]
                    .map(|(distance, short)| relative_time_in(distance, short, locale));
                let web: Vec<&str> = line.split('|').map(str::trim).collect();
                assert_eq!(written.as_slice(), web, "{locale}, {away} ms");
            }
        }
    }

    #[test]
    fn a_language_without_words_here_is_said_in_english() {
        assert_eq!(relative_time_in(-3 * DAY, false, "sv-SE"), "3 days ago");
        assert_eq!(relative_time_in(30_000, true, "sv-SE"), "now");
        // a tag with only the language, and the tag that Norwegian had before
        assert_eq!(relative_time_in(-2 * DAY, false, "nn"), "i førgår");
        assert_eq!(relative_time_in(DAY, false, "no"), "i morgen");
    }

    struct Page;

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            // noon of 20 November 2026 in UTC
            let now = 1_795_176_000_000;
            let near = RelativeTime::new("near", now - 3 * DAY).now(now);
            let far = RelativeTime::new("far", now - 40 * DAY).now(now).horizon(30 * DAY);
            div().child(near.zone(Zone::utc())).child(far.zone(Zone::utc()))
        }
    }

    #[gpui::test]
    fn the_part_says_the_words_of_the_locale_of_the_app(cx: &mut TestAppContext) {
        cx.update(|cx| {
            if !cx.has_global::<crate::Theme>() {
                crate::init(cx);
            }
            Catalog::default().locale("nb-NO").install(cx);
        });
        let window = cx.add_window(|_, _| Page);
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        let said = cx.update(|window, cx| {
            cx.set_global(Probe::default());
            window.draw(cx).clear(cx);
            let named = &cx.global::<Probe>().0;
            named.iter().map(|(name, _)| name.to_string()).collect::<Vec<_>>()
        });
        assert!(said.iter().any(|name| name == "for 3 dager siden"), "{said:?}");
        assert!(said.iter().any(|name| name == "11. okt. 2026"), "{said:?}");
    }
}
