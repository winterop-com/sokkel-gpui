//! What a person keeps of the app as files, asked for where in the system's dialog.

use std::path::PathBuf;

use gpui::{App, Task, Window};
use sokkel_gpui::files::save_file;
use sokkel_gpui::{Toast, ToastKind};
use sokkel_gpui_charts::ChartExport;

use crate::model::Dataset;
use crate::parse::{file_name, to_csv, to_csv_text};
use crate::shape::Table;

/// Says so where a file could not be written.
fn told(name: String, saved: Task<gpui::Result<Option<PathBuf>>>, window: &mut Window, cx: &mut App) {
    window
        .spawn(cx, async move |cx| {
            let Err(error) = saved.await else { return };
            let failed = Toast::new(format!("{name} was not saved: {error}")).kind(ToastKind::Error);
            cx.update(|window, cx| failed.show(window, cx)).ok();
        })
        .detach();
}

fn save_csv(title: &str, csv: String, window: &mut Window, cx: &mut App) {
    let name = format!("{}.csv", file_name(title));
    let saved = save_file(&name, csv.into_bytes(), cx);
    told(name, saved, window, cx);
}

/// A view's figures as CSV.
pub fn save_table(title: &str, table: &Table, window: &mut Window, cx: &mut App) {
    save_csv(title, to_csv(&table.names, &table.rows), window, cx);
}

/// A dataset's rows as CSV, each column under its name.
pub fn save_dataset(dataset: &Dataset, window: &mut Window, cx: &mut App) {
    let names = dataset.columns.iter().map(|column| column.name.as_str());
    let width = dataset.columns.len();
    let rows = dataset.rows.iter().map(|row| {
        let cells = 0..width;
        cells.map(|at| row.cells.get(at).map_or("", String::as_str))
    });
    save_csv(&dataset.name, to_csv_text(names, rows), window, cx);
}

pub fn save_picture(title: &str, export: &ChartExport, window: &mut Window, cx: &mut App) {
    let name = file_name(title);
    let saved = export.save(&name, cx);
    told(name, saved, window, cx);
}
