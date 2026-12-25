//! Every line: its badge, where it runs, how often, the stations it calls at, and whether trouble
//! touches it now.

use gpui::{AnyElement, IntoElement, prelude::*, px};
use sokkel_gpui::{Cell, Column, LineBadge, PageHeader, StackPlace, Table, Zone, row};
use tidevann_shared::Demo as _;

use crate::app::Hand;
use crate::network::{LINES, Line, notices, station_id};

pub fn draw(minute: i64, zone: &Zone, hand: &Hand) -> [AnyElement; 2] {
    let holding = notices(minute, zone)
        .into_iter()
        .filter(|notice| notice.holds(minute, zone));
    let troubled: Vec<&str> = holding.flat_map(|notice| notice.lines).copied().collect();
    let state = move |line: &Line| {
        if troubled.contains(&line.code) {
            "Disrupted"
        } else {
            "Running"
        }
    };
    let columns = [
        Column::new("code", "Line", |line: &&'static Line| {
            Cell::element(row().child(LineBadge::new("badge", line.code).hue(line.hue)))
        })
        .width(px(80.0))
        .sort(|line| line.code),
        Column::new("name", "Runs", |line: &&'static Line| line.name)
            .share(px(160.0), 1.0)
            .sort(|line| line.name),
        Column::new("every", "Every", |line: &&'static Line| format!("{} min", line.every))
            .width(px(96.0))
            .end()
            .sort(|line| line.every),
        Column::new("stops", "Calls at", |line: &&'static Line| line.stops.join(" · "))
            .share(px(224.0), 2.0)
            .stack(StackPlace::Secondary),
        Column::new("now", "Now", {
            let state = state.clone();
            move |line: &&'static Line| state(line)
        })
        .width(px(128.0))
        .sort(move |line| state(line) == "Disrupted"),
    ];
    let table = Table::new(
        "lines",
        "Lines",
        LINES.iter().collect::<Vec<_>>(),
        |line| line.code.into(),
        columns,
    )
    .named(|line| line.name)
    .fill()
    .on_open(hand.hear(|app, line: &&'static Line, _, _| {
        app.go(&format!("stations/{}", station_id(line.stops[0])));
    }));
    let header = PageHeader::new("header", "Lines").count(format!("{} lines", LINES.len()));
    [header.into_any_element(), table.into_any_element()]
}
