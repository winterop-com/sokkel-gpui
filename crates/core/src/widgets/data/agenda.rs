//! Agenda (sokkel-design `parts/agenda`): the events of several days as one list. Each day has a head that stays in
//! view.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{AnyElement, App, Div, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::calendar::{Opening, Shown, event_name, opens};
use super::sticky::sticky;
use super::{KindColor, press};
use crate::dates::{clock_time, on_clock};
use crate::{
    Align, Day, Outline, PaintExt, Place, Side, TextExt, TextRole, Tokens, Weight, Zone, col, focus, focus_outline,
    phrase, ring, row, tokens, word,
};

const TIMES: f32 = 48.0;

/// An event on a calendar. Its times are in milliseconds since the epoch.
#[derive(Clone, Debug)]
pub struct CalendarEvent {
    pub id: SharedString,
    pub title: SharedString,
    pub start: i64,
    pub end: i64,
    pub detail: Option<SharedString>,
    pub color: KindColor,
    /// The event lasts full days, from the day of its start to the day of its end.
    pub all_day: bool,
    /// Shows the event muted and with a line through it, as for an event that the user declined.
    pub muted: bool,
}

impl CalendarEvent {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>, start: i64, end: i64) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            start,
            end,
            detail: None,
            color: KindColor::Blue,
            all_day: false,
            muted: false,
        }
    }

    pub fn detail(mut self, words: impl Into<SharedString>) -> Self {
        self.detail = Some(words.into());
        self
    }

    /// The color of the event's calendar.
    pub fn color(mut self, color: KindColor) -> Self {
        self.color = color;
        self
    }

    pub fn all_day(mut self) -> Self {
        self.all_day = true;
        self
    }

    pub fn muted(mut self) -> Self {
        self.muted = true;
        self
    }
}

/// The events of `day`. Those that last the full day are first, and then the others in the order of their start.
pub fn events_on<'a>(events: &'a [CalendarEvent], day: Day, zone: &Zone) -> Vec<&'a CalendarEvent> {
    let falls = |event: &&CalendarEvent| {
        let (first, _) = on_clock(event.start, zone);
        let (last, minutes) = on_clock(event.end, zone);
        // one that ends at midnight is not on the day that begins there
        let over = !event.all_day && minutes == 0 && event.end > event.start && last == day;
        first <= day && last >= day && !over
    };
    let mut on: Vec<_> = events.iter().filter(falls).collect();
    on.sort_by_key(|event| (!event.all_day, event.start));
    on
}

#[derive(IntoElement)]
pub struct Agenda {
    id: ElementId,
    days: Vec<Day>,
    events: Rc<Vec<CalendarEvent>>,
    now: Option<i64>,
    zone: Option<Zone>,
    empty_days: bool,
    opening: Opening,
}

impl Agenda {
    /// The days in the list, in order. The app scrolls the list.
    pub fn new(
        id: impl Into<ElementId>,
        days: impl IntoIterator<Item = Day>,
        events: impl Into<Rc<Vec<CalendarEvent>>>,
    ) -> Self {
        Self {
            id: id.into(),
            days: days.into_iter().collect(),
            events: events.into(),
            now: None,
            zone: None,
            empty_days: false,
            opening: Opening::default(),
        }
    }

    /// Shows the words Today and Tomorrow, and draws a line at the current time.
    pub fn now(mut self, now: impl Into<Option<i64>>) -> Self {
        self.now = now.into();
        self
    }

    /// The time zone for the days and times. The default is the app's zone.
    pub fn zone(mut self, zone: Zone) -> Self {
        self.zone = Some(zone);
        self
    }

    /// Also lists the days without events.
    pub fn show_empty_days(mut self) -> Self {
        self.empty_days = true;
        self
    }

    opens!();
}

