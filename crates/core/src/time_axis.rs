//! A time axis, after sokkel-ui's `time-axis`. It has the ticks that fit a width on the clock of a
//! zone, their lines down a lane, and their labels. A marked time shows its word on a chip. The run
//! timeline and the playback timeline draw their axis with it.

use gpui::{
    App, Bounds, Canvas, Hsla, Pixels, ShapedLine, SharedString, TextAlign, Window, canvas, fill, point, prelude::*,
    px, size,
};

use crate::dates::{clock_time, on_clock, short_day};
use crate::{Day, TextRole, Tokens, Zone, locale, one_line, tokens};

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// The steps ticks are placed at, from the finest.
const STEPS: [i64; 12] = [
    15 * MINUTE,
    30 * MINUTE,
    HOUR,
    2 * HOUR,
    3 * HOUR,
    6 * HOUR,
    12 * HOUR,
    DAY,
    2 * DAY,
    3 * DAY,
    7 * DAY,
    14 * DAY,
];
/// The least room a tick's label takes.
const TICK_ROOM: f32 = 64.0;
/// How far a tick's label stays from the mark's, so the two never overlap.
const MARK_ROOM: f32 = 40.0;

/// The time range of an axis, in milliseconds since the epoch, on the clock of a zone.
#[derive(Clone, Debug, PartialEq)]
pub struct TimeAxis {
    pub from: i64,
    pub to: i64,
    pub zone: Zone,
    /// A marked time on the axis, such as now or the live edge, and its word.
    pub mark: Option<(i64, SharedString)>,
}

impl TimeAxis {
    pub fn new(from: i64, to: i64) -> Self {
        Self {
            from,
            to,
            zone: Zone::utc(),
            mark: None,
        }
    }

    pub fn zone(mut self, zone: Zone) -> Self {
        self.zone = zone;
        self
    }

    pub fn mark(mut self, at: i64, word: impl Into<SharedString>) -> Self {
        self.mark = Some((at, word.into()));
        self
    }

    /// The position of a time on the axis as a share, limited to 0 to 1.
    pub fn share(&self, at: i64) -> f32 {
        ((at as f64 - self.from as f64) / self.span()).clamp(0.0, 1.0) as f32
    }

    fn span(&self) -> f64 {
        (self.to as f64 - self.from as f64).max(1.0)
    }

    /// The step between the ticks that fit `width`, and the time of each tick. A step of a day or
    /// more is always at midnight on the clock, also across a change of its offset.
    pub fn ticks(&self, width: Pixels) -> (i64, Vec<i64>) {
        let most = ((width / px(TICK_ROOM)).floor() as i64).max(2);
        let fits = self.span() / most as f64;
        let longest = STEPS[STEPS.len() - 1];
        let step = STEPS
            .into_iter()
            .find(|step| fits <= *step as f64)
            .unwrap_or_else(|| (fits / longest as f64).ceil() as i64 * longest);
        let offset = self.zone.offset_at(self.from);
        let first = ((self.from + offset) as f64 / step as f64).ceil() as i64 * step - offset;
        let ticks = (0..)
            .map_while(|nth: i64| first.checked_add(nth.checked_mul(step)?))
            .take_while(|at| *at <= self.to)
            .map(|at| {
                if step >= DAY {
                    at + offset - self.zone.offset_at(at)
                } else {
                    at
                }
            })
            .collect();
        (step, ticks)
    }

    /// The day of a time.
    pub fn day(&self, at: i64) -> Day {
        on_clock(at, &self.zone).0
    }

    /// The label of a tick in `locale`. It is the day (`Nov 17`) at midnight or for a step of a day
    /// or more, and the time (`14:00`) otherwise.
    pub fn label(&self, at: i64, step: i64, locale: &str) -> String {
        let (day, minutes) = on_clock(at, &self.zone);
        if minutes == 0 || step >= DAY {
            short_day(day, locale)
        } else {
            clock_time(at, &self.zone)
        }
    }

    fn marked(&self) -> Option<f32> {
        let (at, _) = self.mark.as_ref()?;
        (*at >= self.from && *at <= self.to).then(|| self.share(*at))
    }

