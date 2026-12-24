//! A table a query reads: its columns and what each holds, over its rows, searched.

use gpui::{Context, IntoElement, SharedString, px};
use sokkel_gpui::{Cell, Column, PaneHeader, SearchField, SplitPane, StackPlace, Table};

use super::parts::pane;
use super::results::{ResultRow, table};
use crate::app::Studio;
use crate::sql;

pub fn draw(app: &Studio, shown: &sql::Table, cx: &Context<Studio>) -> impl IntoElement + use<> {
    let columns = [
        Column::new("name", "Column", |column: &sql::Column| Cell::code(column.name.clone())).share(px(128.0), 0.6),
        Column::new("type", "Type", |column: &sql::Column| Cell::text(column.kind.name())).width(px(96.0)),
        Column::new("description", "What it holds", |column: &sql::Column| {
            Cell::text(column.description.clone())
        })
        .share(px(192.0), 1.0)
        .stack(StackPlace::Primary),
    ];
    let key = |column: &sql::Column| SharedString::from(column.name.clone());
    let about = Table::new(
        "columns",
        format!("Columns of {}", shown.name),
        shown.columns.clone(),
        key,
        columns,
    )
    .list()
    .unframed()
    .bar(false)
    .fill()
    .min_width(None);
    let header = PaneHeader::new()
        .title(shown.name.clone())
        .meta(Some(shown.description.clone().into()));

    let typed = app.table_search.read(cx).value().trim().to_lowercase();
    let said = |value: &sql::Value| match value {
        sql::Value::Null => String::new(),
        value => value.say().to_lowercase(),
    };
    let holds = |row: &Vec<sql::Value>| typed.is_empty() || row.iter().any(|value| said(value).contains(&typed));
    let rows = ResultRow::list(shown.rows.iter().filter(|row| holds(row)).cloned());
    let names: Vec<String> = shown.columns.iter().map(|column| column.name.clone()).collect();
    let rows = table(
        SharedString::from(format!("rows-{}", shown.name)),
        format!("Rows of {}", shown.name).into(),
        &names,
        rows,
    )
    .search(SearchField::new(&app.table_search).placeholder("Search"))
    .empty("No row holds that.");
    SplitPane::new("studio-table", pane(header, about), rows)
        .down()
        .default_share(0.3)
        .into_any_element()
}