impl RenderOnce for Agenda {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("agenda.base.{state}.{piece}"));
        let list = DayList {
            id: self.id.clone(),
            zone: self.zone.unwrap_or_else(|| crate::zone(cx)),
            opening: self.opening,
        };
        let zone = &list.zone;
        let listed: Vec<(Day, Vec<&CalendarEvent>)> = self
            .days
            .iter()
            .map(|day| (*day, events_on(&self.events, *day, zone)))
            .filter(|(_, on)| self.empty_days || !on.is_empty())
            .collect();
        let empty = |words: SharedString, tall: f32| {
            div()
                .px(px(12.0))
                .py(px(tall))
                .text_center()
                .text_role(&t, TextRole::Body)
                .paint(paint("rest", "empty"))
                .child(words)
        };
        if listed.is_empty() {
            return div().id(self.id).w_full().child(empty(word(cx, "agenda.empty"), 32.0));
        }
        let today = self.now.map(|now| on_clock(now, zone).0);
        let (mut sections, mut seen) = (Vec::new(), HashSet::new());
        for (day, on) in listed {
            let is_today = today == Some(day);
            let beside = if is_today {
                Some(word(cx, "agenda.today"))
            } else if today.map(|today| today.plus(1)) == Some(day) {
                Some(word(cx, "agenda.tomorrow"))
            } else {
                None
            };
            let date = phrase(cx, "agenda.day", &[("date", day.into())]);
            let name = match &beside {
                Some(beside) => SharedString::from(format!("{date}, {beside}")),
                None => date.clone(),
            };
            let look = paint(if is_today { "today" } else { "rest" }, "head");
            let drop = t.role(TextRole::Action).baseline() - t.role(TextRole::Help).baseline();
            let head = row()
                .id("head")
                .role(Role::Heading)
                .aria_level(3)
                .aria_label(name.clone())
                .occlude()
                .items_start()
                .gap(px(8.0))
                .px(px(12.0))
                .py(px(8.0))
                .border_b_1()
                .when_some(look.rule, |el, rule| el.border_color(rule))
                .when_some(look.ground, |el, ground| el.bg(ground))
                .child(
                    div()
                        .flex_none()
                        .text_role(&t, TextRole::Action)
                        .when_some(look.ink, |el, ink| el.text_color(ink))
                        .child(date),
                )
                .children(beside.map(|words| {
                    div()
                        .mt(drop)
                        .text_role(&t, TextRole::Help)
                        .paint(paint("rest", "empty"))
                        .child(words)
                }));
            let body = if on.is_empty() {
                empty(word(cx, "calendar.empty"), 12.0).into_any_element()
            } else {
                list.rows(day, &on, self.now.filter(|_| is_today), &mut seen, &t, window, cx)
                    .into_any_element()
            };
            let height = t.role(TextRole::Action).line_height + 17.0;
            sections.push(
                col()
                    .id(("day", day.0 as usize))
                    .role(Role::Region)
                    .aria_label(name)
                    .relative()
                    .flex_none()
                    .min_w_0()
                    .child(div().flex_none().h(px(height)))
                    .child(body)
                    .child(sticky(head)),
            );
        }
        div()
            .id(self.id)
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .children(sections)
    }
}

/// One day on a phone (sokkel-ui's `DayAgenda`): its events as a list, with a line at the current time.
#[derive(IntoElement)]
pub struct DayAgenda {
    id: ElementId,
    day: Day,
    events: Rc<Vec<CalendarEvent>>,
    now: Option<i64>,
    zone: Option<Zone>,
    opening: Opening,
}

impl DayAgenda {
    /// The app scrolls the list.
    pub fn new(id: impl Into<ElementId>, day: Day, events: impl Into<Rc<Vec<CalendarEvent>>>) -> Self {
        Self {
            id: id.into(),
            day,
            events: events.into(),
            now: None,
            zone: None,
            opening: Opening::default(),
        }
    }

    /// Draws a line at the current time, if it is on this day.
    pub fn now(mut self, now: impl Into<Option<i64>>) -> Self {
        self.now = now.into();
        self
    }

    /// The time zone for the day and the times. The default is the app's zone.
    pub fn zone(mut self, zone: Zone) -> Self {
        self.zone = Some(zone);
        self
    }

    opens!();
}

impl RenderOnce for DayAgenda {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let list = DayList {
            id: self.id.clone(),
            zone: self.zone.unwrap_or_else(|| crate::zone(cx)),
            opening: self.opening,
        };
        let on = events_on(&self.events, self.day, &list.zone);
        let now = self.now.filter(|now| list.zone.day_at(*now) == self.day);
        let body = if on.is_empty() {
            let look = t.paint("agenda.base.rest.empty");
            div()
                .px(px(12.0))
                .py(px(32.0))
                .text_center()
                .text_role(&t, TextRole::Body)
                .paint(look)
                .child(word(cx, "calendar.empty"))
        } else {
            list.rows(self.day, &on, now, &mut HashSet::new(), &t, window, cx)
        };
        div().id(self.id).w_full().min_w_0().child(body)
    }
}

/// The rows of a day, as both lists draw them.
struct DayList {
    id: ElementId,
    zone: Zone,
    opening: Opening,
}

impl DayList {
    /// `now` on today alone.
    #[allow(clippy::too_many_arguments)]
    fn rows(
        &self,
        day: Day,
        on: &[&CalendarEvent],
        now: Option<i64>,
        seen: &mut HashSet<SharedString>,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let mut line = now.map(|now| self.now_line(now, t, cx));
        let mut rows = Vec::new();
        for event in on {
            if now.is_some_and(|now| !event.all_day && event.start > now) {
                rows.extend(line.take());
            }
            let first = seen.insert(event.id.clone());
            rows.push(self.event(day, event, first, t, window, cx));
        }
        rows.extend(line);
        col().min_w_0().py(px(4.0)).children(rows)
    }

