//! The calendar's day, week and month: the mini month and the calendars beside the grid, the way
//! through the days above it, and the grid whose events open, drag and resize. On a phone the day
//! and the week are the week's strip of days over the chosen day's list.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, IntoElement, SharedString, Window, prelude::*, px};
use sokkel_gpui::dates::day_words;
use sokkel_gpui::{
    CalendarChange, CalendarEvent, CalendarSlot, Day, DayAgenda, DayStrip, MiniMonth, MonthGrid, Segment, Segmented,
    SubNav, WeekGrid, WorkingHours, Zone, col, locale, month_days, now, row, scroll_area, tokens, week_of,
};

use super::tools;
use crate::app::{Calendar, Hand};
use crate::data::{zone_label, zone_of};
use crate::parts::{calendar_toggles, detail};
use crate::prefs::View;
use crate::shown::{Shown, shown};

/// The title over a view: the day, the week's first and last days, or the month.
fn title(view: View, day: Day, days: &[Day], phone: bool, cx: &App) -> String {
    let say = |day, skeleton| day_words(day, skeleton, locale(cx));
    match (view, phone) {
        (View::Month, true) => say(day, "MMMyyyy"),
        (View::Month, false) => say(day, "MMMMyyyy"),
        (_, true) => say(day, "EEEMMMd"),
        (View::Day, false) => say(day, "EEEEMMMMdyyyy"),
        _ => {
            let (first, last) = (days.first().unwrap_or(&day), days.last().unwrap_or(&day));
            format!("{} - {}", say(*first, "MMMd"), say(*last, "MMMdyyyy"))
        }
    }
}

/// What a grid draws and what a press on it does.
struct Drawn<'a> {
    view: View,
    day: Day,
    days: Vec<Day>,
    events: Rc<Vec<CalendarEvent>>,
    shown: Rc<Vec<Shown>>,
    zone: Zone,
    app: &'a Calendar,
    hand: &'a Hand,
}

impl Drawn<'_> {
    fn detail(&self) -> impl Fn(&CalendarEvent, &mut Window, &mut App) -> AnyElement + 'static {
        detail(self.shown.clone(), &self.app.prefs, self.zone.clone(), self.hand)
    }

    fn opened(&self) -> impl Fn(&Option<SharedString>, &mut Window, &mut App) + 'static {
        self.hand
            .hear(|app, open: &Option<SharedString>, _, _| app.open.clone_from(open))
    }

    fn go(&self, view: View) -> impl Fn(&Day, &mut Window, &mut App) + 'static {
        self.hand.hear(move |app, day: &Day, _, _| app.show(view, *day))
    }

    fn changed(&self) -> impl Fn(&CalendarChange, &mut Window, &mut App) + 'static {
        self.hand
            .hear(|app, change: &CalendarChange, window, cx| app.change(change, window, cx))
    }

    fn created(&self) -> impl Fn(&CalendarSlot, &mut Window, &mut App) + 'static {
        self.hand
            .hear(|app, slot: &CalendarSlot, window, cx| app.ask_new(Some(slot), window, cx))
    }

    fn may(&self) -> impl Fn(&CalendarEvent) -> bool + 'static {
        let shown = self.shown.clone();
        move |event| shown.iter().any(|one| one.event.id == event.id && one.row.mine())
    }

    fn month(&self, at: i64) -> MonthGrid {
        MonthGrid::new("month", self.day.month(), self.events.clone())
            .now(at)
            .zone(self.zone.clone())
            .week_start(self.app.prefs.week_start())
    }

    fn phone(&self, at: i64, window: &mut Window, cx: &mut App) -> AnyElement {
        let t = tokens(window, cx);
        let line = |el: gpui::Div| el.flex_none().border_b_1().border_color(t.color("border"));
        let over = if self.view == View::Month {
            let month = self.month(at).selected(self.day).on_select_day(self.go(View::Month));
            line(col().h(px(320.0))).child(month)
        } else {
            let days = week_of(self.day, self.app.prefs.week_start());
            let strip = DayStrip::new("strip", days)
                .value(self.day)
                .today(self.zone.day_at(at))
                .on_change(self.go(self.view));
            line(col().p(px(8.0))).child(strip)
        };
        let list = DayAgenda::new("list", self.day, self.events.clone())
            .now(at)
            .zone(self.zone.clone())
            .detail(self.detail())
            .open(self.app.open.clone())
            .on_open_change(self.opened());
        scroll_area("day", window, cx, |area| area.child(over).child(list))
            .flex_1()
            .min_h_0()
            .into_any_element()
    }

    fn wide(&self, at: i64) -> AnyElement {
        let prefs = &self.app.prefs;
        if self.view == View::Month {
            return self
                .month(at)
                .on_select_day(self.go(View::Day))
                .on_more(self.go(View::Day))
                .on_move(self.changed())
                .on_resize(self.changed())
                .can_change(self.may())
                .on_create(self.created())
                .detail(self.detail())
                .open(self.app.open.clone())
                .on_open_change(self.opened())
                .into_any_element();
        }
        let grid = WeekGrid::new("week", self.days.iter().copied(), self.events.clone())
            .now(at)
            .zone(self.zone.clone())
            .scroll_to_hour(prefs.day_start as f32)
            .working_hours(WorkingHours::new(prefs.day_start as f32, prefs.day_end as f32))
            .on_select_day(self.go(View::Day))
            .on_move(self.changed())
            .on_resize(self.changed())
            .can_change(self.may())
            .on_create(self.created())
            .detail(self.detail())
            .open(self.app.open.clone())
            .on_open_change(self.opened());
        let second = &prefs.second_zone;
        if second.is_empty() || *second == prefs.zone {
            return grid.into_any_element();
        }
        grid.zone_label(zone_label(&prefs.zone).to_owned())
            .second_zone(zone_label(second).to_owned(), zone_of(second))
            .into_any_element()
    }
}

