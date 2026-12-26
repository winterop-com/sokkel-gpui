//! Days side by side with the hours from top to bottom (after sokkel-ui's `WeekGrid`). Events that overlap share the
//! width. Full-day events are in a strip at the top, and empty time makes a new event.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, Div, ElementId, FocusHandle, Hsla, MouseButton, Pixels, Point, Role, ScrollHandle,
    SharedString, Window, canvas, div, point, prelude::*, px, relative,
};

use super::change::{KeyView, column_at, landing, moved_by, moved_to, resized_by, snap};
use super::hand::{End, Hands, Hold, May, OnChange, OnCreate, Taken, copy, dashed, follow, put_back};
use super::layout::{DAY, layout_day, layout_spans, stretch_of};
use super::opening::{Opening, Shown, opens};
use super::{CalendarChange, CalendarSlot, PlacedEvent, WorkingHours};
use crate::dates::{at_clock, clock_time, on_clock};
use crate::parts::{home_focus, own_width};
use crate::{
    Align, CalendarEvent, Day, Place, Side, TextExt, TextRole, Tokens, Weight, Zone, col, focus, focus_outline, phrase,
    probe, ring, row, scroll_area, scroll_state, tokens, word,
};

const GUTTER: f32 = 56.0;
/// Kept free at the right of every row, so the scrollbar covers no event.
const SCROLLBAR: f32 = 10.0;
/// How tall a whole-day event is, and the room between two.
const BAR: f32 = 24.0;
const GAP: f32 = 4.0;
const MINUTE: i64 = 60_000;

type SelectDay = Rc<dyn Fn(&Day, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct WeekGrid {
    id: ElementId,
    days: Vec<Day>,
    events: Rc<Vec<CalendarEvent>>,
    now: Option<i64>,
    zone: Option<Zone>,
    hour: f32,
    scroll_to: f32,
    opening: Opening,
    select_day: Option<SelectDay>,
    moved: Option<OnChange>,
    resized: Option<OnChange>,
    may: Option<May>,
    step: i64,
    create: Option<OnCreate>,
    create_minutes: i64,
    working: Option<WorkingHours>,
    zone_label: Option<SharedString>,
    second: Option<(SharedString, Zone)>,
}

impl WeekGrid {
    /// Days that follow each other. The grid fills the height of its container, and its hours scroll.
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
            hour: 48.0,
            scroll_to: 7.0,
            opening: Opening::default(),
            select_day: None,
            moved: None,
            resized: None,
            may: None,
            step: 15,
            create: None,
            create_minutes: 60,
            working: None,
            zone_label: None,
            second: None,
        }
    }

    opens!();

    /// Marks today, and draws a line across it at the current time.
    pub fn now(mut self, now: impl Into<Option<i64>>) -> Self {
        self.now = now.into();
        self
    }

    /// The time zone for the days and times. The default is the app's zone.
    pub fn zone(mut self, zone: Zone) -> Self {
        self.zone = Some(zone);
        self
    }

    /// The height of an hour.
    pub fn hour_height(mut self, height: impl Into<Pixels>) -> Self {
        self.hour = f32::from(height.into()).max(1.0);
        self
    }

    /// The hour at the top when the grid first shows.
    pub fn scroll_to_hour(mut self, hour: f32) -> Self {
        self.scroll_to = hour;
        self
    }

    /// Called when the user presses the head of a day.
    pub fn on_select_day(mut self, select: impl Fn(&Day, &mut Window, &mut App) + 'static) -> Self {
        self.select_day = Some(Rc::new(select));
        self
    }

    /// Called when the user drags an event to another day or time, or moves it with Alt and the arrows. The app must
    /// move the event.
    pub fn on_move(mut self, moved: impl Fn(&CalendarChange, &mut Window, &mut App) + 'static) -> Self {
        self.moved = Some(Rc::new(moved));
        self
    }

    /// Called when the user drags the end of an event, or moves it with Alt, Shift and the arrows.
    pub fn on_resize(mut self, resized: impl Fn(&CalendarChange, &mut Window, &mut App) + 'static) -> Self {
        self.resized = Some(Rc::new(resized));
        self
    }

    /// Whether the user can move and resize an event. Without it, the user can change all the events.
    pub fn can_change(mut self, may: impl Fn(&CalendarEvent) -> bool + 'static) -> Self {
        self.may = Some(Rc::new(may));
        self
    }

    /// The step of a change. The default is a quarter of an hour.
    pub fn snap(mut self, step: Duration) -> Self {
        self.step = (step.as_secs() / 60).max(1) as i64;
        self
    }

    /// Called when the user presses empty time or drags across it, for a new event. A press gives one hour, and a drag
    /// gives the period that it covers. In the strip above the hours, both give full days.
    pub fn on_create(mut self, create: impl Fn(&CalendarSlot, &mut Window, &mut App) + 'static) -> Self {
        self.create = Some(Rc::new(create));
        self
    }

    /// The length of an event that a press makes. The default is one hour.
    pub fn create_length(mut self, length: Duration) -> Self {
        self.create_minutes = (length.as_secs() / 60).max(1) as i64;
        self
    }

    /// The working day. The grid shades the hours outside it and the days that are not working days.
    pub fn working_hours(mut self, working: WorkingHours) -> Self {
        self.working = Some(working);
        self
    }

    /// The name of the time zone, above the hours.
    pub fn zone_label(mut self, name: impl Into<SharedString>) -> Self {
        self.zone_label = Some(name.into());
        self
    }

    /// A second time zone. Its hours are in a column of their own before the first one.
    pub fn second_zone(mut self, name: impl Into<SharedString>, zone: Zone) -> Self {
        self.second = Some((name.into(), zone));
        self
    }
}

