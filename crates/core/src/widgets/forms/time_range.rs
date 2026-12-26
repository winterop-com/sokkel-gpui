//! Time range picker (sokkel-design `parts/time-range-picker`): the period of a dashboard. The user chooses a preset,
//! which applies immediately, or a period of days, which applies after Apply.

use std::rc::Rc;

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::clock_format;
use super::{DayPicker, TimeField};
use crate::dates::{format_time, medium_day, short_day};
use crate::widgets::values::Change;
use crate::{
    Align, Button, ControlSize, Day, Fielded, PaintExt, Place, Popover, RequiredMark, Side, TextExt, TextRole,
    TimeFormat, Typed, Weight, col, focus, icons, locale, phrase, popup_surface, probe, ring, row, spinner, tokens,
    word,
};

/// A day with a time of day, `HH:mm`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DayTime {
    pub day: Day,
    pub time: SharedString,
}

impl DayTime {
    pub fn new(day: Day, time: impl Into<SharedString>) -> Self {
        Self { day, time: time.into() }
    }
}

/// The period of a dashboard: a preset by its id, or a start and an end. For full days, the two ends are at midnight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimeRange {
    Preset(SharedString),
    Span { from: DayTime, to: DayTime },
}

impl TimeRange {
    pub fn preset(id: impl Into<SharedString>) -> Self {
        Self::Preset(id.into())
    }

    pub fn days(from: Day, to: Day) -> Self {
        Self::Span {
            from: DayTime::new(from, "00:00"),
            to: DayTime::new(to, "00:00"),
        }
    }
}

/// The name of a default preset, said by its message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Counted {
    Hours(usize),
    Days(usize),
}

/// A period with a name. It is relative and ends today, or it is absolute with days of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct RangePreset {
    id: SharedString,
    label: SharedString,
    days: Option<f64>,
    span: Option<(Day, Day)>,
    counted: Option<Counted>,
}

impl RangePreset {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            days: None,
            span: None,
            counted: None,
        }
    }

    /// The number of days that the preset goes back, with a fraction for hours. The preset is disabled if it goes past
    /// the limits.
    pub fn days(mut self, days: f64) -> Self {
        self.days = Some(days);
        self
    }

    pub fn between(mut self, from: Day, to: Day) -> Self {
        self.span = Some((from, to));
        self
    }

    /// The last hour, 24 hours, 7, 30 and 90 days.
    pub fn defaults() -> Vec<Self> {
        [
            ("1h", Counted::Hours(1), 1.0 / 24.0),
            ("24h", Counted::Hours(24), 1.0),
            ("7d", Counted::Days(7), 7.0),
            ("30d", Counted::Days(30), 30.0),
            ("90d", Counted::Days(90), 90.0),
        ]
        .into_iter()
        .map(|(id, counted, days)| Self {
            counted: Some(counted),
            ..Self::new(id, "").days(days)
        })
        .collect()
    }

    fn name(&self, cx: &App) -> SharedString {
        match self.counted {
            Some(Counted::Hours(n)) => phrase(cx, "timeRange.lastHours", &[("count", n.into())]),
            Some(Counted::Days(n)) => phrase(cx, "timeRange.lastDays", &[("count", n.into())]),
            None => self.label.clone(),
        }
    }

    fn count(&self) -> Option<f64> {
        match self.span {
            Some((from, to)) => Some(f64::from(to.0 - from.0 + 1)),
            None => self.days,
        }
    }

    /// The days of the preset, each counted as a full day. They are its own days, or the days that end on `today`, or
    /// on `max` if that is before today. The result is `None` while its days are not known.
    pub fn covers(&self, today: Day, max: Option<Day>) -> Option<(Day, Day)> {
        if self.span.is_some() {
            return self.span;
        }
        let end = max.map_or(today, |max| max.min(today));
        Some((end.plus(1 - self.days?.ceil().max(1.0) as i32), end))
    }
}

