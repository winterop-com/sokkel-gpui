//! Agenda (sokkel-design `parts/agenda`): several days' events as one list, each day under a head
//! that stays in view.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{AnyElement, App, Div, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::sticky::sticky;
use super::{KindColor, press};
use crate::dates::{clock_time, on_clock};
use crate::{
    Align, Day, Outline, PaintExt, Place, Popover, Side, TextExt, TextRole, Tokens, Weight, Zone, col, focus,
    focus_outline, phrase, popup_surface, ring, row, tokens, word,
};

const TIMES: f32 = 48.0;

/// Something on a calendar, its times in milliseconds since the epoch.
#[derive(Clone, Debug)]
pub struct CalendarEvent {
    pub id: SharedString,
    pub title: SharedString,
    pub start: i64,
    pub end: i64,
    pub detail: Option<SharedString>,
    pub color: KindColor,
    /// It lasts whole days, from the day of its start to the day of its end.
    pub all_day: bool,
    /// Struck through and quiet, as one declined.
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

    /// Its calendar's color.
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

/// The events of `day`: those that last it whole first, then the others by when they start.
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

type Detail = Rc<dyn Fn(&CalendarEvent, &mut Window, &mut App) -> AnyElement>;
type Select = Rc<dyn Fn(&CalendarEvent, &mut Window, &mut App)>;
type OpenChange = Rc<dyn Fn(&Option<SharedString>, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Agenda {
    id: ElementId,
    days: Vec<Day>,
    events: Rc<Vec<CalendarEvent>>,
    now: Option<i64>,
    zone: Option<Zone>,
    empty_days: bool,
    detail: Option<Detail>,
    open: Option<Option<SharedString>>,
    open_change: Option<OpenChange>,
    select: Option<Select>,
}

impl Agenda {
    /// The days it lists, in order. The app scrolls it.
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
            detail: None,
            open: None,
            open_change: None,
            select: None,
        }
    }

    /// Says Today and Tomorrow, and draws a line at the time.
    pub fn now(mut self, now: impl Into<Option<i64>>) -> Self {
        self.now = now.into();
        self
    }

    /// The zone its days and times are told in; the app's without one.
    pub fn zone(mut self, zone: Zone) -> Self {
        self.zone = Some(zone);
        self
    }

    /// Lists the days with nothing on them too.
    pub fn show_empty_days(mut self) -> Self {
        self.empty_days = true;
        self
    }

    /// What an event's popover holds; pressing an event opens it.
    pub fn detail<E: IntoElement>(
        mut self,
        detail: impl Fn(&CalendarEvent, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.detail = Some(Rc::new(move |event, window, cx| {
            detail(event, window, cx).into_any_element()
        }));
        self
    }

    /// The event whose details are open, held by the app; pair it with [`Self::on_open_change`].
    /// One listed on several days opens on the first of them.
    pub fn open(mut self, event: impl Into<Option<SharedString>>) -> Self {
        self.open = Some(event.into());
        self
    }

    pub fn on_open_change(mut self, change: impl Fn(&Option<SharedString>, &mut Window, &mut App) + 'static) -> Self {
        self.open_change = Some(Rc::new(change));
        self
    }

    /// Hears an event pressed.
    pub fn on_select(mut self, select: impl Fn(&CalendarEvent, &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }
}

impl RenderOnce for Agenda {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let paint = |state: &str, piece: &str| t.paint(&format!("agenda.base.{state}.{piece}"));
        let zone = self.clock_zone(cx);
        let listed: Vec<(Day, Vec<&CalendarEvent>)> = self
            .days
            .iter()
            .map(|day| (*day, events_on(&self.events, *day, &zone)))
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
        let today = self.now.map(|now| on_clock(now, &zone).0);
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
                self.day_list(day, &on, is_today, &mut seen, &t, window, cx)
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

impl Agenda {
    fn clock_zone(&self, cx: &App) -> Zone {
        self.zone.clone().unwrap_or_else(|| crate::zone(cx))
    }

    fn day_list(
        &self,
        day: Day,
        on: &[&CalendarEvent],
        today: bool,
        seen: &mut HashSet<SharedString>,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let now = self.now.filter(|_| today);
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
                    .child(clock_time(now, &self.clock_zone(cx))),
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
        let zone = self.clock_zone(cx);
        let (start, end) = (clock_time(event.start, &zone), clock_time(event.end, &zone));
        let times = if event.all_day {
            vec![div().child(word(cx, "calendar.allDay"))]
        } else {
            vec![
                div().text_color(t.color("foreground")).child(start.clone()),
                div().child(end.clone()),
            ]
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
        let when = if event.all_day {
            word(cx, "calendar.allDay")
        } else {
            format!("{start} {end}").into()
        };
        let name = [Some(when), Some(event.title.clone()), event.detail.clone()];
        let name = SharedString::from(name.into_iter().flatten().collect::<Vec<_>>().join(", "));
        if self.detail.is_none() && self.select.is_none() {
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
        let select = self.select.clone();
        let pressed = event.clone();
        let line = move |open: bool, click: super::Click| {
            press(line, id, Role::Button, name, &own, click)
                .aria_expanded(open)
                .when(open, |el| el.bg(open_wash))
                .when(!open, |el| el.hover(|el| el.bg(wash)))
                .when(visible, |el| el.child(ring(outline, px(4.0), px(0.0))))
        };
        let Some(detail) = self.detail.clone() else {
            return line(
                false,
                Rc::new(move |_, window, cx| {
                    if let Some(select) = &select {
                        select(&pressed, window, cx);
                    }
                }),
            )
            .into_any_element();
        };
        let key = ElementId::from((
            ElementId::from((self.id.clone(), "details")),
            format!("{}/{}", day.0, event.id),
        ));
        let shown = event.clone();
        let popover = Popover::new(key)
            .place(Place::new(Side::Bottom, Align::Start).gap(px(6.0)))
            .trigger(move |popover, _, cx| {
                let handle = popover.clone();
                let toggle = Rc::new(move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                    if let Some(select) = &select {
                        select(&pressed, window, cx);
                    }
                    handle.toggle(window, cx);
                });
                line(popover.is_open(cx), toggle)
            })
            .content(move |_, _, window, cx| {
                let t = tokens(window, cx);
                let inside = detail(&shown, window, cx);
                popup_surface(&t)
                    .flex()
                    .flex_col()
                    .w(px(320.0))
                    .p(px(14.0))
                    .gap(px(12.0))
                    .text_role(&t, TextRole::Body)
                    .child(inside)
            });
        let popover = match &self.open {
            Some(open) => popover.open(first && open.as_ref() == Some(&event.id)),
            None => popover,
        };
        match self.open_change.clone() {
            Some(change) => {
                let id = event.id.clone();
                popover
                    .on_open_change(move |open, window, cx| change(&open.then(|| id.clone()), window, cx))
                    .into_any_element()
            }
            None => popover.into_any_element(),
        }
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