/// What is dragged over the grid.
#[derive(Clone)]
enum Act {
    /// An event carried from the block on the day at `from`, held `grab` minutes below its top.
    Move {
        id: SharedString,
        from: usize,
        grab: f32,
        taken: Taken,
    },
    /// A timed event's end, taken at a minute.
    Lower { id: SharedString, minute: f32 },
    /// A whole-day event's end, taken at a place across.
    Longer { id: SharedString, x: Pixels },
    /// A stretch of empty time, from a minute of a day.
    Draw { day: usize, minute: f32 },
    /// Whole days, from one of them.
    DrawDays { day: usize },
}

/// What letting go would do.
#[derive(Clone, Debug, PartialEq)]
enum Aim {
    /// The event starts `minute`s into the day at `day`, below 0 for one that begins the day before.
    Land {
        id: SharedString,
        day: usize,
        minute: i64,
        lead: i64,
    },
    Shift {
        id: SharedString,
        days: i32,
    },
    End(CalendarChange),
    Stretch {
        day: usize,
        from: i64,
        to: i64,
    },
    Days {
        from: usize,
        to: usize,
    },
}

/// What a drag is judged by.
struct Plan {
    days: Vec<Day>,
    events: Rc<Vec<CalendarEvent>>,
    zone: Zone,
    step: i64,
    /// The day columns, as last drawn.
    hours: Rc<Cell<Bounds<Pixels>>>,
    view: ScrollHandle,
}

impl Plan {
    fn day_at(&self, x: Pixels) -> Option<usize> {
        column_at(x, self.hours.get(), self.days.len())
    }

    fn minute_at(&self, y: Pixels) -> f32 {
        let hours = self.hours.get();
        (y - hours.top()) / hours.size.height * DAY as f32
    }

    fn event(&self, id: &SharedString) -> Option<&CalendarEvent> {
        self.events.iter().find(|event| event.id == *id)
    }

    /// The minutes before a day an event began, for a block that goes on from the day before.
    fn lead(&self, event: &CalendarEvent, day: usize) -> i64 {
        (at_clock(self.days[day], 0, &self.zone) - event.start).max(0) / MINUTE
    }