/// The days a range may cover: none before `min` or after `max`, and at most `max_days` of them,
/// the first and the last each counted whole.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Limits {
    min: Option<Day>,
    max: Option<Day>,
    max_days: Option<usize>,
}

impl Limits {
    fn fits(&self, from: Day, to: Day) -> bool {
        self.min.is_none_or(|min| from >= min)
            && self.max.is_none_or(|max| to <= max)
            && self.max_days.is_none_or(|most| i64::from(to.0 - from.0) < most as i64)
    }

    /// Whether a day is out of reach of `first`, picked alone.
    fn beyond(&self, first: Option<Day>, day: Day) -> bool {
        match (first, self.max_days) {
            (Some(first), Some(most)) if most >= 1 => (day.0 - first.0).unsigned_abs() as usize > most - 1,
            _ => false,
        }
    }

    /// The span after a press on `day`, as react-day-picker stretches one: the first press covers
    /// that day, the next stretches the span to its day, and one on an end starts over there.
    fn press(&self, span: Option<(Day, Day)>, day: Day) -> Option<(Day, Day)> {
        let next = match span {
            None => (day, day),
            Some((from, to)) if from == day && to == day => return None,
            Some((from, to)) if from == day || to == day => (day, day),
            Some((from, to)) if day < from => (day, to),
            Some((from, _)) => (from, day),
        };
        let fits = self
            .max_days
            .is_none_or(|most| i64::from(next.1.0 - next.0.0) < most as i64);
        Some(if fits { next } else { (day, day) })
    }
}

fn span_label(from: &DayTime, to: &DayTime, format: &TimeFormat, cx: &App) -> SharedString {
    let between =
        |from: String, to: String| phrase(cx, "timeRange.between", &[("from", from.into()), ("to", to.into())]);
    let time = |moment: &DayTime| format_time(&moment.time, format);
    if from.time == "00:00" && to.time == "00:00" {
        return between(short_day(from.day, locale(cx)), medium_day(to.day, locale(cx)));
    }
    if from.day == to.day {
        return format!(
            "{}, {}",
            medium_day(from.day, locale(cx)),
            between(time(from), time(to))
        )
        .into();
    }
    between(
        format!("{}, {}", short_day(from.day, locale(cx)), time(from)),
        format!("{}, {}", medium_day(to.day, locale(cx)), time(to)),
    )
}

/// The span being picked, kept while the popover is shut.
struct Draft {
    basis: TimeRange,
    span: Option<(Day, Day)>,
    /// Each end's time, none while its field is empty or holds one that does not read.
    times: [Option<SharedString>; 2],
}

impl Draft {
    fn of(value: &TimeRange) -> Self {
        let (span, times) = match value {
            TimeRange::Preset(_) => (None, [Some("00:00".into()), Some("23:59".into())]),
            TimeRange::Span { from, to } => (
                Some((from.day, to.day)),
                [Some(from.time.clone()), Some(to.time.clone())],
            ),
        };
        Self {
            basis: value.clone(),
            span,
            times,
        }
    }
}

#[derive(IntoElement)]
pub struct TimeRangePicker {
    id: ElementId,
    value: TimeRange,
    presets: Vec<RangePreset>,
    month: Option<Day>,
    loading: bool,
    today: Option<Day>,
    limits: Limits,
    times: bool,
    twelve: bool,
    open: Option<bool>,
    default_open: bool,
    open_change: Option<Change<bool>>,
    change: Option<Change<TimeRange>>,
}

