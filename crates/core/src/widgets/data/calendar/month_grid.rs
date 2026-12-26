//! A month as a grid of days (after sokkel-ui's `MonthGrid`), each with its events in order. Below 768, each event is a
//! dot, and the full day is the control.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Div, ElementId, FocusHandle, MouseButton, Pixels, Point, Role, SharedString, Window,
    canvas, div, prelude::*, px,
};

use super::change::{KeyView, column_at, moved_by, resized_by};
use super::hand::{End, Hands, Hold, May, OnChange, OnCreate, Taken, copy, follow, put_back};
use super::opening::{Opening, Shown, opens};
use super::week_grid::{changed, kind_wash, number};
use super::{CalendarChange, CalendarSlot, month_days};
use crate::dates::clock_time;
use crate::parts::home_focus;
use crate::widgets::data::press;
use crate::{
    Align, CalendarEvent, Day, Outline, Place, Side, TextExt, TextRole, Tokens, WeekStart, Weight, Zone, col, dot,
    events_on, focus, focus_outline, phrase, ring, row, tokens,
};

const CHIP: f32 = 20.0;

type SelectDay = Rc<dyn Fn(&Day, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct MonthGrid {
    id: ElementId,
    month: i32,
    events: Rc<Vec<CalendarEvent>>,
    now: Option<i64>,
    zone: Option<Zone>,
    selected: Option<Day>,
    most: usize,
    week_start: WeekStart,
    opening: Opening,
    select_day: Option<SelectDay>,
    more: Option<SelectDay>,
    moved: Option<OnChange>,
    resized: Option<OnChange>,
    may: Option<May>,
    create: Option<OnCreate>,
}

impl MonthGrid {
    /// A month, with its number from [`Day::month`]. The grid fills the height of its container.
    pub fn new(id: impl Into<ElementId>, month: i32, events: impl Into<Rc<Vec<CalendarEvent>>>) -> Self {
        Self {
            id: id.into(),
            month,
            events: events.into(),
            now: None,
            zone: None,
            selected: None,
            most: 3,
            week_start: WeekStart::Monday,
            opening: Opening::default(),
            select_day: None,
            more: None,
            moved: None,
            resized: None,
            may: None,
            create: None,
        }
    }

    opens!();

    /// Marks today.
    pub fn now(mut self, now: impl Into<Option<i64>>) -> Self {
        self.now = now.into();
        self
    }

    /// The time zone for the days and times. The default is the app's zone.
    pub fn zone(mut self, zone: Zone) -> Self {
        self.zone = Some(zone);
        self
    }

    /// The chosen day. It has a mark below 768, where a list below the grid shows its events.
    pub fn selected(mut self, day: impl Into<Option<Day>>) -> Self {
        self.selected = day.into();
        self
    }

    /// The number of events that a day shows. The default is three. If a day has more events, its last line counts the
    /// others.
    pub fn most(mut self, most: usize) -> Self {
        self.most = most.max(1);
        self
    }

    pub fn week_start(mut self, start: WeekStart) -> Self {
        self.week_start = start;
        self
    }

    /// Called with the day that the user presses. If [`Self::on_create`] is set, only the number of the day does this.
    pub fn on_select_day(mut self, select: impl Fn(&Day, &mut Window, &mut App) + 'static) -> Self {
        self.select_day = Some(Rc::new(select));
        self
    }

    /// Called when the user presses the count of the events that do not fit in a day.
    pub fn on_more(mut self, more: impl Fn(&Day, &mut Window, &mut App) + 'static) -> Self {
        self.more = Some(Rc::new(more));
        self
    }

    /// Called when the user drags an event to another day, or moves it with Alt and the arrows. The app must move the
    /// event.
    pub fn on_move(mut self, moved: impl Fn(&CalendarChange, &mut Window, &mut App) + 'static) -> Self {
        self.moved = Some(Rc::new(moved));
        self
    }

    /// Called when the user changes the last day of an event, by its end or with Alt, Shift and the arrows.
    pub fn on_resize(mut self, resized: impl Fn(&CalendarChange, &mut Window, &mut App) + 'static) -> Self {
        self.resized = Some(Rc::new(resized));
        self
    }

    /// Whether the user can move and resize an event. Without it, the user can change all the events.
    pub fn can_change(mut self, may: impl Fn(&CalendarEvent) -> bool + 'static) -> Self {
        self.may = Some(Rc::new(may));
        self
    }

    /// Called when the user presses the empty space of a day, or drags across days. The new event lasts those full
    /// days. This does not work below 768.
    pub fn on_create(mut self, create: impl Fn(&CalendarSlot, &mut Window, &mut App) + 'static) -> Self {
        self.create = Some(Rc::new(create));
        self
    }
}

/// What is dragged over the month, from the day it was taken on.
#[derive(Clone)]
enum Act {
    Move {
        id: SharedString,
        from: usize,
        taken: Taken,
    },
    Longer {
        id: SharedString,
    },
    Draw {
        from: usize,
    },
}

#[derive(Clone, Debug, PartialEq)]
enum Aim {
    Shift { id: SharedString, days: i32 },
    End(CalendarChange),
    Days { from: usize, to: usize },
}

struct Plan {
    days: Vec<Day>,
    events: Rc<Vec<CalendarEvent>>,
    zone: Zone,
    /// The weeks, as last drawn.
    grid: Rc<Cell<Bounds<Pixels>>>,
}

impl Plan {
    fn day_at(&self, at: Point<Pixels>) -> Option<usize> {
        let grid = self.grid.get();
        let weeks = self.days.len() / 7;
        let down = (at.y - grid.top()) / grid.size.height * weeks as f32;
        let week = (down >= 0.0 && down < weeks as f32).then_some(down as usize)?;
        Some(week * 7 + column_at(at.x, grid, 7)?)
    }

    fn event(&self, id: &SharedString) -> Option<&CalendarEvent> {
        self.events.iter().find(|event| event.id == *id)
    }

    fn aim(&self, act: &Act, at: Point<Pixels>) -> Option<Aim> {
        let to = self.day_at(at)?;
        match act {
            Act::Move { id, from, .. } => self.event(id).map(|_| Aim::Shift {
                id: id.clone(),
                days: to as i32 - *from as i32,
            }),
            Act::Longer { id } => {
                let event = self.event(id)?;
                let days = self.days[to].0 - self.zone.day_at(event.end).0;
                Some(Aim::End(resized_by(event, days, 0, 15, &self.zone)))
            }
            Act::Draw { from } => Some(Aim::Days {
                from: to.min(*from),
                to: to.max(*from),
            }),
        }
    }

    /// Whether what is dragged would lie on a day.
    fn covers(&self, aim: &Option<Aim>, at: usize) -> bool {
        match aim {
            Some(Aim::Shift { id, days }) => self.event(id).is_some_and(|event| {
                let on = |moment: i64| self.zone.day_at(moment).plus(*days);
                (on(event.start)..=on(event.end)).contains(&self.days[at])
            }),
            Some(Aim::Days { from, to }) => (*from..=*to).contains(&at),
            _ => false,
        }
    }
}

struct Draw {
    t: Rc<Tokens>,
    plan: Rc<Plan>,
    hands: Hands<Act>,
    aim: Option<Aim>,
    carried: Option<SharedString>,
    today: Option<Day>,
    home: FocusHandle,
}

impl RenderOnce for MonthGrid {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let zone = self.zone.clone().unwrap_or_else(|| crate::zone(cx));
        let hold = window.use_keyed_state((self.id.clone(), "hold"), cx, |_, _| Hold::<Act>::default());
        let grid = window.use_keyed_state((self.id.clone(), "grid"), cx, |_, _| {
            Rc::new(Cell::new(Bounds::default()))
        });
        let home = home_focus(self.id.clone(), window, cx);
        let plan = Rc::new(Plan {
            days: month_days(self.month, self.week_start),
            events: self.events.clone(),
            zone: zone.clone(),
            grid: grid.read(cx).clone(),
        });
        let dragged = hold.read(cx).dragged().map(|press| (press.act.clone(), press.at));
        let aim = dragged.as_ref().and_then(|(act, at)| plan.aim(act, *at));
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
                view: KeyView::Month,
                step: 15,
                moved: self.moved.clone(),
                resized: self.resized.clone(),
                may: self.may.clone(),
            },
            plan: plan.clone(),
            aim,
            carried: match &dragged {
                Some((Act::Move { id, .. }, _)) => Some(id.clone()),
                _ => None,
            },
            today: self.now.map(|now| zone.day_at(now)),
            home: home.clone(),
            t: t.clone(),
        };

        let heads = plan.days[..7].iter().map(|day| {
            div()
                .flex_1()
                .min_w_0()
                .p(px(8.0))
                .when(t.phone, |el| el.text_center())
                .text_role(&t, TextRole::Xs)
                .text_color(t.color("muted-foreground"))
                .child(phrase(cx, "calendar.weekday", &[("date", (*day).into())]))
        });
        let heads = row()
            .flex_none()
            .border_b_1()
            .border_color(t.color("border"))
            .children(heads.collect::<Vec<_>>());
        let mut seen = HashSet::new();
        let weeks: Vec<_> = (0..plan.days.len() / 7)
            .map(|week| {
                let cells: Vec<_> = (week * 7..week * 7 + 7)
                    .map(|at| self.cell(&draw, &shown, at, &mut seen, window, cx))
                    .collect();
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(week > 0, |el| el.border_t_1().border_color(t.color("border")))
                    .children(cells)
            })
            .collect();
        let measure = {
            let grid = plan.grid.clone();
            canvas(move |bounds, _, _| grid.set(bounds), |_, _, _, _| {})
                .absolute()
                .inset_0()
        };
        let carry = match dragged {
            Some((Act::Move { id, taken, .. }, at)) => plan.event(&id).map(|event| {
                let face = draw.chip(event).bg(t.color("card").blend(ground(event, &t)));
                copy(taken, at, t.length("radius-sm"), face, &t).into_any_element()
            }),
            _ => None,
        };
        let done = {
            let (moved, resized, create) = (self.moved, self.resized, self.create);
            move |act: &Act, at: Point<Pixels>, window: &mut Window, cx: &mut App| match plan.aim(act, at) {
                Some(Aim::Shift { id, days }) if days != 0 => {
                    if let Some((moved, event)) = moved.as_ref().zip(plan.event(&id)) {
                        moved(&moved_by(event, days, 0, &plan.zone), window, cx);
                    }
                }
                Some(Aim::End(change)) => {
                    let was = plan.event(&change.id).map(|event| event.end);
                    if let Some(resized) = resized.as_ref().filter(|_| was != Some(change.end)) {
                        resized(&change, window, cx);
                    }
                }
                Some(Aim::Days { from, to }) => {
                    if let Some(create) = &create {
                        create(
                            &CalendarSlot::days(plan.days[from], plan.days[to], &plan.zone),
                            window,
                            cx,
                        );
                    }
                }
                _ => {}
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
            .child(heads)
            .child(col().relative().flex_1().min_h_0().children(weeks).child(measure))
            .child(follow(&hold, None, done))
            .children(carry)
            .child(voice)
    }
}