    fn aim(&self, act: &Act, at: Point<Pixels>) -> Option<Aim> {
        match act {
            Act::Move { id, from, grab, .. } => {
                let event = self.event(id)?;
                if event.all_day {
                    let days = self.day_at(at.x)? as i32 - *from as i32;
                    return Some(Aim::Shift { id: id.clone(), days });
                }
                let view = self.view.bounds();
                if at.y < view.top() || at.y > view.bottom() {
                    return None;
                }
                let (day, minute) = landing(at, self.hours.get(), self.days.len(), *grab, self.step)?;
                let lead = self.lead(event, (*from).min(self.days.len() - 1));
                Some(Aim::Land {
                    id: id.clone(),
                    day,
                    minute: minute - lead,
                    lead,
                })
            }
            Act::Lower { id, minute } => {
                let by = snap(self.minute_at(at.y) - minute, self.step);
                Some(Aim::End(resized_by(self.event(id)?, 0, by, self.step, &self.zone)))
            }
            Act::Longer { id, x } => {
                let column = self.hours.get().size.width / self.days.len() as f32;
                let days = ((at.x - *x) / column).round() as i32;
                Some(Aim::End(resized_by(self.event(id)?, days, 0, self.step, &self.zone)))
            }
            Act::Draw { day, minute } => {
                let (from, to) = stretch_of(*minute, self.minute_at(at.y), self.step);
                Some(Aim::Stretch { day: *day, from, to })
            }
            Act::DrawDays { day } => {
                let to = self.day_at(at.x)?;
                Some(Aim::Days {
                    from: to.min(*day),
                    to: to.max(*day),
                })
            }
        }
    }

    fn slot(&self, day: usize, from: i64, to: i64) -> CalendarSlot {
        CalendarSlot {
            start: at_clock(self.days[day], from, &self.zone),
            end: at_clock(self.days[day], to, &self.zone),
            all_day: false,
        }
    }
}

/// What the drawing of one frame goes by.
struct Draw {
    t: Rc<Tokens>,
    plan: Rc<Plan>,
    hands: Hands<Act>,
    aim: Option<Aim>,
    /// The event carried.
    carried: Option<SharedString>,
    /// How wide a day is, once known.
    column: Option<Pixels>,
    today: Option<(Day, i64)>,
    /// The grid's own focus, for a press on empty time.
    home: FocusHandle,
}

impl RenderOnce for WeekGrid {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let zone = self.zone.clone().unwrap_or_else(|| crate::zone(cx));
        let hold = window.use_keyed_state((self.id.clone(), "hold"), cx, |_, _| Hold::<Act>::default());
        let hours = window.use_keyed_state((self.id.clone(), "hours"), cx, |_, _| {
            Rc::new(Cell::new(Bounds::default()))
        });
        let area = ElementId::from((self.id.clone(), "area"));
        let view = scroll_state(area.clone(), window, cx);
        let start = window.use_keyed_state((self.id.clone(), "start"), cx, |_, _| None::<(f32, f32)>);
        if *start.read(cx) != Some((self.scroll_to, self.hour)) {
            let top = (self.scroll_to * self.hour - 12.0).max(0.0);
            view.set_offset(point(px(0.0), px(-top)));
            start.update(cx, |start, _| *start = Some((self.scroll_to, self.hour)));
        }
        let home = home_focus(self.id.clone(), window, cx);
        let (width, ruler) = own_width((self.id.clone(), "days"), window, cx);
        let plan = Rc::new(Plan {
            days: std::mem::take(&mut self.days),
            events: self.events.clone(),
            zone: zone.clone(),
            step: self.step,
            hours: hours.read(cx).clone(),
            view: view.clone(),
        });
        let count = plan.days.len().max(1);

        let dragged = hold.read(cx).dragged().map(|press| (press.act.clone(), press.at));
        let aim = dragged.as_ref().and_then(|(act, at)| plan.aim(act, *at));
        let carried = match &dragged {
            Some((Act::Move { id, .. }, _)) => Some(id.clone()),
            _ => None,
        };
        // an event whose end is dragged is drawn as long as it would be
        let shown = match &aim {
            Some(Aim::End(change)) => Rc::new(changed(&self.events, change)),
            _ => self.events.clone(),
        };
        let draw = Draw {
            hands: Hands {
                part: self.id.clone(),
                hold: hold.clone(),
                opening: self.opening.clone(),
                zone: zone.clone(),
                view: KeyView::Week,
                step: self.step,
                moved: self.moved.clone(),
                resized: self.resized.clone(),
                may: self.may.clone(),
            },
            plan: plan.clone(),
            aim,
            carried,
            column: width.map(|width| width / count as f32),
            today: self.now.map(|now| on_clock(now, &zone)),
            home: home.clone(),
            t: t.clone(),
        };

