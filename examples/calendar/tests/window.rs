//! What the calendar does in a window, with no picture taken.

use calendar::Calendar;
use calendar::data::{EventRow, Reply, When, zone_of};
use gpui::{Entity, point, px};
use sokkel_gpui::{Day, wall_clock};
use sokkel_gpui_testkit::{Test, run};
use tidevann_shared::Demo as _;
use tidevann_shared::shots::{Stage, put, stage};

/// 2026-12-03 08:30 UTC, half past nine in Oslo.
const NOW: i64 = 1_796_286_600_000;
const PLANNING: &str = "10:00 11:00, Planning, Room Fjord";
const FOCUS: &str = "09:30 12:00, Focus: export formats";

const TESTS: &[Test] = &[
    ("an address names a view and a day", addresses),
    ("the way through the days", steps),
    ("an event is made, and its guest answers", made),
    ("an event's details open, and it is changed", edited),
    ("an invitation is answered", replied),
    ("a series asks how far a move reaches", scoped),
    ("an event is deleted and put back", deleted),
    ("empty time makes an event there", dragged_out),
    ("whole days keep their days", whole_days),
    ("a calendar is hidden, and moved in the list", toggled),
    ("a search opens the event's day", searched),
    ("the settings are put back by their section", put_back),
];

fn main() {
    run(TESTS);
}

fn open(path: &str) -> (Stage, Entity<Calendar>) {
    let (mut stage, app) = stage::<Calendar>((1280.0, 1000.0), false, false, NOW, path);
    stage.activate();
    (stage, app)
}

fn look<R>(stage: &mut Stage, app: &Entity<Calendar>, read: impl FnOnce(&Calendar) -> R) -> R {
    stage.update(|_, cx| read(app.read(cx)))
}

fn path(stage: &mut Stage, app: &Entity<Calendar>) -> String {
    look(stage, app, |app| app.frame.path.join("/"))
}

fn event(stage: &mut Stage, app: &Entity<Calendar>, id: &str) -> Option<EventRow> {
    look(stage, app, |app| {
        app.book.rows().iter().find(|row| row.id == id).cloned()
    })
}

/// The event made last, and when it is in Oslo.
fn newest(stage: &mut Stage, app: &Entity<Calendar>) -> (EventRow, String) {
    let row = look(stage, app, |app| app.book.rows()[0].clone());
    let when = said(&row);
    (row, when)
}

fn said(row: &EventRow) -> String {
    let zone = zone_of("Europe/Oslo");
    match row.when {
        When::Timed { start, end } => format!("{} to {}", wall_clock(start, &zone), wall_clock(end, &zone)),
        When::Days { first, last } => format!("{first} to {last}"),
    }
}

/// Presses the last drawn of some named alike, as in a dialog over the button that opened it.
fn press_last(stage: &mut Stage, words: &str) {
    let named = stage.names();
    let button = named.iter().rfind(|(name, _)| name == words).expect("it is drawn");
    stage.press_at(button.1.center(), 1);
}

fn addresses() {
    let day = Day::from_ymd(2026, 12, 24);
    let (mut stage, app) = open("month/2026-12-24");
    let mut place = |path: &str| {
        put(&mut stage, &app, |app| app.go(path));
        let place = look(&mut stage, &app, |app| app.place(day));
        place.map(|(view, day)| format!("{} {day}", view.id()))
    };
    assert_eq!(place(""), Some("week 2026-12-24".into()));
    assert_eq!(place("agenda/2026-02-28"), Some("agenda 2026-02-28".into()));
    for nowhere in ["year", "day/2026-02-30", "week/2026-12-24/now"] {
        assert_eq!(place(nowhere), None);
    }
}

fn steps() {
    let (mut stage, app) = open("");
    stage.click("Next week");
    assert_eq!(path(&mut stage, &app), "week/2026-12-10");
    stage.click("Month");
    // the mini month's own turns only that
    stage.click("Previous month");
    assert_eq!(path(&mut stage, &app), "month/2026-12-10");
    press_last(&mut stage, "Previous month");
    assert_eq!(path(&mut stage, &app), "month/2026-11-10");
    stage.click("Today");
    assert_eq!(path(&mut stage, &app), "month/2026-12-03");
    stage.click("Agenda");
    stage.click("Next four weeks");
    assert_eq!(path(&mut stage, &app), "agenda/2026-12-31");
    // the rail goes back to the grid last shown
    put(&mut stage, &app, |app| app.go("agenda/2026-12-04"));
    let beside = stage.find("Agenda");
    let named = stage.names();
    let entry = named
        .iter()
        .rfind(|(name, at)| name == "Calendar" && at.left() < beside.right());
    let entry = entry.expect("the rail names it").1.center();
    stage.press_at(entry, 1);
    assert_eq!(path(&mut stage, &app), "month/2026-12-04");
}

fn made() {
    let (mut stage, app) = open("");
    stage.click("New event");
    stage.type_text("Go through the export numbers");
    stage.click("Invitees");
    stage.click("linus");
    stage.keys("escape");
    stage.click("Create");
    let (row, when) = newest(&mut stage, &app);
    assert_eq!(
        (row.title.as_str(), row.zone.as_str()),
        ("Go through the export numbers", "Europe/Oslo")
    );
    assert_eq!(when, "2026-12-03T10:00 to 2026-12-03T11:00");
    assert_eq!(
        (row.guests[0].name.as_str(), row.guests[0].reply),
        ("linus", Reply::Waiting)
    );
    assert!(
        stage
            .heard()
            .iter()
            .any(|words| words.contains("Go through the export numbers made"))
    );
    stage.update(|window, cx| {
        sokkel_gpui::set_now(Some(NOW + 4000), cx);
        app.update(cx, |app, cx| app.tick(window, cx));
    });
    stage.settle();
    assert_ne!(newest(&mut stage, &app).0.guests[0].reply, Reply::Waiting);
    assert!(stage.heard().iter().any(|words| words.starts_with("linus: ")));
}

