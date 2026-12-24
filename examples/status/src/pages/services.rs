//! Every service with its state, its latency now and over the last minutes, its errors and its
//! uptime. Unsorted, the rows stand in the person's order, dragged by their grips, and the
//! overview's tiles and uptime follow it.

use gpui::{AnyElement, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    Button, Cell, Column, ControlSize, Moved, PageHeader, RowAction, StackPlace, Table, icons, overall_uptime,
};

use crate::board::{Board, Hand};
use crate::data::{Service, service_at};
use crate::live::{Health, Reading};
use crate::parts::{Cx, copy_host, state, trend, uptime};
use crate::words::{count, ms, rate};

/// A service as the table lists it now.
struct Listed {
    service: &'static Service,
    health: Health,
    trend: Vec<f64>,
    last: Reading,
    /// Its uptime as written, and as sorted by.
    uptime: (String, f64),
}

fn columns() -> [Column<Listed>; 9] {
    [
        Column::new("service", "Service", |row: &Listed| row.service.id)
            .width(px(128.0))
            .sort(|row| row.service.id),
        Column::drawn("state", "State", |row: &Listed, _, cx| {
            Cell::element(state(row.service.id, row.health.word(), cx))
        })
        .width(px(136.0))
        .sort(|row| row.health.word())
        .stack(StackPlace::Secondary),
        Column::new("what", "What it does", |row: &Listed| row.service.description)
            .share(px(224.0), 1.0)
            .stack(StackPlace::Primary),
        Column::drawn("trend", "Latency", |row: &Listed, window, cx| {
            let label = format!("{} latency, the last minutes", row.service.id);
            trend(row.trend.clone(), (112.0, 22.0), row.health, label, window, cx)
        })
        .width(px(144.0))
        .fixed()
        .stack(StackPlace::None),
        Column::new("p95", "p95", |row: &Listed| ms(row.last.p95))
            .width(px(96.0))
            .end()
            .sort(|row| row.last.p95)
            .stack(StackPlace::Secondary),
        Column::new("errors", "Errors", |row: &Listed| rate(row.last.errors))
            .width(px(88.0))
            .end()
            .sort(|row| row.last.errors)
            .stack(StackPlace::Secondary),
        Column::new("load", "Requests", |row: &Listed| format!("{}/s", count(row.last.load)))
            .width(px(104.0))
            .end()
            .sort(|row| row.last.load)
            .stack(StackPlace::None),
        Column::new("uptime", "Uptime, 90 days", |row: &Listed| row.uptime.0.clone())
            .width(px(136.0))
            .end()
            .sort(|row| row.uptime.1)
            .stack(StackPlace::Secondary),
        // in the columns' menu, out of the way until asked for
        Column::new("host", "Host", |row: &Listed| Cell::code(row.service.host))
            .width(px(192.0))
            .sort(|row| row.service.host)
            .stack(StackPlace::None)
            .hidden(),
    ]
}

pub fn draw(board: &Board, hand: &Hand, _: &mut Window, _: &mut Cx) -> Vec<AnyElement> {
    let down = board.live.health.iter().filter(|one| **one != Health::Operational);
    let words = match down.count() {
        0 => "all operational".into(),
        down => format!("{down} not operational"),
    };
    let ordered = board.arranged.services.is_some();
    let header = PageHeader::new("header", "Services").count(words).action(
        Button::new("reset-order", "Reset order")
            .ghost()
            .size(ControlSize::Sm)
            .icon(icons::ROTATE_CCW)
            .reason((!ordered).then(|| "The services are in the board\u{2019}s own order.".into()))
            .on_click(hand.press(|board, _, _| board.arranged.services = None)),
    );
    let rows = board.services().into_iter().filter_map(|service| {
        let at = service_at(service.id)?;
        let readings = &board.live.readings[at];
        Some(Listed {
            service,
            health: board.live.health[at],
            trend: readings.iter().map(|reading| reading.p95).collect(),
            last: *readings.last()?,
            uptime: (uptime(board, at), overall_uptime(&board.uptime[at]).unwrap_or(0.0)),
        })
    });
    let (opens, acts) = (hand.clone(), hand.clone());
    let table = Table::new(
        "services",
        "Services",
        rows.collect::<Vec<_>>(),
        |row| row.service.id.into(),
        columns(),
    )
    .named(|row| row.service.id)
    .fill()
    .min_width(None)
    .on_open(move |row, window, cx| opens.go(format!("services/{}", row.service.id))(window, cx))
    .on_move(hand.hear(|board, moved: &Moved, _, _| {
        let mut order: Vec<SharedString> = board.services().iter().map(|service| service.id.into()).collect();
        let id = order.remove(moved.from);
        order.insert(moved.to.min(order.len()), id);
        board.arranged.services = Some(order);
    }))
    .actions(move |row| {
        vec![
            RowAction::new("Open", acts.go(format!("services/{}", row.service.id))),
            RowAction::new("Copy the host", copy_host(row.service.host)),
        ]
    });
    vec![header.into_any_element(), table.into_any_element()]
}
