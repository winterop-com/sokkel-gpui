//! Date and time field (sokkel-ui `DateTimeField`). The user types both as one text, or chooses them in a calendar with
//! a list of times beside it.

use std::rc::Rc;

use gpui::{App, ElementId, SharedString, Window, div, prelude::*, px};

use super::{DayPicker, TimeList, WeekStart, clock_format, hold_open};
use crate::dates::{
    ISO_DATE, Zone, at_clock, fit_seconds, format_date_time, on_clock, read_date_time, time_before, times_of_day,
};
use crate::widgets::values::Change;
use crate::{
    Day, Field, Fielded, Issue, TimeFormat, Typed, TypedField, icons, phrase, popover_state, popup_surface, tokens,
    word,
};

/// The field for a day and a time. Its value is a time on the wall clock, `YYYY-MM-DDTHH:mm`, or `YYYY-MM-DDTHH:mm:ss`
/// with [`DateTimeField::seconds`]. With [`DateTimeField::instant`], the app keeps milliseconds since the epoch
/// instead.
#[derive(IntoElement)]
pub struct DateTimeField {
    inner: TypedField<SharedString>,
    placeholder: Option<SharedString>,
    format: SharedString,
    twelve: bool,
    seconds: bool,
    step: u32,
    today: Option<Day>,
    week_start: WeekStart,
    open: Option<bool>,
    default_open: bool,
    open_change: Option<Change<bool>>,
}

/// A moment on the wall clock of `zone`: `2026-11-09T02:00`, which is the value of a [`DateTimeField`].
pub fn wall_clock(at: i64, zone: &Zone) -> SharedString {
    let (day, minutes) = on_clock(at, zone);
    format!("{day}T{:02}:{:02}", minutes / 60, minutes % 60).into()
}

/// The moment for the wall clock text `2026-11-09T02:00` or `2026-11-09T02:00:30` in `zone`.
pub fn wall_instant(wall: &str, zone: &Zone) -> Option<i64> {
    let (day, clock) = parts(wall)?;
    let mut figures = clock.split(':').map(|part| part.parse::<i64>().ok());
    let (hour, minute) = (figures.next()??, figures.next()??);
    let seconds = figures.next().flatten().unwrap_or(0);
    Some(at_clock(day, hour * 60 + minute, zone) + seconds * 1000)
}

/// The day and the time of day.
fn parts(wall: &str) -> Option<(Day, &str)> {
    let (day, clock) = wall.split_once('T')?;
    Some((Day::parse(day)?, clock))
}

/// A moment with its seconds or without them, so that as text the earlier of two comes first.
fn fit(moment: &str, seconds: bool) -> SharedString {
    match moment.split_once('T') {
        Some((day, clock)) => format!("{day}T{}", fit_seconds(clock, seconds)).into(),
        None => moment.to_owned().into(),
    }
}

impl DateTimeField {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        let write = |moment: &SharedString| moment.to_string();
        Self {
            // every moment is as long as the next once drawn, so as text the earlier one comes first
            inner: TypedField::new(id, label, "dateTimeField", |_| None, write, |a, b| a < b).clear(),
            placeholder: None,
            format: ISO_DATE.into(),
            twelve: false,
            seconds: false,
            step: 30,
            today: None,
            week_start: WeekStart::default(),
            open: None,
            default_open: false,
            open_change: None,
        }
    }

    /// The format to read and write the day. The default is `YYYY-MM-DD`.
    pub fn format(mut self, format: impl Into<SharedString>) -> Self {
        self.format = format.into();
        self
    }

    /// Shows the time on the 12-hour clock.
    pub fn twelve_hour(mut self) -> Self {
        self.twelve = true;
        self
    }

    /// Adds seconds to the time.
    pub fn seconds(mut self) -> Self {
        self.seconds = true;
        self
    }

    /// The minutes between the times in the list. The default is 30.
    pub fn step(mut self, minutes: u32) -> Self {
        self.step = minutes;
        self
    }

    /// The name of the time zone after the value. These are only words, and have no effect on the value.
    pub fn zone(mut self, name: impl Into<SharedString>) -> Self {
        self.inner.suffix = Some(name.into());
        self
    }

    /// The value as milliseconds since the epoch. The field reads and writes it on the wall clock of `zone`.
    pub fn instant(
        self,
        zone: Zone,
        value: Option<i64>,
        change: impl Fn(&Option<i64>, &mut Window, &mut App) + 'static,
    ) -> Self {
        let wall = |at: i64| {
            let seconds = (at + zone.offset_at(at)).div_euclid(1000).rem_euclid(60);
            SharedString::from(format!("{}:{seconds:02}", wall_clock(at, &zone)))
        };
        self.value(value.map(wall)).on_change(move |wall, window, cx| {
            let at = wall.as_ref().and_then(|wall| wall_instant(wall, &zone));
            change(&at, window, cx);
        })
    }

    /// The text in the empty field, in place of the format for the value, such as `yyyy-mm-dd hh:mm`.
    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    /// The day with the mark for today. If the user chooses a time first, the value gets this day. The default is the
    /// day of the clock.
    pub fn today(mut self, today: Day) -> Self {
        self.today = Some(today);
        self
    }

    pub fn week_start(mut self, week_start: WeekStart) -> Self {
        self.week_start = week_start;
        self
    }

    /// Whether the picker is open, when the app controls it. Use it together with [`DateTimeField::on_open_change`].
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
}

