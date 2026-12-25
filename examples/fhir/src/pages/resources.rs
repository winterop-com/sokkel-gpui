//! The resources of one type on the server, searched by their title, each opening its own page.

use std::rc::Rc;

use gpui::{App, Context, IntoElement, SharedString, div, prelude::*, px};
use serde_json::Value;
use sokkel_gpui::{
    ApiLink, Button, Cell, Column, ControlSize, PageHeader, SearchField, Segment, Segmented, ShellPage, Sort, Table,
    icons, zone,
};
use tidevann_shared::Demo as _;

use crate::app::{Fhir, Hand};
use crate::data::model::{
    concept_text, field, id_of, js_string, last_updated, quantity_text, reference_text, version_of,
};
use crate::data::server::{SERVER_BASE, Stored};
use crate::data::types::{TYPE_NAMES, type_def};
use crate::ui::{on_day, state_cell, state_of, title_of, when};

/// A resource as its row reads.
#[derive(Clone)]
pub struct Listed {
    key: SharedString,
    id: SharedString,
    title: SharedString,
    /// What the type's own columns say.
    facts: Vec<SharedString>,
    state: Option<String>,
    version: f64,
    updated: SharedString,
}

/// The rows last listed, and the type, the server's revision and the words they were listed for.
pub type Listing = Option<((&'static str, usize, String), Rc<Vec<Listed>>)>;

/// The head and the width of each column a type has of its own; one that shares the room is `None`.
fn facts(kind: &str) -> &'static [(&'static str, Option<f32>)] {
    match kind {
        "Patient" => &[("Gender", Some(112.0)), ("Born", Some(128.0)), ("City", Some(128.0))],
        "Practitioner" => &[("Qualification", None)],
        "Organization" => &[("City", None)],
        "Observation" => &[("Value", Some(128.0)), ("Subject", None), ("Observed", Some(128.0))],
        "Condition" => &[("Subject", None), ("Onset", Some(128.0))],
        "Encounter" => &[("Subject", None), ("Class", Some(128.0))],
        "Library" => &[("Name", None), ("Version", Some(96.0))],
        _ => &[],
    }
}

/// What a resource says in one of its type's own columns.
fn fact(resource: &Value, head: &str) -> String {
    let get = |name: &str| field(resource, name).unwrap_or(&Value::Null);
    let text = |name: &str| match get(name) {
        Value::Null => String::new(),
        value => js_string(value),
    };
    match head {
        "Gender" => text("gender"),
        "Born" => on_day(&text("birthDate")),
        "City" => get("address")[0]["city"].as_str().unwrap_or_default().to_owned(),
        "Qualification" => concept_text(&get("qualification")[0]["code"]),
        "Value" => quantity_text(get("valueQuantity")),
        "Subject" => reference_text(get("subject")),
        "Observed" => on_day(&text("effectiveDateTime")),
        "Onset" => on_day(&text("onsetDateTime")),
        "Class" => concept_text(get("class")),
        "Name" => text("name"),
        _ => text("version"),
    }
}

/// Whether a resource's title or id holds the words, in lower case.
pub fn holds(row: &Stored, words: &str) -> bool {
    title_of(&row.resource).to_lowercase().contains(words) || id_of(&row.resource).contains(words)
}

fn listed(kind: &str, row: &Stored) -> Listed {
    let resource = &row.resource;
    Listed {
        key: row.id.clone().into(),
        id: id_of(resource).into(),
        title: title_of(resource).into(),
        facts: facts(kind)
            .iter()
            .map(|(head, _)| fact(resource, head).into())
            .collect(),
        state: state_of(resource),
        version: version_of(resource),
        updated: last_updated(resource).unwrap_or_default().into(),
    }
}

