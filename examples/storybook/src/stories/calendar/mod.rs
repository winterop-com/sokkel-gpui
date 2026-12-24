//! The parts that came with the calendar example.

use gpui::{AnyView, App, Context, IntoElement, Render, SharedString, Window, div, point, prelude::*, px};
use sokkel_gpui::dates::at_clock;
use sokkel_gpui::{
    Button, ButtonVariant, CalendarChange, CalendarEvent, CalendarSlot, ControlSize, Day, DayAgenda, DayStrip,
    EventDetails, EventPerson, EventReply, KindColor, MonthGrid, Segment, Segmented, Toolbar, ToolbarItem,
    ToolbarTitle, WeekGrid, WeekStart, WorkingHours, Zone, col, icons, popup_surface, row, tokens, week_of,
};
use sokkel_gpui_testkit::Stage;

use crate::{Story, page, still};

/// Thursday 3 December 2026 at 14:30.
const NOW: i64 = 1_796_308_200_000;

fn today() -> Day {
    Day::from_ymd(2026, 12, 3)
}

fn events() -> Vec<CalendarEvent> {
    let at = |days: i32, hour: i64, minute: i64| at_clock(today().plus(days), hour * 60 + minute, &Zone::utc());
    let timed = |id, title, days, (from, to): ((i64, i64), (i64, i64))| {
        CalendarEvent::new(id, title, at(days, from.0, from.1), at(days, to.0, to.1))
    };
    let whole = |id, title, from, to| CalendarEvent::new(id, title, at(from, 0, 0), at(to, 0, 0)).all_day();
    vec![
        whole("on-call", "Linus on call", -3, 3).color(KindColor::Pink),
        whole("freeze", "Change freeze", 0, 1).color(KindColor::Violet),
        timed("standup", "Morning watch", 0, ((9, 0), (9, 15))).color(KindColor::Green),
        timed("cutover", "Harbor cutover", 0, ((13, 0), (15, 30)))
            .detail("Room Fjord")
            .color(KindColor::Violet),
        timed("review", "Run review", 0, ((14, 0), (15, 0))).detail("Room Skerry"),
        timed("index", "Rebuild the index of larkspur", 0, ((15, 0), (16, 30))).color(KindColor::Teal),
        timed("budget", "Budget", 1, ((10, 0), (11, 0))).muted(),
        CalendarEvent::new("rebuild", "Rebuild index", at(-1, 22, 0), at(0, 2, 0)).color(KindColor::Teal),
        timed("plan", "Plan the month", -3, ((9, 0), (11, 0)))
            .detail("Room Fjord")
            .color(KindColor::Green),
        timed("retro", "Look back on the week", 1, ((14, 0), (15, 0))).color(KindColor::Jade),
        timed("tide", "Tide tables", 12, ((11, 0), (12, 0))),
        timed("harbor", "Harbor walk", 12, ((13, 0), (14, 0))).color(KindColor::Violet),
        timed("supper", "Supper", 12, ((18, 0), (21, 0))).color(KindColor::Green),
        timed("late", "Late watch", 12, ((22, 0), (23, 0))).color(KindColor::Pink),
    ]
}

fn details(event: &CalendarEvent) -> EventDetails {
    let who = |name: &'static str, reply| EventPerson::new(name).reply(reply);
    EventDetails::new(event)
        .fact(icons::CALENDAR, "Harbor")
        .location(SharedString::from("Room Fjord"))
        .people([
            who("Grace Lind", EventReply::Tentative),
            who("Linus Dahl", EventReply::Unanswered),
            who("Ada Berg", EventReply::Accepted).organizer(),
            who("Margaret Holm", EventReply::Declined),
        ])
}

/// A calendar that keeps what is done to its events.
struct Kept {
    events: Vec<CalendarEvent>,
    open: Option<SharedString>,
    month: bool,
    zones: bool,
}

impl Kept {
    fn change(&mut self, change: &CalendarChange, _: &mut Window, cx: &mut Context<Self>) {
        for event in self.events.iter_mut().filter(|event| event.id == change.id) {
            (event.start, event.end) = (change.start, change.end);
        }
        cx.notify();
    }

    fn create(&mut self, slot: &CalendarSlot, _: &mut Window, cx: &mut Context<Self>) {
        let made = CalendarEvent::new("made", "New event", slot.start, slot.end);
        self.events.push(if slot.all_day { made.all_day() } else { made });
        cx.notify();
    }
}

impl Render for Kept {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = cx.listener(|this, open: &Option<SharedString>, _, cx| {
            this.open = open.clone();
            cx.notify();
        });
        let grid = if self.month {
            MonthGrid::new("month", today().month(), self.events.clone())
                .zone(Zone::utc())
                .now(NOW)
                .detail(|event, _, _| details(event))
                .open(self.open.clone())
                .on_open_change(open)
                .on_select_day(|_, _, _| {})
                .on_move(cx.listener(Self::change))
                .on_resize(cx.listener(Self::change))
                .on_create(cx.listener(Self::create))
                .into_any_element()
        } else {
            let grid = WeekGrid::new("week", week_of(today(), WeekStart::Monday), self.events.clone())
                .zone(Zone::utc())
                .now(NOW)
                .scroll_to_hour(8.0)
                .detail(|event, _, _| details(event))
                .open(self.open.clone())
                .on_open_change(open)
                .on_select_day(|_, _, _| {})
                .on_move(cx.listener(Self::change))
                .on_resize(cx.listener(Self::change))
                .on_create(cx.listener(Self::create));
            if self.zones {
                grid.working_hours(WorkingHours::new(9.0, 16.5))
                    .zone_label("Oslo")
                    .second_zone("New York", Zone::fixed("new-york", -360))
                    .into_any_element()
            } else {
                grid.into_any_element()
            }
        };
        page().child(grid)
    }
}

