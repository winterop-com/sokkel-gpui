//! Every dashboard in the order the rail lists them, dragged into another order here as in the
//! rail; each opened, renamed, duplicated or deleted.

use gpui::{AnyElement, prelude::*, px};
use sokkel_gpui::{Button, Cell, Column, ControlSize, Moved, PageHeader, RowAction, StackPlace, Table, icons, zone};

use crate::app::{Dashboards, Hand};
use crate::model::{Dashboard, counted};

/// The kinds of widget it holds, each once.
fn holds(board: &Dashboard) -> String {
    let mut kinds: Vec<String> = Vec::new();
    for widget in &board.widgets {
        let kind = widget.kind.label().to_lowercase();
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    if kinds.is_empty() {
        return "nothing yet".into();
    }
    kinds.join(", ")
}

fn columns() -> [Column<Dashboard>; 4] {
    [
        Column::new("name", "Name", |board: &Dashboard| {
            Cell::text(board.name.clone()).strong()
        })
        .share(px(160.0), 1.0)
        .stack(StackPlace::Primary),
        Column::new("kinds", "Holds", |board: &Dashboard| Cell::text(holds(board)).muted())
            .share(px(192.0), 2.0)
            .stack(StackPlace::Line),
        Column::new("widgets", "Widgets", |board: &Dashboard| {
            board.widgets.len().to_string()
        })
        .width(px(96.0))
        .end()
        .stack(StackPlace::Secondary),
        Column::drawn("created", "Made", |board: &Dashboard, _, cx| {
            Cell::text(zone(cx).day_at(board.created).medium()).muted()
        })
        .width(px(128.0))
        .end(),
    ]
}

fn menu(board: &Dashboard, hand: &Hand) -> Vec<RowAction> {
    let (rename, duplicate, delete) = (board.id.clone(), board.id.clone(), board.id.clone());
    vec![
        RowAction::new("Open", hand.go(format!("d/{}", board.id))).icon(icons::EXTERNAL_LINK),
        RowAction::new(
            "Rename",
            hand.act(move |app, window, cx| app.ask_name(Some(&rename), window, cx)),
        )
        .icon(icons::PENCIL_LINE),
        RowAction::new(
            "Duplicate",
            hand.act(move |app, window, cx| app.duplicate(&duplicate, window, cx)),
        )
        .icon(icons::COPY),
        RowAction::new("Delete", hand.act(move |app, _, _| app.deleting = Some(delete.clone())))
            .icon(icons::TRASH_2)
            .destructive()
            .apart(),
    ]
}

pub fn draw(app: &Dashboards, hand: &Hand) -> [AnyElement; 2] {
    let boards: Vec<Dashboard> = app.in_order().into_iter().cloned().collect();
    let header = PageHeader::new("header", "Dashboards")
        .count(counted(boards.len(), "dashboard"))
        .description("Drag a dashboard by its grip, here or in the rail, to change the order the rail lists them in.")
        .action(
            Button::new("new", "New")
                .size(ControlSize::Sm)
                .icon(icons::PLUS)
                .on_click(hand.press(|app, window, cx| app.ask_name(None, window, cx))),
        );
    let (menus, opens) = (hand.clone(), hand.clone());
    let table = Table::new(
        "dashboards",
        "Dashboards",
        boards,
        |board: &Dashboard| board.id.clone().into(),
        columns(),
    )
    .named(|board| board.name.clone())
    .list()
    .fill()
    .actions(move |board| menu(board, &menus))
    .on_open(move |board, window, cx| opens.go(format!("d/{}", board.id))(window, cx))
    .on_move(hand.hear(|app, moved: &Moved, _, _| app.reorder(moved)));
    [header.into_any_element(), table.into_any_element()]
}
