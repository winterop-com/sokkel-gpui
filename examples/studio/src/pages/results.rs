//! Rows of values as a table shows them: a query's result, and a table's own.

use std::rc::Rc;

use gpui::{SharedString, px};
use sokkel_gpui::{Cell, Column, SortValue, Table, numbers::locale_number};

use crate::model::counted;
use crate::sql::Value;

/// How many rows a page of them holds.
const PAGE: usize = 100;

/// A row of a result, with the key the table holds it by.
#[derive(Clone, Debug)]
pub struct ResultRow {
    pub key: SharedString,
    pub values: Vec<Value>,
}

impl ResultRow {
    /// The rows of a result, each keyed by where it stands.
    pub fn list(rows: impl IntoIterator<Item = Vec<Value>>) -> Rc<Vec<Self>> {
        let rows = rows.into_iter().enumerate();
        Rc::new(
            rows.map(|(index, values)| Self {
                key: index.to_string().into(),
                values,
            })
            .collect(),
        )
    }
}

fn cell(value: Option<&Value>) -> Cell {
    match value {
        None | Some(Value::Null) => Cell::code("null").muted(),
        Some(Value::Num(number)) => Cell::text(locale_number(*number)),
        Some(value) => Cell::text(value.say()),
    }
}

/// `rows` under a column for each name, one of numbers at its end, each sorting by its value.
pub fn table(
    id: impl Into<gpui::ElementId>,
    label: SharedString,
    names: &[String],
    rows: Rc<Vec<ResultRow>>,
) -> Table<ResultRow> {
    let columns = names.iter().enumerate().map(|(index, name)| {
        let holds = |row: &ResultRow| matches!(row.values.get(index), None | Some(Value::Null | Value::Num(_)));
        let numeric = !rows.is_empty() && rows.iter().all(holds);
        let column = Column::new(format!("c{index}"), name.clone(), move |row: &ResultRow| {
            cell(row.values.get(index))
        })
        .sort(move |row: &ResultRow| match row.values.get(index) {
            Some(Value::Num(number)) => SortValue::Number(*number),
            None | Some(Value::Null) => SortValue::Text(SharedString::default()),
            Some(value) => SortValue::Text(value.say().into()),
        });
        if numeric {
            column.share(px(112.0), 0.6).end()
        } else {
            column.share(px(144.0), 1.0)
        }
    });
    let columns: Vec<Column<ResultRow>> = columns.collect();
    Table::new(id, label, rows, |row: &ResultRow| row.key.clone(), columns)
        .unframed()
        .fill()
        .min_width(None)
        .paging([PAGE])
        .row_words(|count| counted(count as f64, "row", None))
}