        let gutter = px(if self.second.is_some() { 2.0 * GUTTER } else { GUTTER });
        let heads = self.heads(&draw, gutter, window, cx);
        let mut seen = HashSet::new();
        let strip = self.strip(&draw, &shown, gutter, &mut seen, window, cx);
        let columns: Vec<_> = (0..plan.days.len())
            .map(|at| self.day(&draw, &shown, at, &mut seen, window, cx))
            .collect();
        let gutters = self.gutters(&draw);
        let measure = {
            let hours = plan.hours.clone();
            canvas(move |bounds, _, _| hours.set(bounds), |_, _, _, _| {})
                .absolute()
                .inset_0()
        };
        let line = t.color("border");
        let lines = (0..24).map(|hour| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(hour as f32 * self.hour))
                .h(px(1.0))
                .bg(line)
        });
        let body = scroll_area(area, window, cx, |area| {
            area.child(
                div()
                    .relative()
                    .flex_none()
                    .flex()
                    .w_full()
                    .pr(px(SCROLLBAR))
                    .h(px(24.0 * self.hour))
                    .children(gutters)
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .children(lines)
                            .children(columns)
                            .child(measure)
                            .child(ruler),
                    ),
            )
        });
        let carry = match dragged {
            Some((Act::Move { id, taken, .. }, at)) => plan.event(&id).map(|event| {
                let face = if event.all_day {
                    draw.bar(event)
                } else {
                    draw.block(event, taken.bounds.size.width, f32::from(taken.bounds.size.height))
                };
                copy(taken, at, t.length("radius-md"), face, &t).into_any_element()
            }),
            _ => None,
        };
        let done = {
            let (plan, moved, resized, create) = (plan, self.moved, self.resized, self.create);
            move |act: &Act, at: Point<Pixels>, window: &mut Window, cx: &mut App| {
                let Some(aim) = plan.aim(act, at) else {
                    return;
                };
                let change = match aim {
                    Aim::Land { id, day, minute, .. } => plan
                        .event(&id)
                        .map(|event| moved_to(event, plan.days[day], minute, &plan.zone)),
                    Aim::Shift { id, days } => plan.event(&id).map(|event| moved_by(event, days, 0, &plan.zone)),
                    Aim::End(change) => {
                        let was = plan.event(&change.id).map(|event| event.end);
                        if let Some(resized) = resized.as_ref().filter(|_| was != Some(change.end)) {
                            resized(&change, window, cx);
                        }
                        return;
                    }
                    Aim::Stretch { day, from, to } => {
                        if let Some(create) = &create {
                            create(&plan.slot(day, from, to), window, cx);
                        }
                        return;
                    }
                    Aim::Days { from, to } => {
                        if let Some(create) = &create {
                            let slot = CalendarSlot::days(plan.days[from], plan.days[to], &plan.zone);
                            create(&slot, window, cx);
                        }
                        return;
                    }
                };
                let stands = |change: &CalendarChange| plan.event(&change.id).is_some_and(|e| e.start == change.start);
                if let Some((moved, change)) = moved.as_ref().zip(change.filter(|change| !stands(change))) {
                    moved(&change, window, cx);
                }
            }
        };
        let voice = hold.read(cx).voice();
        col()
            .id(self.id)
            .role(Role::Group)
            .track_focus(&home)
            .capture_key_down(put_back(&hold))
            .relative()
            .flex_1()
            .w_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .child(heads)
            .children(strip)
            .child(body.flex_1().w_full())
            .child(follow(&hold, Some(view), done))
            .children(carry)
            .child(voice)
    }
}

/// The events with one of them changed.
pub(super) fn changed(events: &[CalendarEvent], change: &CalendarChange) -> Vec<CalendarEvent> {
    let mut events = events.to_vec();
    for event in events.iter_mut().filter(|event| event.id == change.id) {
        (event.start, event.end) = (change.start, change.end);
    }
    events
}