impl TimeRangePicker {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            value: TimeRange::preset("24h"),
            presets: RangePreset::defaults(),
            month: None,
            loading: false,
            today: None,
            limits: Limits::default(),
            times: false,
            twelve: false,
            open: None,
            default_open: false,
            open_change: None,
            change: None,
        }
    }

    /// The period. The default is the last 24 hours.
    pub fn value(mut self, value: TimeRange) -> Self {
        self.value = value;
        self
    }

    pub fn presets(mut self, presets: impl IntoIterator<Item = RangePreset>) -> Self {
        self.presets = presets.into_iter().collect();
        self
    }

    /// The calendar is not available yet, so a spinner shows in its place.
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// The month that the calendar shows first.
    pub fn default_month(mut self, day: Day) -> Self {
        self.month = Some(day);
        self
    }

    /// The day with the mark for today, which is the end of the relative presets. The default is the day of the clock.
    pub fn today(mut self, today: Day) -> Self {
        self.today = Some(today);
        self
    }

    pub fn min(mut self, min: impl Into<Option<Day>>) -> Self {
        self.limits.min = min.into();
        self
    }

    pub fn max(mut self, max: impl Into<Option<Day>>) -> Self {
        self.limits.max = max.into();
        self
    }

    /// The maximum number of days in a period.
    pub fn max_days(mut self, days: impl Into<Option<usize>>) -> Self {
        self.limits.max_days = days.into();
        self
    }

    /// Lets the user type a time of day for the start and the end of a custom period, below the calendar.
    pub fn times(mut self) -> Self {
        self.times = true;
        self
    }

    /// Shows the times on the 12-hour clock.
    pub fn twelve_hour(mut self) -> Self {
        self.twelve = true;
        self
    }

    /// Whether the picker is open, when the app controls it. Use it together with [`TimeRangePicker::on_open_change`].
    pub fn open(mut self, open: impl Into<Option<bool>>) -> Self {
        self.open = open.into();
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    pub fn on_open_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.open_change = Some(Rc::new(change));
        self
    }

    pub fn on_change(mut self, change: impl Fn(&TimeRange, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for TimeRangePicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let draft = window.use_keyed_state((self.id.clone(), "draft"), cx, |_, _| Draft::of(&self.value));
        if draft.read(cx).basis != self.value {
            draft.update(cx, |draft, _| *draft = Draft::of(&self.value));
        }
        let label = match &self.value {
            TimeRange::Preset(id) => self
                .presets
                .iter()
                .find(|preset| preset.id == *id)
                .map_or(id.clone(), |preset| preset.name(cx)),
            TimeRange::Span { from, to } => span_label(from, to, &clock_format(self.twelve, false, cx), cx),
        };
        let today = self.today.unwrap_or_else(|| crate::today(cx));
        let (limits, month, value, presets) = (self.limits, self.month, self.value, self.presets);
        let (times, twelve, loading) = (self.times, self.twelve, self.loading);
        let change = self.change.unwrap_or_else(|| Rc::new(|_, _, _| {}));
        let button = ElementId::from((self.id.clone(), "trigger"));
        Popover::new(self.id)
            .place(Place::new(Side::Bottom, Align::End))
            .default_open(self.default_open)
            .when_some(self.open, |p, open| p.open(open))
            .when_some(self.open_change, |p, change| {
                p.on_open_change(move |open, window, cx| change(open, window, cx))
            })
            .trigger(move |handle, _, cx| {
                Button::new(button, label)
                    .outline()
                    .size(ControlSize::Sm)
                    .icon(icons::CALENDAR_RANGE)
                    .chevron()
                    .menu(handle.is_open(cx))
                    .on_click(handle.toggles())
            })
            .content(move |handle, room, window, cx| {
                let t = tokens(window, cx);
                let paint = |state: &str, piece: &str| t.paint(&format!("time-range-picker.base.{state}.{piece}"));
                let rule = paint("rest", "presets").rule.unwrap_or(t.color("border"));
                let radius = t.length("radius-md");
                let standing = match &value {
                    TimeRange::Preset(id) => presets.iter().position(|preset| preset.id == *id).unwrap_or(0),
                    TimeRange::Span { .. } => 0,
                };
                let settled = window.use_keyed_state("settled", cx, |_, _| false);
                let rows: Vec<_> = presets
                    .iter()
                    .enumerate()
                    .map(|(i, preset)| {
                        let focus = focus(("preset", i), window, cx);
                        if i == standing && !settled.read(cx) {
                            settled.update(cx, |settled, _| *settled = true);
                            window.focus(&focus.handle, cx);
                        }
                        let chosen = value == TimeRange::Preset(preset.id.clone());
                        let off = preset
                            .covers(today, limits.max)
                            .is_some_and(|(from, to)| !limits.fits(from, to));
                        let long = limits
                            .max_days
                            .filter(|most| off && preset.count().is_some_and(|days| days.ceil() > *most as f64));
                        let name = preset.name(cx);
                        let ringed = paint("focus", "preset").ring_outline().filter(|_| focus.visible);
                        let hover = paint("hover", "preset");
                        let (handle, change, id) = (handle.clone(), change.clone(), preset.id.clone());
                        row()
                            .id(("preset", i))
                            .role(Role::Button)
                            .aria_label(name.clone())
                            .aria_toggled(chosen.into())
                            .when_some(long, |p, most| {
                                p.aria_description(phrase(cx, "timeRange.longest", &[("count", most.into())]))
                            })
                            .track_focus(&focus.handle.tab_stop(true))
                            .relative()
                            .h(px(32.0))
                            .px(px(8.0))
                            .rounded(radius)
                            .text_role(&t, TextRole::Sm)
                            .when(chosen, |p| {
                                p.weight(&t, Weight::Medium).paint(paint("chosen", "preset"))
                            })
                            .when(off, |p| p.paint(paint("off", "preset")).cursor_not_allowed())
                            .when(!off, |p| {
                                p.cursor_pointer()
                                    .hover(|p| p.paint(hover))
                                    .on_click(move |_, window, cx| {
                                        handle.hide(window, cx);
                                        change(&TimeRange::Preset(id.clone()), window, cx);
                                    })
                            })
                            .child(name.clone())
                            .when_some(ringed, |p, outline| p.child(ring(outline, radius, px(0.0))))
                            .child(probe(name))
                    })
                    .collect();

                let (span, [start, end]) = {
                    let draft = draft.read(cx);
                    (draft.span, draft.times.clone())
                };
                let alone = span.filter(|(from, to)| from == to).map(|(from, _)| from);
                let picked = span.and_then(|(from, to)| {
                    Some(match times {
                        true => (DayTime::new(from, start.clone()?), DayTime::new(to, end.clone()?)),
                        false => (DayTime::new(from, "00:00"), DayTime::new(to, "00:00")),
                    })
                });
                let picked = picked.filter(|(from, to)| (!times || from < to) && limits.fits(from.day, to.day));
                let custom = (room.window.width >= px(640.0)).then(|| {
                    let heading = row()
                        .justify_between()
                        .gap(px(12.0))
                        .px(px(12.0))
                        .pt(px(10.0))
                        .text_role(&t, TextRole::Xs)
                        .paint(paint("rest", "heading"))
                        .child(div().weight(&t, Weight::Medium).child(word(cx, "timeRange.custom")))
                        .children(
                            limits
                                .max_days
                                .map(|most| phrase(cx, "timeRange.longest", &[("count", most.into())])),
                        );
                    let spans = draft.clone();
                    let spinner = loading.then(|| {
                        row()
                            .w(px(424.0))
                            .h(px(288.0))
                            .justify_center()
                            .text_color(t.color("muted-foreground"))
                            .child(spinner("spinner", px(16.0)))
                    });
                    let calendar = DayPicker::new("days", today, move |day, _, cx| {
                        spans.update(cx, |draft, cx| {
                            draft.span = limits.press(draft.span, *day);
                            cx.notify();
                        });
                    })
                    .span(span.map(|(from, to)| (from, Some(to))))
                    .month(month)
                    .min(limits.min)
                    .max(limits.max)
                    .closed(move |day| limits.beyond(alone, day));
                    let ends = times.then(|| {
                        let field = |place: usize, id: &'static str, value: Option<SharedString>| {
                            let draft = draft.clone();
                            let field = TimeField::new(id, word(cx, &format!("timeRange.{id}")))
                                .required(true)
                                .required_mark(RequiredMark::Star)
                                .value(value)
                                .on_change(move |time: &Option<SharedString>, _, cx| {
                                    draft.update(cx, |draft, cx| {
                                        draft.times[place] = time.clone();
                                        cx.notify();
                                    });
                                });
                            let field = if twelve { field.twelve_hour() } else { field };
                            div().flex_1().min_w_0().child(field)
                        };
                        row()
                            .items_start()
                            .gap(px(12.0))
                            .px(px(12.0))
                            .py(px(10.0))
                            .border_t_1()
                            .border_color(rule)
                            .child(field(0, "start", start))
                            .child(field(1, "end", end))
                    });
                    let handle = handle.clone();
                    let foot = row().justify_end().p(px(8.0)).border_t_1().border_color(rule).child(
                        Button::new("apply", word(cx, "timeRange.apply"))
                            .size(ControlSize::Sm)
                            .waiting(picked.is_none())
                            .on_click(move |_, window, cx| {
                                if let Some((from, to)) = picked.clone() {
                                    handle.hide(window, cx);
                                    change(&TimeRange::Span { from, to }, window, cx);
                                }
                            }),
                    );
                    col()
                        .child(heading)
                        .map(|el| match spinner {
                            Some(spinner) => el.child(spinner),
                            None => el.child(calendar),
                        })
                        .children(ends)
                        .child(foot)
                });
                popup_surface(&t)
                    .flex_row()
                    .items_stretch()
                    .child(
                        col()
                            .w(px(160.0))
                            .p(px(6.0))
                            .gap(px(2.0))
                            .when(custom.is_some(), |c| c.border_r_1().border_color(rule))
                            .children(rows),
                    )
                    .children(custom)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Day {
        Day::parse(text).unwrap()
    }

    #[test]
    fn a_relative_preset_ends_on_today_or_the_last_day_offered() {
        let today = day("2026-11-16");
        let week = RangePreset::new("7d", "Last 7 days").days(7.0);
        assert_eq!(week.covers(today, None), Some((day("2026-11-10"), today)));
        let max = day("2026-11-12");
        assert_eq!(week.covers(today, Some(max)), Some((day("2026-11-06"), max)));
        let hour = RangePreset::new("1h", "Last hour").days(1.0 / 24.0);
        assert_eq!(hour.covers(today, None), Some((today, today)));
        assert_eq!(RangePreset::new("x", "Since the release").covers(today, None), None);
    }

    #[test]
    fn a_span_keeps_to_the_limits() {
        let limits = Limits {
            min: Some(day("2026-11-01")),
            max: Some(day("2026-11-30")),
            max_days: Some(14),
        };
        assert!(limits.fits(day("2026-11-01"), day("2026-11-14")));
        assert!(!limits.fits(day("2026-11-01"), day("2026-11-15")));
        assert!(!limits.fits(day("2026-10-31"), day("2026-11-02")));
        assert!(!limits.fits(day("2026-11-29"), day("2026-12-01")));
        assert!(!limits.beyond(Some(day("2026-11-10")), day("2026-11-23")));
        assert!(limits.beyond(Some(day("2026-11-10")), day("2026-11-24")));
        assert!(!limits.beyond(None, day("2026-11-24")));
    }

    #[test]
    fn presses_stretch_a_span_and_start_it_over() {
        let free = Limits::default();
        let (a, b, c) = (day("2026-11-03"), day("2026-11-10"), day("2026-11-20"));
        assert_eq!(free.press(None, b), Some((b, b)));
        assert_eq!(free.press(Some((b, b)), c), Some((b, c)));
        assert_eq!(free.press(Some((b, b)), a), Some((a, b)));
        assert_eq!(free.press(Some((b, c)), a), Some((a, c)));
        assert_eq!(free.press(Some((a, c)), b), Some((a, b)));
        assert_eq!(free.press(Some((a, c)), c), Some((c, c)));
        assert_eq!(free.press(Some((b, b)), b), None);
        let short = Limits {
            max_days: Some(8),
            ..free
        };
        assert_eq!(short.press(Some((a, a)), b), Some((a, b)));
        assert_eq!(short.press(Some((a, a)), c), Some((c, c)));
    }
}
