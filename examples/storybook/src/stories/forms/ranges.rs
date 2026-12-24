use gpui::{AnyView, App, Context, Render, Window, prelude::*, px};
use sokkel_gpui::{Day, DayTime, RangePreset, TimeRange, TimeRangePicker, row};

use crate::{Story, page, still};

fn day(text: &str) -> Day {
    Day::parse(text).expect("a day")
}

struct Ranges {
    value: TimeRange,
    open: bool,
    times: bool,
    limited: bool,
}

impl Render for Ranges {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let today = day("2026-11-16");
        let picker = TimeRangePicker::new("range")
            .value(self.value.clone())
            .today(today)
            .default_month(day("2026-10-01"))
            .default_open(self.open)
            .on_change(cx.listener(|this, value: &TimeRange, _, cx| {
                this.value = value.clone();
                cx.notify();
            }));
        let picker = if self.limited {
            let quarter = RangePreset::new("q3", "Third quarter").between(day("2026-07-01"), day("2026-09-30"));
            picker
                .presets(RangePreset::defaults().into_iter().chain([quarter]))
                .min(day("2026-10-05"))
                .max(day("2026-11-20"))
                .max_days(14)
        } else {
            picker
        };
        let times = TimeRange::Span {
            from: DayTime::new(day("2026-11-09"), "09:00"),
            to: DayTime::new(day("2026-11-12"), "17:30"),
        };
        page().child(
            row()
                .flex_wrap()
                .w_full()
                .justify_between()
                .gap(px(12.0))
                .child(
                    TimeRangePicker::new("times")
                        .value(times)
                        .today(today)
                        .times()
                        .twelve_hour()
                        .default_open(self.times),
                )
                .child(picker),
        )
    }
}

fn ranges(value: TimeRange, open: bool, limited: bool, cx: &mut App) -> AnyView {
    cx.new(|_| Ranges {
        value,
        open,
        times: false,
        limited,
    })
    .into()
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Time range picker", "Presets", (760.0, 480.0), |_, cx| {
            ranges(TimeRange::preset("7d"), false, false, cx)
        })
        .act("open", |s| s.click("Last 7 days"))
        .act("by key", |s| s.keys("tab tab enter tab tab")),
        Story::new("Time range picker", "Span", (760.0, 480.0), |_, cx| {
            ranges(TimeRange::days(day("2026-10-07"), day("2026-11-05")), true, false, cx)
        })
        .act("focused day", |s| s.keys("tab tab tab tab tab tab tab right down"))
        .act("applied", |s| {
            s.click("Tuesday, November 10, 2026");
            s.click("Apply");
        }),
        Story::new("Time range picker", "Times", (760.0, 520.0), |_, cx| {
            cx.new(|_| Ranges {
                value: TimeRange::preset("7d"),
                open: false,
                times: true,
                limited: false,
            })
            .into()
        }),
        Story::new("Time range picker", "Loading", (760.0, 480.0), |_, cx| {
            still(cx, |_, _| {
                row().w_full().justify_end().child(
                    TimeRangePicker::new("range")
                        .value(TimeRange::preset("7d"))
                        .loading(true)
                        .default_open(true),
                )
            })
        })
        .light_only(),
        Story::new("Time range picker", "Limits", (760.0, 480.0), |_, cx| {
            ranges(TimeRange::preset("24h"), false, true, cx)
        })
        .light_only()
        .act("first day", |s| {
            s.click("Last 24 hours");
            s.click("Wednesday, October 21, 2026");
        }),
        Story::new("Time range picker", "Narrow", (390.0, 320.0), |_, cx| {
            ranges(TimeRange::preset("7d"), false, false, cx)
        })
        .phone()
        .light_only()
        .act("open", |s| s.click("Last 7 days")),
    ]
}