fn calendar(month: bool, zones: bool, cx: &mut App) -> AnyView {
    cx.new(|_| Kept {
        events: events(),
        open: None,
        month,
        zones,
    })
    .into()
}

const CUTOVER: &str = "13:00 15:30, Harbor cutover, Room Fjord";

/// Holds an event, or an empty hour, `by` further.
fn hold(stage: &mut Stage, name: &str, by: (f32, f32)) {
    let at = stage.find(name).center();
    stage.drag_and_hold(at, at + point(px(by.0), px(by.1)));
}

fn list(phone: bool) -> Story {
    let size = if phone { (390.0, 420.0) } else { (520.0, 420.0) };
    let story = Story::new("DayAgenda", if phone { "Phone" } else { "" }, size, |_, cx| {
        still(cx, |_, _| {
            let strip = DayStrip::new("days", week_of(today(), WeekStart::Monday))
                .value(today().plus(1))
                .today(today());
            let list = DayAgenda::new("list", today(), events())
                .zone(Zone::utc())
                .now(NOW)
                .detail(|event, _, _| details(event));
            col().w_full().gap(px(12.0)).child(strip).child(list)
        })
    });
    if phone { story.phone().light_only() } else { story }
}

/// The tools over a calendar, and over a list whose tools stand in one room with its title.
fn titled(cx: &mut App) -> AnyView {
    still(cx, |window, cx| {
        let t = tokens(window, cx);
        let act = |id, label, icon| ToolbarItem::new(id, label, |_, _| {}).icon(icon);
        let new = act("new", "New event", icons::PLUS);
        let views = Segmented::new(
            "views",
            "View",
            [Segment::new("week", "Week"), Segment::new("month", "Month")],
        );
        let month = Toolbar::new("month", [])
            .pane()
            .child(Button::new("today", "Today").outline().size(ControlSize::Sm))
            .child(ToolbarTitle::new("December 2026").level(1))
            .primary(if t.phone { new.face("New") } else { new })
            .end(views.value(SharedString::from("month")));
        let tools = [
            act("copy", "Duplicate", icons::COPY),
            act("edit", "Edit", icons::PENCIL),
            act("delete", "Delete", icons::TRASH_2),
        ];
        let list = Toolbar::new("list", tools)
            .pane()
            .title(ToolbarTitle::new("Harbor cutover"))
            .end("8 events");
        col().w_full().child(month).child(list)
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("ToolbarTitle", "", (760.0, 130.0), |_, cx| titled(cx)),
        Story::new("ToolbarTitle", "Phone", (390.0, 260.0), |_, cx| titled(cx))
            .phone()
            .light_only(),
        Story::new("WeekGrid", "", (980.0, 620.0), |_, cx| calendar(false, false, cx))
            .act("open", |s| s.click(CUTOVER))
            .act("focus", |s| {
                s.click(CUTOVER);
                s.keys("escape shift-tab tab");
            })
            .act("dragging", |s| hold(s, CUTOVER, (-250.0, -70.0)))
            .act("resizing", |s| {
                let block = s.find(CUTOVER);
                let end = point(block.center().x, block.bottom() - px(2.0));
                s.drag_and_hold(end, end + point(px(0.0), px(60.0)));
            })
            .act("drawing", |s| {
                let head = s.find("Saturday, December 5").center();
                let from = head + point(px(0.0), px(200.0));
                s.drag_and_hold(from, from + point(px(0.0), px(80.0)));
            })
            .act("drawing_days", |s| hold(s, "All day", (90.0, 4.0))),
        Story::new("WeekGrid", "Two zones", (980.0, 620.0), |_, cx| {
            calendar(false, true, cx)
        }),
        Story::new("MonthGrid", "", (980.0, 700.0), |_, cx| calendar(true, false, cx))
            .act("dragging", |s| hold(s, "11:00 12:00, Tide tables", (240.0, 100.0)))
            .act("drawing", |s| hold(s, "Saturday, December 19", (130.0, 0.0)))
            .act("open", |s| s.click("11:00 12:00, Tide tables")),
        Story::new("MonthGrid", "Phone", (390.0, 420.0), |_, cx| {
            still(cx, |_, _| {
                col().w_full().flex_1().child(
                    MonthGrid::new("month", today().month(), events())
                        .zone(Zone::utc())
                        .now(NOW)
                        .selected(today().plus(12))
                        .on_select_day(|_, _, _| {}),
                )
            })
        })
        .phone(),
        list(false),
        list(true),
        Story::new("EventDetails", "", (720.0, 470.0), |_, cx| {
            still(cx, |window, cx| {
                let t = tokens(window, cx);
                let card = || popup_surface(&t).flex_none().w(px(320.0)).p(px(14.0));
                let all = events();
                let asked = details(&all[3])
                    .notes(SharedString::from(
                        "The scheduler stops first; grace starts it again once the archive has answered twice.",
                    ))
                    .reply(EventReply::Tentative)
                    .on_reply(|_, _, _| {});
                let away = EventDetails::new(&all[0])
                    .code()
                    .people(["Ada Berg", "Grace Lind", "Linus Dahl", "Margaret Holm"].map(EventPerson::new))
                    .people_shown(3)
                    .action(
                        Button::new("edit", "Edit")
                            .variant(ButtonVariant::Outline)
                            .size(ControlSize::Sm),
                    );
                row()
                    .items_start()
                    .gap(px(24.0))
                    .child(card().child(asked))
                    .child(card().child(away))
                    .child(div())
            })
        }),
    ]
}