impl WeekGrid {
    fn heads(&self, draw: &Draw, gutter: Pixels, window: &mut Window, cx: &mut App) -> Div {
        let t = &draw.t;
        let (muted, line) = (t.color("muted-foreground"), t.color("border"));
        let name = |name: SharedString| {
            div()
                .w(px(GUTTER))
                .pr(px(8.0))
                .truncate()
                .text_right()
                .text_role(t, TextRole::TwoXs)
                .text_color(muted)
                .child(name)
        };
        let second = self.second.as_ref().map(|(label, _)| name(label.clone()));
        let own =
            (self.zone_label.is_some() || second.is_some()).then(|| name(self.zone_label.clone().unwrap_or_default()));
        let heads = draw.plan.days.clone().into_iter().map(|day| {
            let today = draw.today.is_some_and(|(on, _)| on == day);
            let face = row()
                .relative()
                .flex_1()
                .min_w_0()
                .justify_center()
                .gap(px(6.0))
                .py(px(8.0))
                .border_l_1()
                .border_color(line)
                .text_role(t, TextRole::Body)
                .child(
                    div()
                        .text_color(if today { t.color("primary-ink") } else { muted })
                        .child(phrase(cx, "calendar.weekday", &[("date", day.into())])),
                )
                .child(number(day, today, px(28.0), t, cx).weight(t, Weight::Medium));
            let Some(select) = self.select_day.clone() else {
                return face.into_any_element();
            };
            let id = ElementId::from((self.id.clone(), format!("head {day}")));
            let own = focus(id.clone(), window, cx);
            let inset = crate::Outline {
                offset: -t.length("focus-ring-width"),
                ..focus_outline(t)
            };
            let click = Rc::new(move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                select(&day, window, cx);
            });
            let words = phrase(cx, "dayStrip.day", &[("date", day.into())]);
            crate::widgets::data::press(face, id, Role::Button, words, &own, click)
                .when(own.visible, |el| el.child(ring(inset, t.radius("control"), px(0.0))))
                .into_any_element()
        });
        let heads: Vec<_> = heads.collect();
        row()
            .flex_none()
            .items_stretch()
            .pr(px(SCROLLBAR))
            .border_b_1()
            .border_color(line)
            .child(
                row()
                    .flex_none()
                    .items_end()
                    .w(gutter)
                    .pb(px(4.0))
                    .children(second)
                    .children(own),
            )
            .children(heads)
    }

    /// The whole-day events over the hours; there with none of them where a press makes one.
    fn strip(
        &self,
        draw: &Draw,
        events: &[CalendarEvent],
        gutter: Pixels,
        seen: &mut HashSet<SharedString>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Div> {
        let t = &draw.t;
        let count = draw.plan.days.len();
        let spans = layout_spans(events, &draw.plan.days, &draw.plan.zone);
        let least = usize::from(self.create.is_some());
        let rows = spans.iter().map(|placed| placed.row + 1).max().unwrap_or(0).max(least);
        if rows == 0 || count == 0 {
            return None;
        }
        let height = rows as f32 * (BAR + GAP) + GAP;
        let share = |days: usize| relative(days as f32 / count as f32);
        let cell = |start: usize, span: usize, row: usize| {
            div()
                .absolute()
                .left(share(start))
                .w(share(span))
                .top(px(GAP + row as f32 * (BAR + GAP)))
                .h(px(BAR))
                .px(px(4.0))
        };
        let lines = (0..count).map(|at| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(share(at))
                .w(px(1.0))
                .bg(t.color("border"))
        });
        let drawn = match draw.aim {
            Some(Aim::Days { from, to }) => Some(
                cell(from, to - from + 1, 0)
                    .bottom(px(GAP))
                    .h_auto()
                    .child(dashed(t, true).size_full()),
            ),
            _ => None,
        };
        let radius = t.length("radius-md");
        let mut bars = Vec::new();
        for placed in &spans {
            let event = placed.event;
            let (start, span) = (placed.start, placed.span);
            if let Some(Aim::Shift { id, days }) = &draw.aim
                && *id == event.id
                && *days != 0
            {
                let from = (start as i32 + days).max(0) as usize;
                let to = (start as i32 + days + span as i32).clamp(from as i32 + 1, count as i32) as usize;
                bars.push(
                    cell(from.min(count - 1), to - from.min(count - 1), placed.row)
                        .child(dashed(t, false).size_full())
                        .into_any_element(),
                );
            }
            let (plan, id) = (draw.plan.clone(), event.id.clone());
            let act = move |taken: Taken| {
                if taken.end {
                    return Act::Longer {
                        id: id.clone(),
                        x: taken.at.x,
                    };
                }
                Act::Move {
                    id: id.clone(),
                    from: plan.day_at(taken.at.x).unwrap_or(start),
                    grab: 0.0,
                    taken,
                }
            };
            let face = div()
                .relative()
                .size_full()
                .when(draw.carried.as_ref() == Some(&event.id), |el| el.opacity(0.4))
                .child(draw.bar(event).size_full());
            let shown = Shown {
                part: &self.id,
                event,
                day: draw.plan.days[start],
                first: seen.insert(event.id.clone()),
                place: Place::new(Side::Bottom, Align::Start).gap(px(6.0)),
            };
            let control = draw
                .hands
                .control(shown, face, radius, Some(End::Right), act, window, cx);
            bars.push(cell(start, span, placed.row).child(control).into_any_element());
        }
        let days = div()
            .id("strip")
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(height))
            .children(lines)
            .children(drawn)
            .children(bars)
            .child(probe(word(cx, "calendar.allDay")))
            .when_some(self.create.clone(), |el, create| {
                let (plan, hold, home) = (draw.plan.clone(), draw.hands.hold.clone(), draw.home.clone());
                let (pressed, held) = (plan.clone(), hold.clone());
                el.on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    if let Some(day) = pressed.day_at(event.position.x) {
                        home.focus(window, cx);
                        window.prevent_default();
                        held.update(cx, |hold, _| hold.take(Act::DrawDays { day }, event.position));
                    }
                })
                .on_click(move |event, window, cx| {
                    let day = plan.day_at(event.position().x).filter(|_| !hold.read(cx).spent());
                    if let Some(day) = day.map(|at| plan.days[at]) {
                        create(&CalendarSlot::days(day, day, &plan.zone), window, cx);
                    }
                })
            });
        Some(
            row()
                .flex_none()
                .items_start()
                .pr(px(SCROLLBAR))
                .border_b_1()
                .border_color(t.color("border-strong"))
                .child(
                    div()
                        .flex_none()
                        .w(gutter)
                        .pt(px(6.0))
                        .pr(px(8.0))
                        .text_right()
                        .text_role(t, TextRole::Xs)
                        .text_color(t.color("muted-foreground"))
                        .child(word(cx, "calendar.allDay")),
                )
                .child(days),
        )
    }

    fn gutters(&self, draw: &Draw) -> Vec<Div> {
        let t = &draw.t;
        let hour = |hour: i64, words: String| {
            div()
                .absolute()
                .right(px(8.0))
                .top(px(hour as f32 * self.hour - 8.0))
                .text_role(t, TextRole::Xs)
                .line_height(px(16.0))
                .tabular()
                .text_color(t.color("muted-foreground"))
                .child(words)
        };
        let gutter = || div().relative().flex_none().w(px(GUTTER)).h_full();
        let time = |minute: i64| {
            let minute = minute.rem_euclid(DAY);
            format!("{:02}:{:02}", minute / 60, minute % 60)
        };
        let own = &draw.plan.zone;
        let second = self
            .second
            .as_ref()
            .zip(draw.plan.days.first())
            .map(|((_, zone), day)| {
                // how far ahead its clock is at noon, when no clock is being changed
                let noon = at_clock(*day, DAY / 2, own);
                let ahead = (zone.offset_at(noon) - own.offset_at(noon)) / MINUTE;
                gutter().children((1..24).map(|at| hour(at, time(at * 60 + ahead))))
            });
        let now = draw.today.filter(|(today, _)| draw.plan.days.contains(today));
        let now = now.map(|(_, minute)| {
            div()
                .absolute()
                .right(px(4.0))
                .top(px(minute as f32 / 60.0 * self.hour - 8.0))
                .px(px(4.0))
                .rounded(t.length("radius-sm"))
                .bg(t.color("background"))
                .text_role(t, TextRole::Xs)
                .line_height(px(16.0))
                .weight(t, Weight::Medium)
                .tabular()
                .text_color(t.color("critical-ink"))
                .child(clock_time(self.now.unwrap_or_default(), own))
        });
        let first = gutter()
            .children((1..24).map(|at| hour(at, time(at * 60))))
            .children(now);
        second.into_iter().chain([first]).collect()
    }

    fn day(
        &self,
        draw: &Draw,
        events: &[CalendarEvent],
        at: usize,
        seen: &mut HashSet<SharedString>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let (t, plan) = (&draw.t, &draw.plan);
        let (day, count) = (plan.days[at], plan.days.len());
        let share = 1.0 / count as f32;
        let now = draw.today.filter(|(today, _)| *today == day).map(|(_, minute)| minute);
        let tall = |minutes: i64| minutes as f32 / 60.0 * self.hour;
        let off = self
            .working
            .as_ref()
            .map(|working| working.off(day))
            .unwrap_or_default();
        let wash = t.color_at("muted", 0.6);
        let off = off.into_iter().map(|(from, to)| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(from * self.hour))
                .h(px((to - from) * self.hour))
                .bg(wash)
        });
        let least = 30;
        let blocks: Vec<_> = layout_day(events, day, least, &plan.zone)
            .into_iter()
            .map(|placed| {
                let first = seen.insert(placed.event.id.clone());
                self.block(draw, placed, at, first, window, cx)
            })
            .collect();
        let over = |top: f32, height: f32| {
            dashed(t, true)
                .absolute()
                .left(px(2.0))
                .right(px(2.0))
                .top(px(top + 1.0))
                .h(px(height - 2.0))
        };
        let mark = match &draw.aim {
            Some(Aim::Land { id, day, minute, lead }) if *day == at => plan.event(id).map(|event| {
                let from = minute + lead;
                let long = ((event.end - event.start) / MINUTE - lead).min(DAY - from);
                over(tall(from), tall(long).max(self.hour / 2.0))
            }),
            Some(Aim::Stretch { day, from, to }) if *day == at => {
                let time = |minute: i64| clock_time(plan.slot(*day, minute, minute).start, &plan.zone);
                let words = format!("{} - {}", time(*from), time(*to));
                Some(
                    over(tall(*from), tall(to - from))
                        .overflow_hidden()
                        .px(px(6.0))
                        .text_role(t, TextRole::Xs)
                        .line_height(px(16.0))
                        .tabular()
                        .text_color(t.color("primary-ink"))
                        .child(words),
                )
            }
            _ => None,
        };
        let critical = t.color("critical");
        let line = now.map(|minute| {
            div()
                .id("now")
                .aria_label(word(cx, "calendar.now"))
                .absolute()
                .left_0()
                .right_0()
                .top(px(tall(minute) - 1.0))
                .h(px(2.0))
                .bg(critical)
                .child(
                    div()
                        .absolute()
                        .top(px(-3.0))
                        .left(px(-4.0))
                        .size(px(8.0))
                        .rounded_full()
                        .bg(critical),
                )
        });
        let column = div()
            .id(("day", day.0 as usize))
            .absolute()
            .top_0()
            .bottom_0()
            .left(relative(at as f32 * share))
            .w(relative(share))
            .border_l_1()
            .border_color(t.color("border"))
            .when(now.is_some(), |el| el.bg(t.color_at("primary", 0.03)))
            .child(probe(phrase(cx, "agenda.day", &[("date", day.into())])))
            .children(off)
            .children(blocks)
            .children(mark)
            .children(line);
        let Some(create) = self.create.clone() else {
            return column.into_any_element();
        };
        let home = draw.home.clone();
        let (plan, hold) = (plan.clone(), draw.hands.hold.clone());
        let (pressed, held) = (plan.clone(), hold.clone());
        let long = self.create_minutes;
        column
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                home.focus(window, cx);
                window.prevent_default();
                let minute = pressed.minute_at(event.position.y);
                held.update(cx, |hold, _| hold.take(Act::Draw { day: at, minute }, event.position));
            })
            .on_click(move |event, window, cx| {
                if hold.read(cx).spent() {
                    return;
                }
                let minute = plan.minute_at(event.position().y);
                let from = (minute / plan.step as f32).floor() as i64 * plan.step;
                let from = from.clamp(0, DAY - plan.step);
                create(&plan.slot(at, from, from + long), window, cx);
            })
            .into_any_element()
    }

    fn block(
        &self,
        draw: &Draw,
        placed: PlacedEvent,
        at: usize,
        first: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let PlacedEvent {
            event,
            from,
            to,
            lane,
            lanes,
        } = placed;
        let t = &draw.t;
        let height = ((to - from) as f32 / 60.0 * self.hour).max(self.hour / 2.0) - 2.0;
        let share = 1.0 / lanes as f32;
        let width = draw.column.map_or(px(200.0), |column| column * share - px(4.0));
        let radius = t.length("radius-md");
        // the page's ground round it keeps two that touch apart
        let apart = crate::Outline {
            color: t.color("background"),
            width: px(1.0),
            offset: px(0.0),
        };
        let face = div()
            .relative()
            .size_full()
            .when(draw.carried.as_ref() == Some(&event.id), |el| el.opacity(0.4))
            .child(ring(apart, radius, px(0.0)))
            .child(draw.block(event, width, height).size_full());
        let (plan, id) = (draw.plan.clone(), event.id.clone());
        let act = move |taken: Taken| {
            let minute = plan.minute_at(taken.at.y);
            if taken.end {
                return Act::Lower { id: id.clone(), minute };
            }
            Act::Move {
                id: id.clone(),
                from: at,
                grab: minute - from as f32,
                taken,
            }
        };
        let shown = Shown {
            part: &self.id,
            event,
            day: draw.plan.days[at],
            first,
            place: Place::new(Side::Right, Align::Start).gap(px(6.0)),
        };
        let control = draw
            .hands
            .control(shown, face, radius, Some(End::Bottom), act, window, cx);
        // each lane keeps 2 px free at its sides
        div()
            .absolute()
            .top(px(from as f32 / 60.0 * self.hour + 1.0))
            .h(px(height))
            .left(relative(lane as f32 * share))
            .w(relative(share))
            .px(px(2.0))
            .child(control)
            .into_any_element()
    }
}

