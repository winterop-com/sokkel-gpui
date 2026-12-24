//! Every dashboard, to open one, make one, put them in the order the rail lists them, or delete one.

use gpui::{AnyElement, prelude::*, px};
use sokkel_gpui::{Button, Cell, Column, ControlSize, Moved, PageHeader, RowAction, StackPlace, Table, icons};

use crate::app::{Hand, Metrics};
use crate::dialogs::Over;
use crate::model::{Dashboard, counted};

fn columns() -> [Column<Dashboard>; 3] {
    [
        Column::new("title", "Title", |board: &Dashboard| {
            Cell::text(board.title.clone()).strong()
        })
        .share(px(192.0), 1.0)
        .sort(|board| board.title.clone())
        .stack(StackPlace::Primary),
        Column::new("description", "Description", |board: &Dashboard| {
            Cell::text(board.description.clone()).muted()
        })
        .share(px(256.0), 2.0)
        .stack(StackPlace::Line),
        Column::new("panels", "Panels", |board: &Dashboard| board.panels.len().to_string())
            .width(px(96.0))
            .end()
            .sort(|board| board.panels.len() as f64)
            .stack(StackPlace::Secondary),
    ]
}

pub fn draw(app: &Metrics, hand: &Hand) -> [AnyElement; 2] {
    let header = PageHeader::new("header", "Dashboards")
        .count(counted(app.boards.len(), "dashboard"))
        .action(
            Button::new("new", "New")
                .size(ControlSize::Sm)
                .icon(icons::PLUS)
                .on_click(hand.press(|app, window, cx| app.ask_details(false, window, cx))),
        );
    let (opens, acts) = (hand.clone(), hand.clone());
    let table = Table::new(
        "dashboards",
        "Dashboards",
        app.boards.clone(),
        |board: &Dashboard| board.id.clone().into(),
        columns(),
    )
    .named(|board| board.title.clone())
    .list()
    .fill()
    .on_move(hand.hear(|app, moved: &Moved, _, _| app.reorder(moved)))
    .on_open(move |board, window, cx| opens.go(format!("d/{}", board.id))(window, cx))
    .actions(move |board| {
        let id = board.id.clone();
        let delete = acts.act(move |app, _, _| app.over = Some(Over::DeleteBoard(id.clone())));
        vec![
            RowAction::new("Open", acts.go(format!("d/{}", board.id))).icon(icons::EXTERNAL_LINK),
            RowAction::new("Delete", delete)
                .icon(icons::TRASH_2)
                .destructive()
                .apart(),
        ]
    });
    [header.into_any_element(), table.into_any_element()]
}
