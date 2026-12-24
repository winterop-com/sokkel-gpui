use gpui::{SharedString, div, point, prelude::*, px};
use sokkel_gpui::dates::at_clock;
use sokkel_gpui::{
    CalendarChange, CalendarEvent, CalendarSlot, Day, MonthGrid, WeekGrid, WeekStart, Zone, col, week_of,
};
use sokkel_gpui_testkit::Stage;

use crate::{Held, Test, stage};

pub const TESTS: &[Test] = &[
    ("calendar: an event is dragged", an_event_is_dragged),
    ("calendar: an end is dragged", an_end_is_dragged),
    ("calendar: escape puts an event back", escape_puts_an_event_back),
    ("calendar: empty time makes an event", empty_time_makes_an_event),
    ("calendar: the keys move an event", the_keys_move_an_event),
    ("calendar: some events stay", some_events_stay),
    ("calendar: a month is changed by days", a_month_is_changed_by_days),
    ("calendar: a press opens and hears", a_press_opens_and_hears),
];

/// What an app hears of a calendar of two events.
#[derive(Default)]
struct Heard {
    changes: Vec<(&'static str, CalendarChange)>,
    slots: Vec<CalendarSlot>,
    pressed: Vec<SharedString>,
    locked: bool,
}

type View = gpui::Entity<Held<Heard>>;

const THURSDAY: Day = Day(20_790);
const REVIEW: &str = "10:00 11:00, Run review";
const FREEZE: &str = "All day, Change freeze";

fn at(day: i32, hour: i64, minute: i64) -> i64 {
    at_clock(THURSDAY.plus(day), hour * 60 + minute, &Zone::utc())
}

fn events() -> Vec<CalendarEvent> {
    vec![
        CalendarEvent::new("review", "Run review", at(0, 10, 0), at(0, 11, 0)),
        CalendarEvent::new("freeze", "Change freeze", at(-1, 0, 0), at(0, 0, 0)).all_day(),
    ]
}

/// A week, or its month, that keeps its events as they are and what it is told.
fn calendar(month: bool, locked: bool) -> (Stage, View) {
    let heard = Heard {
        locked,
        ..Heard::default()
    };
    stage(heard, move |heard: &Heard, _, cx| {
        let locked = heard.locked;
        let moved =
            cx.listener(|held, change: &CalendarChange, _, _| held.state.changes.push(("moved", change.clone())));
        let resized =
            cx.listener(|held, change: &CalendarChange, _, _| held.state.changes.push(("resized", change.clone())));
        let made = cx.listener(|held, slot: &CalendarSlot, _, _| held.state.slots.push(*slot));
        let pressed = cx.listener(|held, event: &CalendarEvent, _, _| held.state.pressed.push(event.id.clone()));
        let may = move |event: &CalendarEvent| !locked || event.all_day;
        let grid = if month {
            MonthGrid::new("month", THURSDAY.month(), events())
                .zone(Zone::utc())
                .on_move(moved)
                .on_resize(resized)
                .on_create(made)
                .on_select(pressed)
                .can_change(may)
                .into_any_element()
        } else {
            WeekGrid::new("week", week_of(THURSDAY, WeekStart::Monday), events())
                .zone(Zone::utc())
                .scroll_to_hour(8.0)
                .detail(|event, _, _| div().child(format!("About {}", event.title)))
                .on_move(moved)
                .on_resize(resized)
                .on_create(made)
                .on_select(pressed)
                .can_change(may)
                .into_any_element()
        };
        col().size_full().child(grid)
    })
}

fn changes(stage: &mut Stage, view: &View) -> Vec<(&'static str, i64, i64)> {
    stage.update(|_, cx| {
        let changes = &view.read(cx).state.changes;
        changes
            .iter()
            .map(|(what, change)| (*what, change.start, change.end))
            .collect()
    })
}

fn slots(stage: &mut Stage, view: &View) -> Vec<(i64, i64, bool)> {
    stage.update(|_, cx| {
        let slots = &view.read(cx).state.slots;
        slots.iter().map(|slot| (slot.start, slot.end, slot.all_day)).collect()
    })
}

fn pressed(stage: &mut Stage, view: &View) -> Vec<String> {
    stage.update(|_, cx| view.read(cx).state.pressed.iter().map(ToString::to_string).collect())
}

/// How wide a day of the grid is.
fn day_width(stage: &mut Stage) -> gpui::Pixels {
    stage.find("Thursday, December 3").size.width
}

fn an_event_is_dragged() {
    let (mut stage, view) = calendar(false, false);
    let (from, day) = (stage.find(REVIEW).center(), day_width(&mut stage));
    // a day on and an hour and a quarter later, the pointer a little short of it
    stage.drag(from, from + point(day, px(58.0)));
    assert_eq!(changes(&mut stage, &view), [("moved", at(1, 11, 15), at(1, 12, 15))]);
    assert!(pressed(&mut stage, &view).is_empty(), "a drag is no press");
    let bar = stage.find(FREEZE).center() + point(px(12.0), px(0.0));
    stage.drag(bar, bar - point(day, px(0.0)));
    assert_eq!(changes(&mut stage, &view)[1], ("moved", at(-2, 0, 0), at(-1, 0, 0)));
    // let go beside every day
    stage.drag(from, point(px(10.0), from.y));
    assert_eq!(changes(&mut stage, &view).len(), 2);
}

fn an_end_is_dragged() {
    let (mut stage, view) = calendar(false, false);
    let block = stage.find(REVIEW);
    let end = point(block.center().x, block.bottom() - px(2.0));
    stage.drag(end, end + point(px(0.0), px(24.0)));
    stage.drag(end, end - point(px(0.0), px(90.0)));
    let bar = stage.find(FREEZE);
    let last = point(bar.right() - px(2.0), bar.center().y);
    let day = day_width(&mut stage);
    stage.drag(last, last + point(day, px(0.0)));
    let wanted = [
        ("resized", at(0, 10, 0), at(0, 11, 30)),
        ("resized", at(0, 10, 0), at(0, 10, 15)),
        ("resized", at(-1, 0, 0), at(1, 0, 0)),
    ];
    assert_eq!(changes(&mut stage, &view), wanted);
    assert!(slots(&mut stage, &view).is_empty());
}

fn escape_puts_an_event_back() {
    let (mut stage, view) = calendar(false, false);
    let from = stage.find(REVIEW).center();
    stage.drag_and_hold(from, from + point(px(0.0), px(96.0)));
    stage.keys("escape");
    stage.let_go();
    assert!(changes(&mut stage, &view).is_empty());
    let empty = stage.find("Friday, December 4").center();
    stage.drag_and_hold(empty, empty + point(px(0.0), px(96.0)));
    stage.keys("escape");
    stage.let_go();
    assert!(slots(&mut stage, &view).is_empty(), "nor is anything made");
    stage.press_at(empty, 1);
    assert_eq!(slots(&mut stage, &view).len(), 1, "the next press is one again");
}

fn empty_time_makes_an_event() {
    let (mut stage, view) = calendar(false, false);
    // the day's own box begins at its midnight, scrolled out above
    let day = stage.find("Friday, December 4");
    let hour = |hour: f32| point(day.center().x, day.top() + day.size.height * (hour / 24.0));
    stage.press_at(hour(12.4), 1);
    stage.drag(hour(13.1), hour(14.6));
    stage.drag(hour(13.1), hour(12.5));
    let strip = stage.find("All day");
    let across = |day: f32| point(strip.left() + strip.size.width * ((day + 0.5) / 7.0), strip.center().y);
    stage.press_at(across(5.0), 1);
    stage.drag(across(6.0), across(4.0));
    let wanted = [
        (at(1, 12, 15), at(1, 13, 15), false),
        (at(1, 13, 0), at(1, 14, 30), false),
        (at(1, 12, 30), at(1, 13, 15), false),
        (at(2, 0, 0), at(2, 0, 0), true),
        (at(1, 0, 0), at(3, 0, 0), true),
    ];
    assert_eq!(slots(&mut stage, &view), wanted);
    assert!(changes(&mut stage, &view).is_empty());
}

fn the_keys_move_an_event() {
    let (mut stage, view) = calendar(false, false);
    stage.click(REVIEW);
    stage.keys("escape");
    stage.keys("alt-down alt-shift-down alt-left");
    let wanted = [
        ("moved", at(0, 10, 15), at(0, 11, 15)),
        ("resized", at(0, 10, 0), at(0, 11, 15)),
        ("moved", at(-1, 10, 0), at(-1, 11, 0)),
    ];
    assert_eq!(changes(&mut stage, &view), wanted);
    let said = stage.heard();
    assert!(
        said.contains(&"Run review: Wed, Dec 2, 10:00 to 11:00".to_owned()),
        "{said:?}"
    );
}

fn some_events_stay() {
    let (mut stage, view) = calendar(false, true);
    let from = stage.find(REVIEW).center();
    stage.drag(from, from + point(px(0.0), px(96.0)));
    stage.click(REVIEW);
    stage.keys("escape alt-down");
    assert!(changes(&mut stage, &view).is_empty() && slots(&mut stage, &view).is_empty());
}

fn a_month_is_changed_by_days() {
    let (mut stage, view) = calendar(true, false);
    let from = stage.find(REVIEW).center();
    let cell = |stage: &mut Stage, name| stage.find(name).center();
    let friday = cell(&mut stage, "Friday, December 11");
    stage.drag(from, friday);
    let (saturday, monday) = (
        cell(&mut stage, "Saturday, December 19"),
        cell(&mut stage, "Monday, December 21"),
    );
    stage.press_at(saturday, 1);
    stage.drag(monday, saturday);
    stage.click(REVIEW);
    stage.keys("alt-up alt-shift-right");
    let wanted = [
        ("moved", at(8, 10, 0), at(8, 11, 0)),
        ("moved", at(-7, 10, 0), at(-7, 11, 0)),
        ("resized", at(0, 10, 0), at(1, 11, 0)),
    ];
    assert_eq!(changes(&mut stage, &view), wanted);
    let made = [(at(16, 0, 0), at(16, 0, 0), true), (at(16, 0, 0), at(18, 0, 0), true)];
    assert_eq!(slots(&mut stage, &view), made);
}

fn a_press_opens_and_hears() {
    let (mut stage, view) = calendar(false, false);
    stage.click(REVIEW);
    assert_eq!(pressed(&mut stage, &view), ["review"]);
    let empty = stage.find("Friday, December 4").center();
    stage.press_at(empty, 1);
    assert!(changes(&mut stage, &view).is_empty());
}