impl Fielded for DateTimeField {
    fn field_mut(&mut self) -> &mut Field {
        self.inner.field_mut()
    }
}

impl Typed for DateTimeField {
    type Value = SharedString;

    fn typed_mut(&mut self) -> &mut TypedField<SharedString> {
        &mut self.inner
    }
}

/// `moment`, or the bound it passes.
fn within(moment: String, min: Option<&SharedString>, max: Option<&SharedString>) -> SharedString {
    match (min, max) {
        (Some(min), _) if moment.as_str() < min.as_str() => min.clone(),
        (_, Some(max)) if moment.as_str() > max.as_str() => max.clone(),
        _ => moment.into(),
    }
}

impl RenderOnce for DateTimeField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut inner = self.inner;
        let clock = TimeFormat {
            periods: [0, 1].map(|half| word(cx, &format!("dateTimeField.periods.{half}")).to_string()),
            ..clock_format(self.twelve, self.seconds, cx)
        };
        let format = self.format;
        let today = self.today.unwrap_or_else(|| crate::today(cx));
        let seconds = self.seconds;
        for moment in [&mut inner.value, &mut inner.min, &mut inner.max] {
            *moment = moment.as_ref().map(|moment| fit(moment, seconds));
        }
        let (min, max) = (inner.min.clone(), inner.max.clone());
        let (step, week_start) = (self.step, self.week_start);
        let picker = popover_state((inner.field.id.clone(), "picker"), window, cx);
        hold_open(&picker, &inner.field.id, self.open, self.open_change, window, cx);
        inner.held = Some(picker);
        inner.read = {
            let (format, clock) = (format.clone(), clock.clone());
            Rc::new(move |text| read_date_time(text, &format, &clock).map(Into::into))
        };
        let write = {
            let (format, clock) = (format.clone(), clock.clone());
            move |moment: &SharedString| format_date_time(moment, &format, &clock)
        };
        inner.write = Rc::new(write.clone());
        let placeholder = self.placeholder.unwrap_or_else(|| {
            let time = match self.twelve {
                true => format!("h:mm {}", clock.periods[0]),
                false => "hh:mm".to_owned(),
            };
            format!("{} {time}", format.to_lowercase()).into()
        });
        let sample = min.as_ref().and_then(|min| parts(min)).map_or(today, |(day, _)| day);
        let sample = write(&format!("{sample}T{}", fit_seconds("14:30", seconds)).into());
        Typed::placeholder(inner, placeholder)
            .unreadable(move |_, cx| {
                Issue::critical(word(cx, "dateTimeField.unreadable")).detail(phrase(
                    cx,
                    "dateTimeField.example",
                    &[("sample", sample.as_str().into())],
                ))
            })
            .picker(
                word(cx, "dateTimeField.pick"),
                icons::CALENDAR_CLOCK.size(px(14.0)),
                self.default_open,
                move |entry, handle, _, window, cx| {
                    let t = tokens(window, cx);
                    let value = entry.read(cx).value().cloned();
                    let (day, time) = match value.as_ref().and_then(|value| value.split_once('T')) {
                        Some((day, time)) => (Day::parse(day), Some(SharedString::from(time.to_owned()))),
                        None => (None, None),
                    };
                    let bound = |moment: &Option<SharedString>| {
                        let (day, clock) = parts(moment.as_ref()?)?;
                        Some((day, clock.to_owned()))
                    };
                    let (least, most) = (bound(&min), bound(&max));
                    let days = {
                        let (entry, time) = (entry.clone(), time.clone());
                        let (min, max) = (min.clone(), max.clone());
                        DayPicker::new("days", today, move |day, window, cx| {
                            let time = fit_seconds(time.as_deref().unwrap_or("00:00"), seconds);
                            let moment = within(format!("{day}T{time}"), min.as_ref(), max.as_ref());
                            entry.update(cx, |entry, cx| entry.set(Some(moment), window, cx));
                        })
                        .chosen(day)
                        .min(least.as_ref().map(|(day, _)| *day))
                        .max(most.as_ref().map(|(day, _)| *day))
                        .week_start(week_start)
                        .autofocus()
                    };
                    let on = day.unwrap_or(today);
                    let on_day =
                        |bound: Option<(Day, String)>| bound.filter(|(day, _)| *day == on).map(|(_, time)| time);
                    let (from, to) = (on_day(least), on_day(most));
                    let offered = |time: &String| {
                        from.as_ref().is_none_or(|from| !time_before(time, from))
                            && to.as_ref().is_none_or(|to| !time_before(to, time))
                    };
                    let focus = crate::focus(("times", entry.entity_id()), window, cx).handle;
                    let (entry, handle) = (entry.clone(), handle.clone());
                    let times = TimeList {
                        times: times_of_day(step).into_iter().filter(offered).collect(),
                        chosen: time,
                        format: TimeFormat {
                            seconds: false,
                            ..clock
                        },
                        focus: focus.tab_stop(true),
                        fill: true,
                        pick: Rc::new(move |time, window, cx| {
                            handle.hide(window, cx);
                            let moment = within(
                                format!("{on}T{}", fit_seconds(time, seconds)),
                                min.as_ref(),
                                max.as_ref(),
                            );
                            entry.update(cx, |entry, cx| entry.set(Some(moment), window, cx));
                        }),
                    };
                    let narrow = window.viewport_size().width < px(640.0);
                    // as tall as the calendar beside them
                    let times = div()
                        .relative()
                        .border_color(t.color("border"))
                        .child(div().absolute().inset_0().child(times));
                    popup_surface(&t)
                        .flex()
                        .map(|popup| if narrow { popup.flex_col() } else { popup.flex_row() })
                        .child(days)
                        .child(match narrow {
                            true => times.h(px(160.0)).border_t_1(),
                            false => times.w(px(112.0)).border_l_1(),
                        })
                },
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_goes_to_the_wall_clock_and_back() {
        let zone = Zone::fixed("Oslo", 60);
        let wall = wall_clock(1_794_992_400_000, &zone);
        assert_eq!(wall, "2026-11-18T10:00");
        assert_eq!(wall_instant(&wall, &zone), Some(1_794_992_400_000));
        assert_eq!(wall_instant("2026-11-18T10:00:30", &zone), Some(1_794_992_430_000));
        assert_eq!(wall_instant("2026-11-18", &zone), None);
    }

    #[test]
    fn a_moment_has_its_seconds_or_none() {
        assert_eq!(fit("2026-11-18T10:00", true), "2026-11-18T10:00:00");
        assert_eq!(fit("2026-11-18T10:00:30", true), "2026-11-18T10:00:30");
        assert_eq!(fit("2026-11-18T10:00:30", false), "2026-11-18T10:00");
    }

    #[test]
    fn a_moment_past_a_bound_is_the_bound() {
        let (min, max) = ("2026-11-18T10:00".into(), "2026-11-20T10:00".into());
        let within = |moment: &str| within(moment.to_owned(), Some(&min), Some(&max));
        assert_eq!(within("2026-11-18T00:00"), min);
        assert_eq!(within("2026-11-19T00:00"), "2026-11-19T00:00");
        assert_eq!(within("2026-11-21T00:00"), max);
    }
}
