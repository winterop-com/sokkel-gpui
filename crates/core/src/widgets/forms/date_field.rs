//! Date field (sokkel-design `parts/date-field`): a day that the user types in one format, or chooses in a calendar.

use std::rc::Rc;

use gpui::{App, ElementId, SharedString, Window, prelude::*, px};

use super::{DayPicker, WeekStart, hold_open};
use crate::dates::{ISO_DATE, Zone, day_of_instant, format_date, instant_of_day, read_date};
use crate::widgets::values::Change;
use crate::{Day, Field, Fielded, Issue, Typed, TypedField, icons, phrase, popover_state, popup_surface, tokens, word};

#[derive(IntoElement)]
pub struct DateField {
    inner: TypedField<Day>,
    format: SharedString,
    today: Option<Day>,
    week_start: WeekStart,
    open: Option<bool>,
    default_open: bool,
    open_change: Option<Change<bool>>,
}

impl DateField {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        let read = |text: &str| read_date(text, ISO_DATE);
        let write = |day: &Day| day.to_string();
        Self {
            inner: TypedField::new(id, label, "dateField", read, write, |a, b| a < b)
                .placeholder(ISO_DATE.to_lowercase())
                .clear(),
            format: ISO_DATE.into(),
            today: None,
            week_start: WeekStart::default(),
            open: None,
            default_open: false,
            open_change: None,
        }
    }

    /// The format to read and write the day: `DD.MM.YYYY`, `MM/DD/YYYY`. The default is `YYYY-MM-DD`.
    pub fn format(mut self, format: impl Into<SharedString>) -> Self {
        self.format = format.into();
        self.inner = self.inner.placeholder(self.format.to_lowercase());
        self
    }

    /// The value as the first moment of a day in `zone`, an ISO 8601 instant, in place of a day.
    pub fn instant(
        self,
        zone: Zone,
        value: Option<&str>,
        change: impl Fn(&Option<SharedString>, &mut Window, &mut App) + 'static,
    ) -> Self {
        let day = value.and_then(|instant| day_of_instant(instant, &zone));
        self.value(day).on_change(move |day, window, cx| {
            let instant = day.map(|day| instant_of_day(day, &zone).into());
            change(&instant, window, cx);
        })
    }

    /// The day with the mark for today. The default is the day of the clock.
    pub fn today(mut self, today: Day) -> Self {
        self.today = Some(today);
        self
    }

    pub fn week_start(mut self, week_start: WeekStart) -> Self {
        self.week_start = week_start;
        self
    }

    /// Whether the calendar is open, when the app controls it. Use it together with [`DateField::on_open_change`].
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

impl Fielded for DateField {
    fn field_mut(&mut self) -> &mut Field {
        self.inner.field_mut()
    }
}

impl Typed for DateField {
    type Value = Day;

    fn typed_mut(&mut self) -> &mut TypedField<Day> {
        &mut self.inner
    }
}

impl RenderOnce for DateField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut inner = self.inner;
        let format = self.format;
        let today = self.today.unwrap_or_else(|| crate::today(cx));
        let (min, max, week_start) = (inner.min, inner.max, self.week_start);
        let picker = popover_state((inner.field.id.clone(), "picker"), window, cx);
        hold_open(&picker, &inner.field.id, self.open, self.open_change, window, cx);
        inner.held = Some(picker);
        inner.read = {
            let format = format.clone();
            Rc::new(move |text| read_date(text, &format))
        };
        inner.write = {
            let format = format.clone();
            Rc::new(move |day| format_date(*day, &format))
        };
        inner
            .unreadable(move |_, cx| {
                let sample = format_date(min.unwrap_or(today), &format);
                Issue::critical(word(cx, "dateField.unreadable")).detail(phrase(
                    cx,
                    "dateField.example",
                    &[("sample", sample.into())],
                ))
            })
            .picker(
                word(cx, "dateField.pick"),
                icons::CALENDAR.size(px(14.0)),
                self.default_open,
                move |entry, handle, _, window, cx| {
                    let t = tokens(window, cx);
                    let chosen = entry.read(cx).value().copied();
                    let (entry, handle) = (entry.clone(), handle.clone());
                    let days = DayPicker::new("days", today, move |day, window, cx| {
                        handle.hide(window, cx);
                        entry.update(cx, |entry, cx| entry.set(Some(*day), window, cx));
                    });
                    popup_surface(&t).child(days.chosen(chosen).min(min).max(max).week_start(week_start).autofocus())
                },
            )
    }
}
