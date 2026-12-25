//! What the server holds, the vital signs measured month by month, and the latest changes.

use gpui::{App, Context, IntoElement, SharedString, prelude::*, px};
use sokkel_gpui::dates::day_words;
use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::{Cell, Column, Columns, Day, PageHeader, Section, ShellPage, Stat, Table, zone};
use sokkel_gpui_charts::data::{Cell as Value, Row};
use sokkel_gpui_charts::{ChartKind, ChartPanel, ChartSpec, Stack};
use tidevann_shared::Demo as _;

use crate::app::{Fhir, Hand};
use crate::data::model::{concept_text, field};
use crate::data::server::{Change, SERVER_ADDRESS, SERVER_VERSION, Stored, Version};
use crate::ui::{state_cell, when};

/// How many observations each month holds of each vital sign, the first month first.
fn measured(rows: &[Stored]) -> Vec<(String, String, f64)> {
    let mut found: Vec<(String, String, f64)> = Vec::new();
    for row in rows.iter().filter(|row| row.kind == "Observation") {
        let at = field(&row.resource, "effectiveDateTime").and_then(|at| at.as_str());
        let Some(month) = at.and_then(|at| at.get(..7)) else {
            continue;
        };
        let vital = field(&row.resource, "code").map(concept_text).unwrap_or_default();
        match found.iter_mut().find(|(one, of, _)| one == month && *of == vital) {
            Some((.., count)) => *count += 1.0,
            None => found.push((month.to_owned(), vital, 1.0)),
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

fn vitals(rows: &[Stored]) -> ChartSpec {
    let rows = measured(rows).into_iter().map(|(month, vital, count)| {
        let day = Day::parse(&format!("{month}-15"));
        let name = day.map_or(month, |day| day_words(day, "MMM", "en-US"));
        Row::of([
            ("month", Value::text(name)),
            ("vital", Value::text(vital)),
            ("count", Value::from(count)),
        ])
    });
    ChartSpec::new(rows.collect::<Vec<_>>())
        .x("month")
        .y("count")
        .series("vital")
        .stack(Stack::Stacked)
        .label("Vital signs measured per month by measurement")
}

fn columns(cx: &App) -> [Column<Version>; 5] {
    let zone = zone(cx);
    [
        Column::new("key", "Resource", |row: &Version| Cell::code(row.key.clone())).share(px(192.0), 1.0),
        Column::new("version", "Version", |row: &Version| {
            Cell::text(row.version_id.to_string())
        })
        .width(px(80.0))
        .end(),
        Column::drawn("change", "Change", |row: &Version, _, cx| {
            state_cell(&row.id, Some(row.change.key().to_owned()), cx)
        })
        .width(px(112.0)),
        Column::new("by", "By", |row: &Version| Cell::text(row.by.clone())).width(px(96.0)),
        Column::new("at", "When", move |row: &Version| Cell::text(when(&row.at, &zone))).width(px(176.0)),
    ]
}

/// Where a change leads: a library to its CQL, unless it was deleted.
fn leads(version: &Version) -> String {
    match version.key.strip_prefix("Library/") {
        Some(id) if version.change != Change::Delete => format!("cql/{id}"),
        _ => format!("resources/{}", version.key),
    }
}

pub fn draw(app: &Fhir, hand: &Hand, cx: &Context<Fhir>) -> impl IntoElement + use<> {
    let rows = app.backend.resources.rows();
    let tiles = ["Patient", "Observation", "Condition", "Library"].map(|kind| {
        let count = rows.iter().filter(|row| row.kind == kind).count();
        let go = hand.go(match kind {
            "Library" => "cql".to_owned(),
            kind => format!("resources/{kind}"),
        });
        Stat::new(kind, kind, locale_number(count as f64))
            .tile()
            .on_select(move |_, window, cx| go(window, cx))
    });
    let mut versions: Vec<&Version> = app.backend.history.rows().iter().collect();
    versions.sort_by(|a, b| b.at.cmp(&a.at));
    let recent: Vec<Version> = versions.into_iter().take(10).cloned().collect();
    let changes = Table::new(
        "changes",
        "Latest changes",
        recent,
        |row: &Version| SharedString::from(row.id.clone()),
        columns(cx),
    )
    .on_open(hand.hear(|app, row: &Version, _, _| app.go(&leads(row))))
    .chevron()
    .bar(false)
    .min_width(Some(px(576.0)));
    let chart = ChartPanel::new("vitals", "Vital signs measured", ChartKind::Bar, vitals(rows))
        .subtitle("per month, by measurement")
        .height(px(256.0));
    ShellPage::new()
        .child(PageHeader::new("header", "Overview").description(format!(
            "The FHIR server at {SERVER_ADDRESS}, {SERVER_VERSION}: what it holds, what was measured, and what \
             changed last."
        )))
        .child(Columns::fitting("counts", 4, px(160.0)).children(tiles))
        .child(chart)
        .child(Section::new("latest", "Latest changes").child(changes))
}
