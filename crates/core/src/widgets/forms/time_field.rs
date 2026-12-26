//! Time field (sokkel-design `parts/time-field`): a time of day that the user types on a 24 or a 12-hour clock, or
//! chooses from a list.

use std::rc::Rc;

use gpui::{App, ElementId, FocusHandle, KeyDownEvent, Role, SharedString, Window, point, prelude::*, px};

use super::hold_open;
use crate::dates::{fit_seconds, format_time, read_time_in, time_before, times_of_day};
use crate::widgets::values::Change;
use crate::{
    Field, Fielded, Issue, PaintExt, TextExt, TextRole, TimeFormat, Typed, TypedField, Weight, col, icons, phrase,
    popover_state, popup_surface, probe, ring, row, scroll_area, scroll_state, tokens, word,
};

#[derive(IntoElement)]
pub struct TimeField {
    inner: TypedField<SharedString>,
    placeholder: Option<SharedString>,
    twelve: bool,
    seconds: bool,
    step: u32,
    open: Option<bool>,
    default_open: bool,
    open_change: Option<Change<bool>>,
}

impl TimeField {
    /// The value is a time on the wall clock, `HH:mm`, or `HH:mm:ss` with seconds.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        let before = |a: &SharedString, b: &SharedString| time_before(a, b);
        Self {
            inner: TypedField::new(id, label, "timeField", |_| None, |time| time.to_string(), before).clear(),
            placeholder: None,
            twelve: false,
            seconds: false,
            step: 30,
            open: None,
            default_open: false,
            open_change: None,
        }
    }

    /// Shows the time on the 12-hour clock.
    pub fn twelve_hour(mut self) -> Self {
        self.twelve = true;
        self
    }

    pub fn seconds(mut self) -> Self {
        self.seconds = true;
        self
    }

    /// The minutes between the times in the list. The default is 30.
    pub fn step(mut self, minutes: u32) -> Self {
        self.step = minutes;
        self
    }

    /// The name of the time zone after the time. These are only words, and have no effect on the value.
    pub fn zone(mut self, name: impl Into<SharedString>) -> Self {
        self.inner.suffix = Some(name.into());
        self
    }

    /// The text in the empty field, in place of the format of the clock, such as `hh:mm`.
    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.placeholder = Some(words.into());
        self
    }

    /// Whether the list is open, when the app controls it. Use it together with [`TimeField::on_open_change`].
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

impl Fielded for TimeField {
    fn field_mut(&mut self) -> &mut Field {
        self.inner.field_mut()
    }
}

impl Typed for TimeField {
    type Value = SharedString;

    fn typed_mut(&mut self) -> &mut TypedField<SharedString> {
        &mut self.inner
    }
}

impl RenderOnce for TimeField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let format = clock_format(self.twelve, self.seconds, cx);
        let mut inner = self.inner;
        let (min, max, step) = (inner.min.clone(), inner.max.clone(), self.step);
        let seconds = self.seconds;
        let picker = popover_state((inner.field.id.clone(), "picker"), window, cx);
        hold_open(&picker, &inner.field.id, self.open, self.open_change, window, cx);
        inner.held = Some(picker);
        inner.read = {
            let format = format.clone();
            Rc::new(move |text| read_time_in(text, &format).map(Into::into))
        };
        inner.write = {
            let format = format.clone();
            Rc::new(move |time| format_time(time, &format))
        };
        let placeholder = self.placeholder.unwrap_or_else(|| match (self.twelve, seconds) {
            (true, _) => format!("h:mm {}", format.periods[0]).into(),
            (false, true) => "hh:mm:ss".into(),
            (false, false) => "hh:mm".into(),
        });
        let sample = format_time(if seconds { "14:30:00" } else { "14:30" }, &format);
        Typed::placeholder(inner, placeholder)
            .unreadable(move |_, cx| {
                let example = phrase(cx, "timeField.example", &[("sample", sample.as_str().into())]);
                Issue::critical(word(cx, "timeField.unreadable")).detail(example)
            })
            .picker(
                word(cx, "timeField.pick"),
                icons::CLOCK.size(px(14.0)),
                self.default_open,
                move |entry, handle, _, window, cx| {
                    let t = tokens(window, cx);
                    let chosen = entry.read(cx).value().cloned();
                    let within = |time: &String| {
                        min.as_ref().is_none_or(|min| !time_before(time, min))
                            && max.as_ref().is_none_or(|max| !time_before(max, time))
                    };
                    let focus = handle.focus_handle(cx);
                    let (entry, handle) = (entry.clone(), handle.clone());
                    popup_surface(&t).w(px(128.0)).child(TimeList {
                        times: times_of_day(step).into_iter().filter(within).collect(),
                        chosen,
                        format: TimeFormat {
                            seconds: false,
                            ..format
                        },
                        focus,
                        fill: false,
                        pick: Rc::new(move |time, window, cx| {
                            handle.hide(window, cx);
                            let time = fit_seconds(time, seconds).into();
                            entry.update(cx, |entry, cx| entry.set(Some(time), window, cx));
                        }),
                    })
                },
            )
    }
}

