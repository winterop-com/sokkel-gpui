use gpui::{AnyView, App, Context, Render, SharedString, Window, prelude::*, px};
use sokkel_gpui::{ControlSize, DateField, Day, Fielded, TimeField, Typed, WeekStart, col, row};

use crate::{Story, page};

fn day(text: &str) -> Option<Day> {
    Some(Day::parse(text).expect("a day"))
}

struct Dates {
    due: Option<Day>,
    late: Option<Day>,
    open: bool,
}

impl Render for Dates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let today = day("2026-11-16").expect("a day");
        let column = || col().flex_1().min_w_0().gap(px(20.0));
        let due = DateField::new("due", "Due")
            .hint("YYYY-MM-DD")
            .help("When the export has to be there.")
            .today(today)
            .value(self.due)
            .default_open(self.open)
            .on_change(cx.listener(|this, value: &Option<Day>, _, cx| {
                this.due = *value;
                cx.notify();
            }));
        let late = DateField::new("late", "First run")
            .format("DD.MM.YYYY")
            .required(true)
            .today(today)
            .min(day("2026-11-10"))
            .max(day("2026-12-04"))
            .value(self.late)
            .on_change(cx.listener(|this, value: &Option<Day>, _, cx| {
                this.late = *value;
                cx.notify();
            }));
        page().child(
            row()
                .w_full()
                .items_start()
                .gap(px(24.0))
                .child(column().child(due).child(DateField::new("empty", "Ended").today(today)))
                .child(
                    column().child(late).child(
                        DateField::new("us", "Shipped")
                            .format("MM/DD/YYYY")
                            .week_start(WeekStart::Sunday)
                            .value(day("2026-11-05"))
                            .read_only(true),
                    ),
                )
                .child(
                    column()
                        .child(DateField::new("off", "Closed").value(day("2026-11-05")).disabled(true))
                        .child(
                            DateField::new("small", "In a row")
                                .hide_label()
                                .size(ControlSize::Sm)
                                .value(day("2026-11-05")),
                        ),
                ),
        )
    }
}

struct Times {
    start: Option<SharedString>,
    end: Option<SharedString>,
    open: bool,
}

impl Render for Times {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let column = || col().flex_1().min_w_0().gap(px(20.0));
        let start = TimeField::new("start", "Starts")
            .zone("Oslo")
            .value(self.start.clone())
            .default_open(self.open)
            .on_change(cx.listener(|this, value: &Option<SharedString>, _, cx| {
                this.start = value.clone();
                cx.notify();
            }));
        let end = TimeField::new("end", "Ends")
            .value(self.end.clone())
            .on_change(cx.listener(|this, value: &Option<SharedString>, _, cx| {
                this.end = value.clone();
                cx.notify();
            }));
        page().child(
            row()
                .w_full()
                .items_start()
                .gap(px(24.0))
                .child(column().child(start).child(end))
                .child(
                    column()
                        .child(
                            TimeField::new("late", "Backup")
                                .twelve_hour()
                                .min(SharedString::from("01:00"))
                                .max(SharedString::from("05:00"))
                                .value(SharedString::from("06:15")),
                        )
                        .child(
                            TimeField::new("seconds", "Cut")
                                .seconds()
                                .mono()
                                .value(SharedString::from("14:30:05")),
                        ),
                )
                .child(
                    column()
                        .child(
                            TimeField::new("off", "Closed")
                                .value(SharedString::from("17:00"))
                                .disabled(true),
                        )
                        .child(TimeField::new("none", "Reopens").twelve_hour().required(true)),
                ),
        )
    }
}

pub fn stories() -> Vec<Story> {
    fn dates(open: bool, cx: &mut App) -> AnyView {
        cx.new(|_| Dates {
            due: day("2026-11-05"),
            late: day("2026-12-24"),
            open,
        })
        .into()
    }
    fn times(open: bool, cx: &mut App) -> AnyView {
        cx.new(|_| Times {
            start: Some("09:15".into()),
            end: None,
            open,
        })
        .into()
    }
    vec![
        Story::new("Date field", "States", (760.0, 480.0), |_, cx| dates(false, cx))
            .act("unreadable", |s| {
                s.activate();
                s.click("Ended");
                s.type_text("friday");
                s.keys("tab tab tab");
            })
            .act("limits", |s| {
                s.keys("tab tab tab tab tab tab tab");
                s.keys("enter");
            })
            .act("alt down", |s| s.keys("tab alt-down"))
            .act("over", |s| s.click("Enter 04.12.2026 or earlier")),
        Story::new("Date field", "Calendar", (760.0, 480.0), |_, cx| dates(true, cx))
            .act("picked", |s| s.click("Tuesday, November 17, 2026"))
            .act("by key", |s| s.keys("right down pagedown")),
        Story::new("Time field", "States", (760.0, 480.0), |_, cx| times(false, cx))
            .act("typed", |s| {
                s.activate();
                s.click("Ends");
                s.type_text("930");
                s.keys("tab tab tab");
            })
            .act("limits", |s| {
                s.click("Backup");
                s.keys("tab tab enter down");
            })
            .act("alt down", |s| s.keys("tab alt-down")),
        Story::new("Time field", "List", (760.0, 480.0), |_, cx| times(true, cx))
            .act("by key", |s| s.keys("down down")),
        Story::new("Date field", "Phone", (390.0, 560.0), |_, cx| {
            let field = |_: &mut Window, _: &mut App| {
                DateField::new("due", "Due")
                    .today(day("2026-11-16").expect("a day"))
                    .value(day("2026-11-05"))
                    .default_open(true)
            };
            crate::still(cx, field)
        })
        .phone()
        .light_only(),
    ]
}
