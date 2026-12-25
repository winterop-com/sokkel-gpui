use gpui::{App, Window, div, prelude::*, px};
use sokkel_gpui::{Day, Stat, UptimeBar, UptimeDay, col, tokens};
use sokkel_gpui_charts::{KpiRow, Sparkline};

use crate::{Story, still};

/// Ninety days up to 18 November 2026, three of them not whole and the first ten not measured.
fn days() -> Vec<UptimeDay> {
    let today = Day::from_ymd(2026, 11, 18);
    let days = (0..90).map(|at| {
        let day = |uptime: f64| UptimeDay::new(today.plus(at - 89), uptime);
        match at {
            0..10 => UptimeDay::new(today.plus(at - 89), None),
            31 => day(0.9931).note("Slow answers from storage"),
            62 => day(0.971).note("The queue stood still"),
            74 => day(1.0).status("running").note("Moved to new disks"),
            _ => day(1.0),
        }
    });
    days.collect()
}

fn uptime(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    col()
        .gap(px(24.0))
        .child(
            div()
                .w(px(560.0))
                .child(UptimeBar::new("wide", "api, the last 90 days", days()).on_select(|_, _, _| {})),
        )
        .child(
            div()
                .w(px(200.0))
                .child(UptimeBar::new("narrow", "web, the last 90 days", days())),
        )
}

fn figures(window: &mut Window, cx: &mut App) -> KpiRow {
    let good = tokens(window, cx).color("good");
    let trend = Sparkline::new([4.0, 6.0, 5.0, 9.0, 7.0, 11.0, 8.0]).ink(good);
    KpiRow::new([
        Stat::new("open", "Open incidents", "2").note("1 critical"),
        Stat::new("requests", "Requests", "1,284").unit("/s").trend(trend),
        Stat::new("errors", "Errors", "0.4").unit("%").change("-0.2").good(true),
        Stat::new("latency", "Latency", "182")
            .unit("ms")
            .change("+12")
            .good(false),
        Stat::new("uptime", "Uptime", "99.91%").note("90 days"),
    ])
}

fn kpis(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    div().w_full().child(figures(window, cx))
}

fn scrolled(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    div().w_full().child(figures(window, cx).scroll_on_phone("figures"))
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("UptimeBar", "", (608.0, 210.0), |_, cx| still(cx, uptime))
            .act("hover", |stage| {
                let bars = stage.find("api, the last 90 days");
                stage.move_to(gpui::point(
                    bars.left() + bars.size.width * (62.5 / 90.0),
                    bars.center().y,
                ));
            })
            .act("keys", |stage| stage.keys("tab left left")),
        Story::new("KpiRow", "", (900.0, 170.0), |_, cx| still(cx, kpis)),
        Story::new("KpiRow", "phone", (390.0, 360.0), |_, cx| still(cx, kpis))
            .phone()
            .light_only(),
        Story::new("KpiRow", "phone scroll", (390.0, 120.0), |_, cx| still(cx, scrolled))
            .phone()
            .act("on", |stage| {
                let at = gpui::point(px(200.0), px(60.0));
                stage.scroll(at, gpui::point(px(-90.0), px(0.0)), Default::default());
            }),
    ]
}