    /// The lines of the ticks, for the `relative()` lane that contains them, with the line of the
    /// marked time on top.
    pub fn grid(&self) -> Canvas<()> {
        let axis = self.clone();
        canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let t = tokens(window, cx);
                let line = |share: f32, ink: Hsla| {
                    let x = bounds.left() + bounds.size.width * share;
                    fill(
                        Bounds::new(point(x, bounds.top()), size(px(1.0), bounds.size.height)),
                        ink,
                    )
                };
                for tick in axis.ticks(bounds.size.width).1 {
                    window.paint_quad(line(axis.share(tick), t.color("border")));
                }
                if let Some(share) = axis.marked() {
                    window.paint_quad(line(share, t.color("primary")));
                }
            },
        )
        .absolute()
        .inset_0()
    }

    /// The row of labels, with a height of 32. Each label is centered on its tick, and the word of
    /// the marked time is on a chip. A label too near an end or the mark does not show. A mark at
    /// an end keeps its chip inside the axis.
    pub fn labels(&self) -> Canvas<()> {
        let axis = self.clone();
        canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let t = tokens(window, cx);
                let width = bounds.size.width;
                let (step, ticks) = axis.ticks(width);
                let mark = axis.marked();
                for tick in ticks {
                    let share = axis.share(tick);
                    if share > 0.02 && share < 0.98 && mark.is_none_or(|mark| clear_of(share, mark, width)) {
                        let ink = t.color("muted-foreground");
                        let line = code_line(
                            &t,
                            axis.label(tick, step, locale(cx)),
                            TextRole::TwoXs,
                            None,
                            ink,
                            window,
                        );
                        let left = bounds.left() + width * share - line.width() / 2.0;
                        paint_line(&line, left, bounds.center().y, window, cx);
                    }
                }
                if let Some((mark, (_, word))) = mark.zip(axis.mark.as_ref()) {
                    let ink = t.color("primary-foreground");
                    let line = code_line(&t, word.to_uppercase(), TextRole::TwoXs, Some(600.0), ink, window);
                    let wide = line.width() + px(8.0);
                    let x = bounds.left() + width * mark;
                    let left = match pinned(mark) {
                        Some(true) => x - wide,
                        Some(false) => x,
                        None => x - wide / 2.0,
                    };
                    let chip = Bounds::new(point(left, bounds.center().y - px(8.0)), size(wide, px(16.0)));
                    window.paint_quad(fill(chip, t.color("primary")).corner_radii(t.radius("mini")));
                    paint_line(&line, left + px(4.0), bounds.center().y, window, cx);
                }
            },
        )
        .w_full()
        .h(px(32.0))
    }
}

/// Whether a mark stands at the axis's end, or its start.
fn pinned(mark: f32) -> Option<bool> {
    if mark > 0.97 {
        Some(true)
    } else if mark < 0.03 {
        Some(false)
    } else {
        None
    }
}

fn clear_of(share: f32, mark: f32, width: Pixels) -> bool {
    let apart = f32::from(width) * (share - mark);
    let same_side = pinned(mark).is_some_and(|end| end == (apart < 0.0));
    apart.abs() > if same_side { MARK_ROOM * 1.5 } else { MARK_ROOM }
}

/// One line in the code font, for text that is painted on a canvas. `weight` replaces the weight of
/// the role.
pub fn code_line(
    t: &Tokens,
    text: impl Into<SharedString>,
    role: TextRole,
    weight: Option<f32>,
    ink: Hsla,
    window: &Window,
) -> ShapedLine {
    let (text, spec) = (one_line(&text.into()), t.role(role));
    let mut style = window.text_style();
    style.font_family = t.mono(weight.unwrap_or(spec.weight));
    style.color = ink;
    let run = style.to_run(text.len());
    window
        .text_system()
        .shape_line(text, px(spec.size * t.mono_scale(spec.size)), &[run], None)
}

/// Paints a line that starts at `left` and is centered on `middle`.
pub fn paint_line(line: &ShapedLine, left: Pixels, middle: Pixels, window: &mut Window, cx: &mut App) {
    let height = line.ascent + line.descent;
    let origin = point(left, middle - height / 2.0);
    line.paint(origin, height, TextAlign::Left, None, window, cx).ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_name_the_day_at_midnight_and_the_time_between() {
        let axis = TimeAxis::new(0, DAY);
        assert_eq!(axis.label(0, HOUR, "en-US"), "Jan 1");
        assert_eq!(axis.label(14 * HOUR, HOUR, "en-US"), "14:00");
        assert_eq!(axis.label(14 * HOUR, DAY, "en-US"), "Jan 1");
        let ahead = axis.zone(Zone::fixed("CET", 60));
        assert_eq!(ahead.label(23 * HOUR, HOUR, "en-US"), "Jan 2");
    }

    #[test]
    fn a_days_ticks_land_on_the_zones_midnight_across_a_change_of_its_offset() {
        // an hour ahead of UTC until the third day, two after
        let zone = Zone::with_rules("Test/Shift", |at| if at < 2 * DAY { HOUR } else { 2 * HOUR });
        let axis = TimeAxis::new(0, 5 * DAY).zone(zone);
        let (step, ticks) = axis.ticks(px(150.0));
        assert!(step >= DAY);
        for tick in ticks {
            assert_eq!((tick + axis.zone.offset_at(tick)).rem_euclid(DAY), 0);
        }
        assert_eq!(axis.label(2 * DAY - HOUR, HOUR, "en-US"), "Jan 3");
    }

    #[test]
    fn six_hours_over_six_hundred_take_hourly_ticks() {
        let (step, ticks) = TimeAxis::new(0, 6 * HOUR).ticks(px(600.0));
        assert_eq!((step, ticks.len()), (HOUR, 7));
    }

    #[test]
    fn years_take_no_more_ticks_than_fit() {
        for years in [2, 40, 9_000] {
            let ticks = TimeAxis::new(0, years * 365 * DAY).ticks(px(640.0)).1;
            assert!((4..=11).contains(&ticks.len()), "{} over {years} years", ticks.len());
        }
    }

    #[test]
    fn a_year_takes_no_more_ticks_than_fit() {
        let (step, ticks) = TimeAxis::new(0, 365 * DAY).ticks(px(200.0));
        assert_eq!(step, 126 * DAY);
        assert!(ticks.len() <= 4);
    }

    #[test]
    fn a_label_keeps_off_the_mark() {
        assert!(!clear_of(0.5, 0.53, px(600.0)));
        assert!(clear_of(0.4, 0.53, px(600.0)));
        // a chip pinned inside the end reaches further back
        assert!(!clear_of(0.91, 1.0, px(600.0)));
    }
}
