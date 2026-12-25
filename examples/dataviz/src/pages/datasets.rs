//! Every dataset: its columns, its size, its source and when it changed; one opens on its page.

use gpui::{AnyElement, App, SharedString, prelude::*, px};
use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::{
    Button, Cell, Column, ControlSize, PageHeader, RelativeTime, RowAction, Sort, StackPlace, Table, icons,
};

use crate::app::{Hand, Visualizer};
use crate::dialogs::Over;
use crate::files::save_dataset;
use crate::model::{Choice as _, Dataset, DatasetSource, counted};
use crate::pages::Listing;

fn source(source: DatasetSource) -> &'static str {
    match source {
        DatasetSource::Seed => "Demo data",
        DatasetSource::File => "File",
        DatasetSource::Paste => "Pasted",
        DatasetSource::Link => "From a link",
    }
}

/// How long ago something changed, as a table's cell.
pub fn ago(id: &str, at: i64) -> Cell {
    Cell::element(RelativeTime::new(SharedString::from(format!("when-{id}")), at))
}

/// The columns' names in one line.
fn names(dataset: &Dataset) -> String {
    let names: Vec<&str> = dataset.columns.iter().map(|column| column.name.as_str()).collect();
    names.join(", ")
}

type Row = (Dataset, usize);

fn columns() -> [Column<Row>; 6] {
    [
        Column::new("name", "Name", |(one, _): &Row| Cell::text(one.name.clone()))
            .share(px(224.0), 2.0)
            .sort(|(one, _)| one.name.to_lowercase())
            .stack(StackPlace::Primary),
        Column::new("columns", "Columns", |(one, _): &Row| Cell::text(names(one)).muted()).share(px(192.0), 2.0),
        Column::new("rows", "Rows", |(one, _): &Row| {
            Cell::text(locale_number(one.rows.len() as f64))
        })
        .width(px(96.0))
        .end()
        .sort(|(one, _)| one.rows.len() as f64)
        .stack(StackPlace::Secondary),
        Column::new("charts", "Charts", |(_, charts): &Row| Cell::text(charts.to_string()))
            .width(px(96.0))
            .end()
            .sort(|(_, charts)| *charts as f64)
            .stack(StackPlace::Secondary),
        Column::new("source", "Source", |(one, _): &Row| Cell::text(source(one.source)))
            .width(px(128.0))
            .sort(|(one, _)| one.source.id())
            .stack(StackPlace::Secondary),
        Column::new("updated", "Changed", |(one, _): &Row| ago(&one.id, one.updated_at))
            .width(px(128.0))
            .sort(|(one, _)| one.updated_at as f64)
            .stack(StackPlace::Secondary),
    ]
}

pub fn draw(app: &Visualizer, listing: &Listing, hand: &Hand, cx: &App) -> [AnyElement; 2] {
    let datasets = app.datasets.rows();
    let import = Button::new("import", "Import")
        .size(ControlSize::Sm)
        .icon(icons::UPLOAD)
        .on_click(hand.press(Visualizer::ask_import));
    let header = PageHeader::new("header", "Datasets")
        .count(counted(datasets.len(), "dataset"))
        .description("Tables of data to chart. Import a file or paste rows.")
        .action(import);
    let wanted = listing.wanted(cx);
    let found = |one: &&Dataset| {
        let words = format!("{} {} {}", one.name, one.description, names(one).replace(", ", " "));
        wanted.is_empty() || words.to_lowercase().contains(&wanted)
    };
    let charts = app.charts.rows();
    let drawn = |one: &Dataset| charts.iter().filter(|chart| chart.dataset_id == one.id).count();
    let shown: Vec<Row> = datasets
        .iter()
        .filter(found)
        .map(|one| (one.clone(), drawn(one)))
        .collect();
    let (opens, acts) = (hand.clone(), hand.clone());
    let key = |(one, _): &Row| one.id.clone().into();
    let table = Table::new("datasets", "Datasets", shown, key, columns())
        .named(|(one, _)| one.name.clone())
        .fill()
        .search(listing.field())
        .default_sort(Sort::up("name"))
        .on_open(move |(one, _), window, cx| opens.go(format!("datasets/{}", one.id))(window, cx))
        .chevron()
        .actions(move |(one, _)| {
            let id = one.id.clone();
            let delete = acts.act(move |app, _, _| app.over = Some(Over::DeleteDataset(id.clone())));
            let saved = one.clone();
            vec![
                RowAction::new("New chart", acts.go(format!("build/{}", one.id)))
                    .icon(icons::CHART_COLUMN)
                    .inline(),
                RowAction::new("Download CSV", move |window, cx| save_dataset(&saved, window, cx))
                    .icon(icons::DOWNLOAD),
                RowAction::new("Delete", delete)
                    .icon(icons::TRASH_2)
                    .destructive()
                    .apart(),
            ]
        })
        .row_words(|count| counted(count, "dataset"))
        .min_width(px(768.0))
        .empty("No datasets. Import a file or paste rows to start.");
    [header.into_any_element(), table.into_any_element()]
}