fn edited() {
    let (mut stage, app) = open("");
    stage.click(FOCUS);
    assert!(stage.has("Edit") && stage.has("Delete"));
    stage.click("Edit");
    stage.keys("end");
    stage.type_text(" and names");
    stage.keys("enter");
    let row = event(&mut stage, &app, "focus").expect("the event is there");
    assert_eq!(row.title, "Focus: export formats and names");
    assert_eq!(said(&row), "2026-12-04T09:30 to 2026-12-04T12:00");
    assert!(!look(&mut stage, &app, |app| app.asked.is_some()));
}

fn replied() {
    let (mut stage, app) = open("");
    stage.click("11:00 12:00, Design review: harbor, Room Fjord");
    assert!(!stage.has("Edit"), "someone else's event");
    stage.click("No");
    let row = event(&mut stage, &app, "harbor-design").expect("the event is there");
    assert_eq!(row.reply_of("ada"), Some(Reply::No));
}

fn scoped() {
    let (mut stage, app) = open("");
    let from = stage.find(PLANNING).center();
    stage.drag(from, from + point(px(0.0), px(96.0)));
    assert!(look(&mut stage, &app, |app| app.asked.is_some()));
    assert_eq!(look(&mut stage, &app, |app| app.book.rows().len()), 23);
    stage.click("Save");
    let (row, when) = newest(&mut stage, &app);
    assert_eq!((row.title.as_str(), row.repeat), ("Planning", None));
    assert_eq!(when, "2026-11-30T12:00 to 2026-11-30T13:00");
    let series = event(&mut stage, &app, "planning").expect("the series is there");
    assert_eq!(series.skip, [Day::from_ymd(2026, 11, 30)]);
    // what others made stays where it is
    let from = stage
        .find("13:00 14:30, Incident review: nightly-export, Video call")
        .center();
    stage.drag(from, from + point(px(0.0), px(96.0)));
    let row = event(&mut stage, &app, "incident-review").expect("the event is there");
    assert_eq!(said(&row), "2026-12-02T13:00 to 2026-12-02T14:30");
}

fn deleted() {
    let (mut stage, app) = open("");
    stage.click(FOCUS);
    stage.click("Delete");
    assert_eq!(event(&mut stage, &app, "focus"), None);
    stage.click("Undo");
    assert!(event(&mut stage, &app, "focus").is_some());
    stage.click(PLANNING);
    stage.click("Delete");
    stage.click("All events");
    press_last(&mut stage, "Delete");
    assert_eq!(event(&mut stage, &app, "planning"), None);
}

fn dragged_out() {
    let (mut stage, app) = open("day/2026-12-06");
    let head = stage.find("Sunday, December 6");
    // an hour is 48 high; the day opens at eight
    let from = point(head.center().x, px(500.0));
    stage.drag(from, from + point(px(0.0), px(72.0)));
    stage.type_text("Row out");
    stage.keys("enter");
    let (row, _) = newest(&mut stage, &app);
    let When::Timed { start, end } = row.when else {
        panic!("it has hours");
    };
    assert_eq!((row.title.as_str(), end - start), ("Row out", 90 * 60_000));
}

fn whole_days() {
    let (mut stage, app) = open("");
    stage.click(FOCUS);
    stage.click("Edit");
    press_last(&mut stage, "All day");
    stage.click("Save");
    let row = event(&mut stage, &app, "focus").expect("the event is there");
    assert_eq!(said(&row), "2026-12-04 to 2026-12-04");
    stage.click("All day, Focus: export formats");
    stage.click("Edit");
    press_last(&mut stage, "All day");
    stage.click("Save");
    let row = event(&mut stage, &app, "focus").expect("the event is there");
    assert_eq!(said(&row), "2026-12-04T00:00 to 2026-12-04T01:00");
}

fn toggled() {
    let (mut stage, app) = open("");
    stage.click("harbor");
    assert!(!stage.has("11:00 12:00, Design review: harbor, Room Fjord"));
    let from = stage.find("Move larkspur").center();
    let to = stage.find("Move Team").center();
    stage.drag(from, to - point(px(0.0), px(12.0)));
    let order = look(&mut stage, &app, |app| app.prefs.order.clone());
    assert_eq!(order[0].id(), "larkspur");
    assert!(look(&mut stage, &app, |app| app.prefs.hidden.len() == 1));
}

fn searched() {
    let (mut stage, app) = open("");
    stage.click("Search events");
    stage.type_text("workshop");
    stage.advance(std::time::Duration::from_millis(300));
    stage.keys("enter");
    assert_eq!(path(&mut stage, &app), "day/2026-12-08");
    let open = look(&mut stage, &app, |app| app.open.clone());
    assert_eq!(open.as_deref(), Some("larkspur-workshop"));
}

fn put_back() {
    let (mut stage, app) = open("settings/hours");
    put(&mut stage, &app, |app| {
        app.prefs.day_start = 6;
        app.prefs.zone = "Asia/Tokyo".into();
        app.prefs.weekends = false;
    });
    stage.update(|_, cx| app.update(cx, |app, cx| app.reset_section("hours", cx)));
    let prefs = look(&mut stage, &app, |app| app.prefs.clone());
    assert_eq!(
        (prefs.day_start, prefs.zone.as_str(), prefs.weekends),
        (8, "Europe/Oslo", false)
    );
}