fn columns(kind: &str, stated: bool, cx: &App) -> Vec<Column<Listed>> {
    let zone = zone(cx);
    let titled = if matches!(kind, "Patient" | "Practitioner") {
        "Name"
    } else {
        "Title"
    };
    let mut columns = vec![
        Column::new("title", titled, |row: &Listed| Cell::text(row.title.clone()))
            .share(px(192.0), 2.0)
            .sort(|row: &Listed| row.title.clone()),
        Column::new("id", "Id", |row: &Listed| Cell::code(row.id.clone()))
            .width(px(144.0))
            .sort(|row: &Listed| row.id.clone()),
    ];
    columns.extend(facts(kind).iter().enumerate().map(|(at, (head, width))| {
        let fact = move |row: &Listed| row.facts.get(at).cloned().unwrap_or_default();
        let column = Column::new(format!("fact-{}", head.to_lowercase()), *head, move |row: &Listed| {
            Cell::text(fact(row))
        })
        .sort(fact);
        match width {
            Some(width) => column.width(px(*width)),
            None => column.share(px(128.0), 1.0),
        }
    }));
    if stated {
        let state = Column::drawn("state", "State", |row: &Listed, _, cx| {
            state_cell(&row.key, row.state.clone(), cx)
        });
        columns.push(
            state
                .width(px(128.0))
                .sort(|row: &Listed| SharedString::from(row.state.clone().unwrap_or_default())),
        );
    }
    columns.push(
        Column::new("version", "Version", |row: &Listed| Cell::text(row.version.to_string()))
            .width(px(80.0))
            .end()
            .sort(|row: &Listed| row.version),
    );
    columns.push(
        Column::new("updated", "Updated", move |row: &Listed| {
            Cell::text(when(&row.updated, &zone))
        })
        .width(px(176.0))
        .sort(|row: &Listed| row.updated.clone()),
    );
    columns
}

pub fn draw(app: &mut Fhir, kind: &'static str, hand: &Hand, cx: &Context<Fhir>) -> impl IntoElement + use<> {
    let asked = app.listing.read(cx).value().trim().to_lowercase();
    let key = (kind, app.backend.revision, asked.clone());
    let stored = app.backend.resources.rows();
    let rows = match app.listed.as_ref().filter(|(of, _)| *of == key) {
        Some((_, rows)) => rows.clone(),
        None => {
            let rows = stored.iter().filter(|row| row.kind == kind && holds(row, &asked));
            let rows = Rc::new(rows.map(|row| listed(kind, row)).collect::<Vec<_>>());
            app.listed = Some((key, rows.clone()));
            rows
        }
    };
    let stated = stored
        .iter()
        .any(|row| row.kind == kind && state_of(&row.resource).is_some());
    let types = TYPE_NAMES.map(|name| {
        let count = stored.iter().filter(|row| row.kind == name).count();
        Segment::new(name, name).count(count)
    });
    let types = Segmented::new("type", "Resource type", types)
        .value(SharedString::from(kind))
        .on_change(hand.hear(|app, to: &SharedString, _, _| app.go(&format!("resources/{to}"))));
    let about = type_def(kind).map_or("", |def| def.about);
    let new = hand.go(format!("resources/{kind}/new"));
    let header = PageHeader::new("header", "Resources")
        .description(
            "What the server holds, one type at a time. A resource opens as its JSON, to read, change and save as a \
             new version.",
        )
        .action(ApiLink::new("api", format!("/{kind}")).copy_value(format!("{SERVER_BASE}/{kind}")))
        .action(
            Button::new("new", "New")
                .icon(icons::PLUS)
                .size(ControlSize::Sm)
                .on_click(move |_, window, cx| new(window, cx)),
        );
    let id = SharedString::from(format!("resources-{kind}"));
    let table = Table::new(
        id,
        format!("{kind} resources"),
        rows,
        |row: &Listed| row.key.clone(),
        columns(kind, stated, cx),
    )
    .named(|row: &Listed| row.title.clone())
    .search(SearchField::new(&app.listing).placeholder("Search"))
    .toolbar(types)
    .on_open(hand.hear(|app, row: &Listed, _, _| app.go(&format!("resources/{}", row.key))))
    .chevron()
    .min_width(Some(px(768.0)))
    .default_sort(Sort::down("updated"))
    .empty(if asked.is_empty() {
        format!("The server holds no {kind} resources. {about}")
    } else {
        format!("No {kind} matches the search.")
    })
    .fill();
    ShellPage::new()
        .fill()
        .child(header)
        .child(div().flex_1().min_h_0().child(table))
}