pub fn draw(
    app: &Calendar,
    view: View,
    day: Day,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Calendar>,
) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let (prefs, zone, at) = (&app.prefs, app.zone(), now(cx));
    let days = match view {
        View::Day => vec![day],
        _ => {
            let mut week = week_of(day, prefs.week_start()).to_vec();
            week.retain(|day| prefs.weekends || day.weekday() < 5);
            week
        }
    };
    let month = month_days(day.month(), prefs.week_start());
    let reach = if view == View::Month || t.phone {
        &month[..]
    } else {
        &days[..]
    };
    let (from, to) = (reach.first().unwrap_or(&day), reach.last().unwrap_or(&day));
    let list = shown(app.book.rows(), &prefs.hidden, from.plus(-7), to.plus(7), &zone);
    let drawn = Drawn {
        view,
        day,
        events: Rc::new(list.iter().map(|one| one.event.clone()).collect()),
        shown: Rc::new(list),
        days,
        zone,
        app,
        hand,
    };

    let (noun, steps) = match view {
        View::Day => ("day", [day.plus(-1), day.plus(1)]),
        View::Month => ("month", [day.plus_months(-1), day.plus_months(1)]),
        _ => ("week", [day.plus(-7), day.plus(7)]),
    };
    let views = Segmented::new(
        "view",
        "View",
        View::GRIDS.map(|view| Segment::new(view.id(), view.label())),
    )
    .value(SharedString::from(view.id()))
    .on_change(hand.hear(move |app, id: &SharedString, _, _| {
        if let Some(view) = View::of(id) {
            app.show(view, day);
        }
    }));
    let bar = tools(view, noun, steps, title(view, day, &drawn.days, t.phone, cx), hand, &t).end(views);

    let mini = app.mini.0;
    let first = Day::first_of(mini.month());
    let last = first.plus_months(1).plus(-1);
    let marked = shown(app.book.rows(), &prefs.hidden, first, last, &drawn.zone);
    let marked: Vec<Day> = marked.iter().map(|one| drawn.zone.day_at(one.event.start)).collect();
    let week = (view == View::Week)
        .then(|| drawn.days.first().copied().zip(drawn.days.last().copied()))
        .flatten();
    let chosen = if view == View::Month { View::Day } else { view };
    let mini = MiniMonth::new("mini")
        .month(mini)
        .on_month_change(hand.hear(|app, month: &Day, _, _| app.mini.0 = *month))
        .value(day)
        .on_change(drawn.go(chosen))
        .today(drawn.zone.day_at(at))
        .week_start(prefs.week_start())
        .range(week)
        .marked(marked);
    let toggles = calendar_toggles(prefs, hand, window, cx);
    let side = SubNav::new("calendars")
        .label("Calendars")
        .child(col().gap(px(24.0)).child(mini).child(toggles));

    let grid = if t.phone {
        drawn.phone(at, window, cx)
    } else {
        drawn.wide(at)
    };
    row().size_full().items_stretch().child(side).child(
        col()
            .min_w_0()
            .flex_1()
            .child(bar)
            .child(col().flex_1().min_h_0().child(grid)),
    )
}
