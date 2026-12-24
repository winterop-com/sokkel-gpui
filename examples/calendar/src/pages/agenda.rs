//! The days ahead as one list, from the chosen day: four weeks at a time, each day with something
//! on it under its own head. A search looks through the coming year instead.

use std::rc::Rc;

use gpui::{Context, IntoElement, SharedString, Window, prelude::*};
use sokkel_gpui::dates::day_words;
use sokkel_gpui::{
    Agenda, CalendarEvent, Day, PageState, SearchField, ShellPage, col, events_on, locale, now, scroll_area, tokens,
};

use super::tools;
use crate::app::{Calendar, Hand};
use crate::data::EventRow;
use crate::parts::detail;
use crate::prefs::View;
use crate::shown::{matches, shown};

/// The days listed at once, and those a search looks through.
const SPAN: i32 = 28;
const SEARCH_SPAN: i32 = 365;

pub fn draw(
    app: &Calendar,
    day: Day,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Calendar>,
) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let (prefs, zone) = (&app.prefs, app.zone());
    let query = app.query.read(cx).value().trim().to_owned();
    let searching = !query.is_empty();
    let span = if searching { SEARCH_SPAN } else { SPAN };
    let last = day.plus(span - 1);
    let rows: Vec<&EventRow> = app
        .book
        .rows()
        .iter()
        .filter(|row| !searching || matches(row, &query))
        .collect();
    let list = shown(rows, &prefs.hidden, day, last, &zone);
    let events: Rc<Vec<CalendarEvent>> = Rc::new(list.iter().map(|one| one.event.clone()).collect());
    let days = (0..span).map(|at| day.plus(at));

    let say = |day, skeleton| day_words(day, skeleton, locale(cx));
    let title = match (searching, t.phone) {
        (_, true) => format!("From {}", say(day, "MMMd")),
        (true, false) => format!("From {}", say(day, "MMMMdyyyy")),
        (false, false) => format!("{} - {}", say(day, "MMMd"), say(last, "MMMdyyyy")),
    };
    let steps = [day.plus(-SPAN), day.plus(SPAN)];
    let bar = tools(View::Agenda, "four weeks", steps, title, hand, &t)
        .search(SearchField::new(&app.query).label("Search the agenda").shortcut(false));
    let page = if days.clone().all(|day| events_on(&events, day, &zone).is_empty()) {
        let words = if searching {
            format!("Nothing in the coming year matches \"{query}\".")
        } else {
            "Nothing in these four weeks.".to_owned()
        };
        PageState::empty("empty", words).into_any_element()
    } else {
        Agenda::new("agenda", days, events)
            .now(now(cx))
            .zone(zone.clone())
            .detail(detail(Rc::new(list), prefs, zone, hand))
            .open(app.open.clone())
            .on_open_change(hand.hear(|app, open: &Option<SharedString>, _, _| app.open.clone_from(open)))
            .into_any_element()
    };
    let page = ShellPage::new().child(page);
    let page = scroll_area("days", window, cx, |area| area.child(page));
    col().size_full().child(bar).child(page.flex_1().min_h_0())
}