impl Draw {
    /// A whole-day event's bar.
    fn bar(&self, event: &CalendarEvent) -> Div {
        let t = &self.t;
        row()
            .min_w_0()
            .px(px(8.0))
            .rounded(t.length("radius-md"))
            .bg(kind_wash(event, t))
            .text_role(t, TextRole::Xs)
            .weight(t, Weight::Medium)
            .text_color(event.color.ink(t))
            .when(event.muted, |el| el.opacity(0.6))
            .child(div().min_w_0().truncate().child(event.title.clone()))
    }

    /// A timed event's block, saying as much as its size has room for.
    fn block(&self, event: &CalendarEvent, width: Pixels, height: f32) -> Div {
        let t = &self.t;
        let roomy = height >= 40.0;
        // too narrow for the times: the title alone, over as many lines as there are
        let narrow = width - px(15.0) < px(80.0);
        let lines = ((height - if roomy { 8.0 } else { 0.0 }) / 16.0).floor().max(1.0) as usize;
        let title = if narrow {
            // word by word: a text that wraps itself carries the space over to the next line
            row()
                .flex_none()
                .flex_wrap()
                .gap_x(px(3.0))
                .max_h(px(16.0 * lines as f32))
                .overflow_hidden()
                .children(
                    event
                        .title
                        .split_whitespace()
                        .map(|word| div().max_w_full().child(word.to_string())),
                )
        } else {
            div().min_w_0().truncate().child(event.title.clone())
        };
        let title = title
            .weight(t, Weight::Medium)
            .when(event.muted, |el| el.line_through());
        let line = |words: String| div().min_w_0().truncate().tabular().opacity(0.8).child(words);
        let zone = &self.plan.zone;
        let times = (roomy && !narrow).then(|| {
            line(format!(
                "{} - {}",
                clock_time(event.start, zone),
                clock_time(event.end, zone)
            ))
        });
        let detail = event.detail.as_ref().filter(|_| height >= 60.0 && !narrow);
        col()
            .min_w_0()
            .overflow_hidden()
            .px(px(6.0))
            .map(|el| if roomy { el.py(px(4.0)) } else { el.justify_center() })
            .rounded(t.length("radius-md"))
            .border_l_3()
            .border_color(event.color.fill(t))
            .bg(t.color("card").blend(kind_wash(event, t)))
            .text_role(t, TextRole::Xs)
            .line_height(px(16.0))
            .text_color(event.color.ink(t))
            .when(event.muted, |el| el.opacity(0.6))
            .child(title)
            .children(times)
            .children(detail.map(|words| line(words.to_string())))
    }
}

/// An event's color as a faint wash.
pub(super) fn kind_wash(event: &CalendarEvent, t: &Tokens) -> Hsla {
    event.color.fill(t).opacity(0.15)
}

/// A day's number in its circle, filled on today.
pub(super) fn number(day: Day, today: bool, side: Pixels, t: &Tokens, cx: &App) -> Div {
    row()
        .flex_none()
        .justify_center()
        .size(side)
        .rounded_full()
        .tabular()
        .when(today, |el| {
            el.bg(t.color("primary")).text_color(t.color("primary-foreground"))
        })
        .child(phrase(cx, "calendar.dayNumber", &[("date", day.into())]))
}