/// What an event stands on: its wash for whole days, nothing for a time.
fn ground(event: &CalendarEvent, t: &Tokens) -> gpui::Hsla {
    if event.all_day {
        kind_wash(event, t)
    } else {
        gpui::transparent_black()
    }
}

impl Draw {
    fn chip(&self, event: &CalendarEvent) -> Div {
        let t = &self.t;
        let mark = (!event.all_day).then(|| {
            row()
                .flex_none()
                .gap(px(6.0))
                .child(dot(px(6.0), event.color.fill(t)))
                .child(
                    div()
                        .tabular()
                        .text_color(t.color("muted-foreground"))
                        .child(clock_time(event.start, &self.plan.zone)),
                )
        });
        row()
            .min_w_0()
            .gap(px(6.0))
            .px(px(6.0))
            .rounded(t.length("radius-sm"))
            .text_role(t, TextRole::Xs)
            .bg(ground(event, t))
            .when(event.all_day, |el| {
                el.weight(t, Weight::Medium).text_color(event.color.ink(t))
            })
            .when(event.muted, |el| el.opacity(0.6))
            .children(mark)
            .child(div().min_w_0().truncate().child(event.title.clone()))
    }
}

impl MonthGrid {
    fn cell(
        &self,
        draw: &Draw,
        events: &[CalendarEvent],
        at: usize,
        seen: &mut HashSet<SharedString>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let (t, plan) = (&draw.t, &draw.plan);
        let day = plan.days[at];
        let within = day.month() == self.month;
        let today = draw.today == Some(day);
        let all = events_on(events, day, &plan.zone);
        let phone = t.phone;
        let create = self.create.clone().filter(|_| !phone);
        let covered = plan.covers(&draw.aim, at);
        let ring_color = t.color("ring");

        let name = phrase(cx, "miniMonth.day", &[("date", day.into())]);
        let id = ElementId::from((self.id.clone(), format!("day {day}")));
        let select = self.select_day.clone().map(|select| {
            let click = Rc::new(move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                select(&day, window, cx);
            });
            (click, focus(id.clone(), window, cx))
        });
        let circle = number(day, today, px(24.0), t, cx)
            .text_role(t, TextRole::Xs)
            .when(today, |el| {
                el.weight(t, Weight::Medium).text_color(t.color("primary-foreground"))
            })
            .when(!within && !today, |el| el.text_color(t.color("faint")));
        let inside = Outline {
            offset: -t.length("focus-ring-width"),
            ..focus_outline(t)
        };
        // the number is the control where a press on the rest of the day makes an event
        let (whole, circle) = match select {
            Some((click, own)) if create.is_some() => {
                let hover = t.color("hover");
                let circle = press(circle.relative(), id, Role::Button, name, &own, click)
                    .when(!today, |el| el.hover(|el| el.bg(hover)))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .when(own.visible, |el| el.child(ring(focus_outline(t), px(12.0), px(0.0))));
                (None, circle.into_any_element())
            }
            Some((click, own)) => {
                let whole = press(div().absolute().inset_0(), id, Role::Button, name, &own, click)
                    .when(own.visible, |el| el.child(ring(inside, px(0.0), px(0.0))));
                (Some(whole), circle.into_any_element())
            }
            None => (None, circle.into_any_element()),
        };

