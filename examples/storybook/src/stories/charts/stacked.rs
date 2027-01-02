//! Panels stacked on one shared axis: linked panels and candlesticks.

use gpui::{Modifiers, prelude::*, px};
use sokkel_gpui_charts::data::{Cell, Row};
use sokkel_gpui_charts::{ChartKind, ChartMark, ChartSpec, LinkedPanel, Ohlc, PanelMark, Zoom};

use super::{at, board, panel};
use crate::{Story, still};

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Chart", "Linked", (1040.0, 484.0), |_, cx| {
            still(cx, |_, _| linked(None))
        })
        .act("hover", |s| s.move_to(at(500.0, 160.0)))
        .act("dragged", |s| s.drag(at(500.0, 160.0), at(700.0, 160.0)))
        .act("handle", |s| s.drag_and_hold(at(358.0, 401.0), at(200.0, 401.0)))
        .act("zoomed", |s| {
            s.scroll(
                at(700.0, 160.0),
                at(0.0, 120.0),
                Modifiers {
                    control: true,
                    ..Modifiers::default()
                },
            )
        }),
        Story::new("Chart", "Linked marks", (1040.0, 484.0), |_, cx| {
            still(cx, |_, _| linked(Some(17)))
        }),
        Story::new("Chart", "Candlestick", (1040.0, 736.0), |_, cx| {
            still(cx, |_, _| candles())
        })
        .act("hover", |s| s.move_to(at(500.0, 160.0))),
    ]
}

const DAYS: usize = 30;

/// A figure that wanders but always reads the same, from a few whole numbers.
fn wander(a: usize, spread: f64) -> f64 {
    ((a as f64 * 1.7).sin() + (a as f64 * 0.45).cos()) * spread
}

fn day(d: usize) -> String {
    format!("Oct {}", d + 1)
}

/// A day of the nightly export: its runs, how long the slowest took, and the runs that failed.
fn exports() -> Vec<Row> {
    (0..DAYS)
        .map(|d| {
            let weekend = if (d + 2) % 7 >= 5 { 0.6 } else { 1.0 };
            Row::of([
                ("day", Cell::from(day(d))),
                ("runs", Cell::Number((40.0 * weekend + wander(d, 6.0)).round())),
                (
                    "duration",
                    Cell::Number((210.0 + wander(d + 3, 30.0) + d as f64).round()),
                ),
                ("failed", Cell::Number((2.0 + wander(d + 7, 2.0)).max(0.0).round())),
            ])
        })
        .collect()
}

/// The queue's depth read every six hours: where each day opened, peaked, bottomed and closed,
/// and the runs it took in.
fn queue() -> Vec<Row> {
    let mut depth: f64 = 24.0;
    let mut rows = Vec::new();
    for d in 0..DAYS {
        for quarter in 0..4 {
            let open = depth;
            depth = (depth + wander(d * 4 + quarter, 3.0) + if d % 9 < 4 { 1.2 } else { -0.9 }).max(2.0);
            let close = depth;
            rows.push(Row::of([
                ("day", Cell::from(day(d))),
                ("open", Cell::Number(open.round())),
                (
                    "high",
                    Cell::Number((open.max(close) + 1.0 + wander(d + quarter, 1.0).abs()).round()),
                ),
                (
                    "low",
                    Cell::Number((open.min(close) - 1.0 - wander(d * 3 + quarter, 1.0).abs()).round()),
                ),
                ("close", Cell::Number(close.round())),
                ("taken", Cell::Number((30.0 + wander(d * 2 + quarter, 12.0)).round())),
            ]));
        }
    }
    rows
}

/// `held` is the day that the app holds, as a mark through each panel.
fn linked(held: Option<usize>) -> impl IntoElement {
    let mut spec = ChartSpec::new(exports())
        .x("day")
        .y("runs")
        .y("duration")
        .y("failed")
        .field_name("runs", "Runs")
        .field_name("duration", "Slowest run")
        .field_name("failed", "Failed")
        .panel("runs", LinkedPanel::new(PanelMark::Bar))
        .panel("duration", LinkedPanel::new(PanelMark::Area).weight(2.0))
        .panel("failed", LinkedPanel::new(PanelMark::Bar).hang(true))
        .zoom(Zoom::Between(day(9), day(29)));
    if let Some(held) = held {
        // the label of the first day in view goes after the name of the panel
        spec = spec
            .mark(ChartMark::new(day(9)).label("Release"))
            .mark(ChartMark::new(day(held)).label("Held").color("primary"));
    }
    let top = panel("nightly-export", "October", ChartKind::Linked, spec).height(px(360.0));
    board([top.into_any_element()])
}

fn candles() -> impl IntoElement {
    let spec = ChartSpec::new(queue())
        .x("day")
        .ohlc(Ohlc::new("open", "high", "low", "close").volume("taken"))
        .averages([5])
        .field_name("taken", "Runs taken in")
        .zoom(Zoom::Share(30.0, 100.0));
    let bars = ChartSpec::new(queue().split_off(10 * 4))
        .x("day")
        .ohlc(Ohlc::new("open", "high", "low", "close").bars(true));
    let top = panel(
        "Queue depth",
        "By day, read every six hours",
        ChartKind::Candlestick,
        spec,
    )
    .height(px(280.0));
    let under = panel("Queue depth", "The last three weeks", ChartKind::Candlestick, bars).height(px(200.0));
    board([top.into_any_element(), under.into_any_element()])
}