/// A clock with the catalog's words for the halves of a day.
pub(crate) fn clock_format(twelve: bool, seconds: bool, cx: &App) -> TimeFormat {
    TimeFormat {
        twelve,
        seconds,
        periods: [0, 1].map(|half| word(cx, &format!("timeField.periods.{half}")).to_string()),
    }
}

const ROW: f32 = 32.0;
const GAP: f32 = 2.0;
const PAD: f32 = 6.0;
const TALL: f32 = 256.0;

/// The times to pick from, each `HH:mm`, in a time field's popup and a table cell's.
#[derive(IntoElement)]
pub(crate) struct TimeList {
    pub times: Vec<String>,
    pub chosen: Option<SharedString>,
    pub format: TimeFormat,
    pub focus: FocusHandle,
    /// As tall as its place, not as its times up to a height.
    pub fill: bool,
    pub pick: Rc<dyn Fn(&str, &mut Window, &mut App)>,
}

impl RenderOnce for TimeList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str| t.paint(&format!("time-field.base.{state}.time"));
        let scroll = scroll_state("times", window, cx);
        let chosen = self.chosen.as_deref().map(|time| time.get(..5).unwrap_or(time));
        // it opens on the chosen time, or the first after it
        let start = chosen
            .and_then(|chosen| self.times.iter().position(|time| time.as_str() >= chosen))
            .unwrap_or(0);
        let at = window.use_keyed_state("at", cx, |_, _| {
            let top = PAD + (ROW + GAP) * start as f32;
            scroll.set_offset(point(px(0.0), px(-(top - (TALL - ROW) / 2.0).max(0.0))));
            start
        });
        let last = self.times.len().saturating_sub(1);
        let times = Rc::new(self.times);
        let keys = {
            let (at, times, pick, scroll) = (at.clone(), times.clone(), self.pick.clone(), scroll.clone());
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                let now = *at.read(cx);
                let to = match event.keystroke.key.as_str() {
                    "down" => (now + 1).min(last),
                    "up" => now.saturating_sub(1),
                    "home" => 0,
                    "end" => last,
                    "enter" | "space" => {
                        cx.stop_propagation();
                        if let Some(time) = times.get(now) {
                            pick(time, window, cx);
                        }
                        return;
                    }
                    _ => return,
                };
                cx.stop_propagation();
                scroll.scroll_to_item(to);
                at.update(cx, |at, cx| {
                    *at = to;
                    cx.notify();
                });
            }
        };
        let ringed = window.last_input_was_keyboard().then(|| *at.read(cx));
        let radius = t.length("radius-md");
        let outline = paint("timeFocus").ring_outline();
        let hover = paint("hover");
        let rows: Vec<_> = times
            .iter()
            .enumerate()
            .map(|(i, time)| {
                let on = chosen == Some(time.as_str());
                let name = SharedString::from(format_time(time, &self.format));
                let (pick, time) = (self.pick.clone(), time.clone());
                row()
                    .id(("time", i))
                    .role(Role::ListBoxOption)
                    .aria_label(name.clone())
                    .aria_selected(on)
                    .relative()
                    .flex_none()
                    .h(px(ROW))
                    .px(px(8.0))
                    .rounded(radius)
                    .cursor_pointer()
                    .text_role(&t, TextRole::Sm)
                    .tabular()
                    .hover(|r| r.paint(hover))
                    .when(on, |r| r.weight(&t, Weight::Medium).paint(paint("chosen")))
                    .on_click(move |_, window, cx| pick(&time, window, cx))
                    .child(name.clone())
                    .when_some(outline.filter(|_| ringed == Some(i)), |r, outline| {
                        r.child(ring(outline, radius, px(0.0)))
                    })
                    .child(probe(name))
            })
            .collect();
        col()
            .id("list")
            .role(Role::ListBox)
            .min_h_0()
            .track_focus(&self.focus)
            .on_key_down(keys)
            .when(self.fill, |list| list.size_full())
            .child(
                scroll_area("times", window, cx, |area| area.p(px(PAD)).gap(px(GAP)).children(rows))
                    .map(|area| if self.fill { area.flex_1() } else { area.max_h(px(TALL)) }),
            )
    }
}
