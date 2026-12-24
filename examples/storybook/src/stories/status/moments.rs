use gpui::{AnyView, App, Context, Render, SharedString, Window, prelude::*, px};
use sokkel_gpui::dates::Zone;
use sokkel_gpui::{DateTimeField, Day, Typed, col, row};

use crate::{Story, page};

/// 9:00 on 18 November 2026.
const NOW: i64 = 1_794_992_400_000;
const HOUR: i64 = 3_600_000;

struct Planned {
    from: Option<i64>,
    open: bool,
}

impl Render for Planned {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let column = || col().flex_1().min_w_0().gap(px(20.0));
        let today = Day::from_ymd(2026, 11, 18);
        let from = DateTimeField::new("from", "Starts")
            .instant(
                Zone::utc(),
                self.from,
                cx.listener(|this, from: &Option<i64>, _, cx| {
                    this.from = *from;
                    cx.notify();
                }),
            )
            .min(SharedString::from("2026-11-18T09:15"))
            .today(today)
            .zone("UTC")
            .default_open(self.open);
        let late = DateTimeField::new("late", "Ends")
            .format("DD.MM.YYYY")
            .min(SharedString::from("2026-11-18T09:15"))
            .value(SharedString::from("2026-11-16T10:00"))
            .today(today);
        page().child(
            row()
                .w_full()
                .items_start()
                .gap(px(24.0))
                .child(column().child(from).child(DateTimeField::new("none", "Ended")))
                .child(
                    column().child(late).child(
                        DateTimeField::new("half", "Reopens")
                            .twelve_hour()
                            .value(SharedString::from("2026-11-20T14:30")),
                    ),
                ),
        )
    }
}

fn window(open: bool, cx: &mut App) -> AnyView {
    cx.new(|_| Planned {
        from: Some(NOW + 17 * HOUR),
        open,
    })
    .into()
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("DateTimeField", "", (680.0, 220.0), |_, cx| window(false, cx)).act("unreadable", |stage| {
            stage.activate();
            stage.click("Starts");
            stage.keys("cmd-a");
            stage.type_text("tomorrow");
            stage.keys("tab tab tab");
        }),
        Story::new("DateTimeField", "open", (680.0, 420.0), |_, cx| window(true, cx))
            .act("today", |stage| stage.click("Wednesday, November 18, 2026")),
    ]
}
