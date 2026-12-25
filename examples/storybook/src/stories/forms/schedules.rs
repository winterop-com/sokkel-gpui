//! A code that shapes itself, and a schedule read back in words.

use gpui::{Context, Render, SharedString, Window, prelude::*, px};
use sokkel_gpui::{CodeField, CronField, Fielded, Zone, col, row};

use crate::{Story, page, still};

/// 2026-11-06 01:30 UTC, a Friday.
const FROM: i64 = 1_793_928_600_000;
/// A day, and from half past one to nine.
const DAY: i64 = 86_400_000;
const NINE: i64 = 27_000_000;

struct Job {
    code: SharedString,
    schedule: SharedString,
}

impl Render for Job {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        page().child(
            col()
                .w(px(360.0))
                .gap(px(24.0))
                .child(
                    CodeField::new("code", "Code")
                        .value(self.code.clone())
                        .on_change(cx.listener(|this, code: &SharedString, _, cx| {
                            this.code = code.clone();
                            cx.notify();
                        })),
                )
                .child(
                    CronField::new("schedule", "Schedule")
                        .required(true)
                        .value(self.schedule.clone())
                        .from(FROM)
                        .zone(Zone::utc())
                        .count(3)
                        .placeholder("0 2 * * *")
                        .preset("Nightly", "0 2 * * *")
                        .preset("Weekdays", "0 2 * * 1-5")
                        .preset("Every hour", "0 * * * *")
                        .on_change(cx.listener(|this, schedule: &SharedString, _, cx| {
                            this.schedule = schedule.clone();
                            cx.notify();
                        })),
                ),
        )
    }
}

fn job(code: &'static str, schedule: &'static str) -> Job {
    Job {
        code: code.into(),
        schedule: schedule.into(),
    }
}

fn states() -> Story {
    Story::new("Cron field", "States", (860.0, 640.0), |_, cx| {
        still(cx, |_, _| {
            let field = |id: &'static str, label: &'static str, schedule: &'static str| {
                CronField::new(id, label)
                    .value(schedule)
                    .from(FROM)
                    .zone(Zone::utc())
                    .count(3)
            };
            let winter = Zone::fixed("Europe/Helsinki", 120);
            let side = |fields: [CronField; 3]| col().w(px(380.0)).gap(px(24.0)).children(fields);
            row()
                .items_start()
                .gap(px(32.0))
                .child(side([
                    field("server", "Read by the server", "0 9 L-3 * *")
                        .runs([21, 51].map(|day| FROM + day * DAY + NINE).to_vec())
                        .describe(|_, _| Some("At 09:00, three days before the end of the month".into())),
                    field("asking", "Being checked", "0 9 * * 5#2").runs_pending(true),
                    field("refused", "Refused", "* * * * *")
                        .count(0)
                        .invalid(SharedString::from("Runs at most once an hour")),
                ]))
                .child(side([
                    field("saved", "Saved, in a zone of its own", "0 6 1,15 * *")
                        .read_only(true)
                        .zone(winter),
                    field("never", "Never", "0 0 30 2 *"),
                    field("paused", "Paused", "*/15 9-17 * * 1-5").paused(true),
                ]))
        })
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Cron field", "With a code", (420.0, 480.0), |_, cx| {
            cx.new(|_| job("nightly-export", "0 2 * * 1-5")).into()
        })
        .act("wrong", |stage| {
            stage.click("Code");
            stage.type_text(" (old)");
            stage.click("Schedule");
            stage.type_text(" 7");
        })
        .act("left empty", |stage| {
            // only a window in front tells a field that it was left
            stage.activate();
            stage.click("Schedule");
            stage.keys("shift-home backspace tab");
        }),
        states(),
    ]
}