    fn now_line(&self, now: i64, t: &Tokens, cx: &App) -> AnyElement {
        let mark = t.color("critical");
        row()
            .id("now")
            .role(Role::ListItem)
            .aria_label(word(cx, "calendar.now"))
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(4.0))
            .child(
                div()
                    .flex_none()
                    .w(px(TIMES))
                    .text_role(t, TextRole::Help)
                    .weight(t, Weight::Medium)
                    .tabular()
                    .text_color(t.color("critical-ink"))
                    .child(clock_time(now, &self.zone)),
            )
            .child(
                div().relative().flex_1().h(px(2.0)).bg(mark).child(
                    div()
                        .absolute()
                        .top(px(-3.0))
                        .left(px(-4.0))
                        .size(px(8.0))
                        .rounded_full()
                        .bg(mark),
                ),
            )
            .into_any_element()
    }

    /// `first` for the first day it is listed on.
    fn event(
        &self,
        day: Day,
        event: &CalendarEvent,
        first: bool,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let id = ElementId::from((ElementId::from((self.id.clone(), event.id.clone())), day.0.to_string()));
        let muted = t.color("muted-foreground");
        let (start, end) = (clock_time(event.start, &self.zone), clock_time(event.end, &self.zone));
        let times = if event.all_day {
            vec![div().child(word(cx, "calendar.allDay"))]
        } else {
            vec![div().text_color(t.color("foreground")).child(start), div().child(end)]
        };
        let line = row()
            .relative()
            .items_stretch()
            .w_full()
            .min_h(t.length("spacing-finger"))
            .gap(px(12.0))
            .px(px(12.0))
            .py(px(8.0))
            .when(event.muted, |el| el.opacity(0.6))
            .child(
                col()
                    .flex_none()
                    .w(px(TIMES))
                    .text_role(t, TextRole::Help)
                    .tabular()
                    .text_color(muted)
                    .children(times),
            )
            .child(
                div()
                    .flex_none()
                    .mt(px(2.0))
                    .w(px(4.0))
                    .rounded_full()
                    .bg(event.color.fill(t)),
            )
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_role(t, TextRole::Action)
                            .when(event.muted, |el| el.line_through())
                            .child(event.title.clone()),
                    )
                    .children(event.detail.clone().map(|words| {
                        div()
                            .truncate()
                            .text_role(t, TextRole::Help)
                            .text_color(muted)
                            .child(words)
                    })),
            );
        let name = event_name(event, &self.zone, cx);
        if !self.opening.answers() {
            return line.id(id).role(Role::ListItem).aria_label(name).into_any_element();
        }
        let own = focus(id.clone(), window, cx);
        let (wash, open_wash) = (t.color("hover"), t.color("secondary"));
        // the rows touch the list's edges, so the ring stands inside them
        let outline = Outline {
            offset: -t.length("focus-ring-offset"),
            ..focus_outline(t)
        };
        let visible = own.visible;
        let line = move |open: bool, click: super::Click| {
            press(line, id, Role::Button, name, &own, click)
                .aria_expanded(open)
                .when(open, |el| el.bg(open_wash))
                .when(!open, |el| el.hover(|el| el.bg(wash)))
                .when(visible, |el| el.child(ring(outline, px(4.0), px(0.0))))
        };
        let shown = Shown {
            part: &self.id,
            event,
            day,
            first,
            place: Place::new(Side::Bottom, Align::Start).gap(px(6.0)),
        };
        self.opening.draw(shown, line, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: i64 = 60_000;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;

    fn event(id: &'static str, start: i64, end: i64) -> CalendarEvent {
        CalendarEvent::new(id, id, start, end)
    }

    #[test]
    fn a_day_lists_whole_days_first_and_what_runs_into_it() {
        let events = [
            event("late", 20 * HOUR, 22 * HOUR),
            event("overnight", -2 * HOUR, 3 * HOUR),
            event("until-midnight", -2 * HOUR, 0),
            event("holiday", -DAY, 0).all_day(),
            event("next", DAY, DAY + HOUR),
        ];
        let ids: Vec<_> = events_on(&events, Day(0), &Zone::utc())
            .iter()
            .map(|event| event.id.clone())
            .collect();
        assert_eq!(ids, ["holiday", "overnight", "late"]);
    }

    #[test]
    fn days_are_the_zones() {
        let late = event("late", 23 * HOUR, 23 * HOUR + 30 * MINUTE);
        let ahead = Zone::fixed("ahead", 120);
        assert_eq!(events_on(std::slice::from_ref(&late), Day(1), &ahead).len(), 1);
        assert_eq!(clock_time(late.start, &ahead), "01:00");
    }
}