        let list = if phone {
            let dots = all.iter().take(4).map(|event| dot(px(6.0), event.color.fill(t)));
            row()
                .flex_wrap()
                .justify_center()
                .gap(px(2.0))
                .children(dots.collect::<Vec<_>>())
        } else {
            let listed = if all.len() > self.most {
                self.most - 1
            } else {
                all.len()
            };
            let mut chips: Vec<AnyElement> = Vec::new();
            for event in &all[..listed] {
                let first = seen.insert(event.id.clone());
                chips.push(self.event(draw, event, at, first, within, window, cx));
            }
            if all.len() > listed {
                chips.push(self.rest(draw, day, all.len() - listed, window, cx));
            }
            col().min_w_0().gap(px(2.0)).children(chips)
        };
        let faint = t.color_at("muted", if t.dark { 0.2 } else { 0.4 });
        let cell = col()
            .id(("cell", at))
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .gap(px(2.0))
            .p(px(4.0))
            .when(!at.is_multiple_of(7), |el| {
                el.border_l_1().border_color(t.color("border"))
            })
            .when(!within, |el| el.bg(faint))
            .when(phone && self.selected == Some(day), |el| el.bg(t.color("accent")))
            .when(covered, |el| {
                el.bg(t.color_at("primary", 0.05))
                    .child(div().absolute().inset_0().border_2().border_color(ring_color))
            })
            .children(whole)
            .child(row().flex_none().when(phone, |el| el.justify_center()).child(circle))
            .child(list);
        let Some(create) = create else {
            return cell.into_any_element();
        };
        let (hold, home) = (draw.hands.hold.clone(), draw.home.clone());
        let (held, zone) = (hold.clone(), plan.zone.clone());
        cell.child(crate::probe(phrase(cx, "agenda.day", &[("date", day.into())])))
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                home.focus(window, cx);
                window.prevent_default();
                held.update(cx, |hold, _| hold.take(Act::Draw { from: at }, event.position));
            })
            .on_click(move |_, window, cx| {
                if !hold.read(cx).spent() {
                    create(&CalendarSlot::days(day, day, &zone), window, cx);
                }
            })
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn event(
        &self,
        draw: &Draw,
        event: &CalendarEvent,
        at: usize,
        first: bool,
        within: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let (t, plan) = (&draw.t, &draw.plan);
        let day = plan.days[at];
        let hover = t.color("hover");
        let radius = t.length("radius-sm");
        let face = div()
            .relative()
            .flex_none()
            .w_full()
            .h(px(CHIP))
            .rounded(radius)
            .when(!event.all_day, |el| el.hover(|el| el.bg(hover)))
            .when(!within, |el| el.opacity(0.7))
            .when(draw.carried.as_ref() == Some(&event.id), |el| el.opacity(0.4))
            .child(draw.chip(event).size_full());
        let id = event.id.clone();
        let act = move |taken: Taken| {
            let id = id.clone();
            if taken.end {
                Act::Longer { id }
            } else {
                Act::Move { id, from: at, taken }
            }
        };
        let end = (plan.zone.day_at(event.end) == day).then_some(End::Right);
        let shown = Shown {
            part: &self.id,
            event,
            day,
            first,
            place: Place::new(Side::Right, Align::Start).gap(px(6.0)),
        };
        draw.hands.control(shown, face, radius, end, act, window, cx)
    }

    /// How many more events a day has than it shows.
    fn rest(&self, draw: &Draw, day: Day, count: usize, window: &mut Window, cx: &mut App) -> AnyElement {
        let t = &draw.t;
        let words = phrase(cx, "calendar.more", &[("count", count.into())]);
        let id = ElementId::from((self.id.clone(), format!("more {day}")));
        let own = focus(id.clone(), window, cx);
        let (wash, ink) = (t.color("hover"), t.color("foreground"));
        let radius = t.length("radius-sm");
        let face = row()
            .relative()
            .flex_none()
            .h(px(CHIP))
            .px(px(6.0))
            .rounded(radius)
            .text_role(t, TextRole::Xs)
            .weight(t, Weight::Medium)
            .text_color(t.color("muted-foreground"))
            .child(words.clone());
        let more = self.more.clone();
        let click = Rc::new(move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
            if let Some(more) = &more {
                more(&day, window, cx);
            }
        });
        press(face, id, Role::Button, words, &own, click)
            .hover(|el| el.bg(wash).text_color(ink))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when(own.visible, |el| el.child(ring(focus_outline(t), radius, px(0.0))))
            .into_any_element()
    }
}
