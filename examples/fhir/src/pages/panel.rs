//! The side panel beside a resource: its problems, its versions, its references and, for a patient,
//! the vital signs.

use std::rc::Rc;
use std::sync::LazyLock;

use gpui::{Context, IntoElement, SharedString, Window, prelude::*, px};
use regex::Regex;
use sokkel_gpui::{
    Cell, CodeProblem, Column, DiffView, MarkPlace, MarkTone, PaneTab, PanelSection, SidePanel, SoleTab, StackPlace,
    StatusColor, StatusLook, col, icons, status_dot, tokens, zone,
};
use sokkel_gpui_charts::data::{Cell as Value, Row};
use sokkel_gpui_charts::{ChartKind, ChartPanel, ChartSpec, PanelLegend};
use tidevann_shared::Demo as _;

use super::{list, resource::Editor};
use crate::app::{Fhir, Hand};
use crate::data::model::{Part, field, issue_path, js_string};
use crate::data::seed::VITALS;
use crate::data::server::{Stored, Version, pointing_at};
use crate::json::pretty;
use crate::ui::{on_day, state_cell, title_of, when};

/// A resource another points at.
#[derive(Clone)]
pub struct Link {
    key: SharedString,
    title: SharedString,
}

/// The references of the resource open, read again when its text or the server changes.
#[derive(Default)]
pub struct Links {
    of: Option<(SharedString, usize)>,
    out: Rc<Vec<Link>>,
    into: Rc<Vec<Link>>,
}

impl Links {
    fn read(&mut self, key: &str, text: &SharedString, rows: &[Stored], revision: usize) {
        static REFERENCE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r#""reference"\s*:\s*"([A-Z][A-Za-z]+/[A-Za-z0-9.-]+)""#).unwrap());
        let of = (text.clone(), revision);
        if self.of.as_ref() == Some(&of) {
            return;
        }
        self.of = Some(of);
        let link = |key: &str| {
            let found = rows.iter().find(|row| row.id == key);
            Link {
                key: key.to_owned().into(),
                title: found.map_or("Not on the server".into(), |row| title_of(&row.resource).into()),
            }
        };
        let mut named: Vec<&str> = Vec::new();
        for found in REFERENCE.captures_iter(text).filter_map(|found| found.get(1)) {
            if !named.contains(&found.as_str()) {
                named.push(found.as_str());
            }
        }
        self.out = Rc::new(named.into_iter().map(link).collect());
        self.into = Rc::new(pointing_at(rows, key).iter().map(|key| link(key)).collect());
    }
}

#[derive(Clone)]
struct Finding {
    id: SharedString,
    tone: MarkTone,
    message: SharedString,
    place: SharedString,
    range: std::ops::Range<usize>,
}

/// A JSON Pointer as FHIRPath writes it from the type: `Patient.name[0].family`.
fn path_of(kind: &str, pointer: &str) -> String {
    let parts = pointer.split('/').skip(1).map(|part| match part.parse::<usize>() {
        Ok(index) => Part::Index(index),
        Err(_) => Part::Name(part.replace("~1", "/").replace("~0", "~")),
    });
    issue_path(kind, Some(&parts.collect::<Vec<_>>()))
}

/// What the editor shows: what its checks find as the resource is typed, and what the server said at
/// the last save; each goes to its place.
fn problems(open: &Editor, found: &[CodeProblem], hand: &Hand) -> impl IntoElement + use<> {
    let rows = found.iter().map(|problem| Finding {
        id: format!("{}-{}", problem.range.start, problem.message).into(),
        tone: problem.tone,
        message: problem.message.clone(),
        place: match &problem.at {
            Some(at) => path_of(open.kind, at).into(),
            None => format!("line {}", problem.line).into(),
        },
        range: problem.range.clone(),
    });
    let columns = [
        Column::drawn("tone", "Kind", |row: &Finding, window, cx| {
            let look = match row.tone {
                MarkTone::Error => StatusLook::new("Error", StatusColor::Critical),
                MarkTone::Warning => StatusLook::new("Warning", StatusColor::Warning),
                _ => StatusLook::new("Note", StatusColor::Info),
            };
            let t = tokens(window, cx);
            Cell::element(status_dot(
                (gpui::ElementId::from(row.id.clone()), "tone"),
                &look,
                px(8.0),
                &t,
            ))
        })
        .width(px(32.0))
        .stack(StackPlace::Lead),
        Column::new("message", "Problem", |row: &Finding| Cell::text(row.message.clone()))
            .share(px(160.0), 1.0)
            .stack(StackPlace::Primary),
        Column::new("where", "Where", |row: &Finding| Cell::code(row.place.clone()))
            .width(px(128.0))
            .stack(StackPlace::Secondary),
    ];
    let go = hand.hear(|app, row: &Finding, window, cx| {
        if let Some(open) = &app.resource {
            let place = MarkPlace::Range(row.range.clone());
            open.state.update(cx, |state, cx| state.reveal(&place, window, cx));
        }
    });
    let rows = list(
        "problems",
        "Problems",
        rows.collect::<Vec<_>>(),
        |row| row.id.clone(),
        columns,
    )
    .named(|row| row.message.clone())
    .on_open(go)
    .empty("The resource checks. The server checks it again, references included, as it is saved.");
    PanelSection::new("Problems").child(rows)
}

/// Every version of the resource, newest first; the one chosen is drawn against the editor's text.
fn history(app: &Fhir, open: &Editor, text: SharedString, hand: &Hand, cx: &Context<Fhir>) -> gpui::Div {
    let versions = versions_of(app, &open.key);
    let picked = compared(&versions, open.compared).cloned();
    let zone = zone(cx);
    let columns = [
        Column::new("version", "Version", |row: &Version| {
            Cell::code(format!("v{}", row.version_id))
        })
        .width(px(48.0))
        .stack(StackPlace::Lead),
        Column::drawn("change", "Change", |row: &Version, _, cx| {
            state_cell(&row.id, Some(row.change.key().to_owned()), cx)
        })
        .width(px(96.0))
        .stack(StackPlace::Primary),
        Column::new("by", "By", move |row: &Version| {
            Cell::text(format!("{}, {}", row.by, when(&row.at, &zone)))
        })
        .share(px(128.0), 1.0)
        .stack(StackPlace::Secondary),
    ];
    let choose = hand.hear(|app, row: &Version, _, _| {
        if let Some(open) = &mut app.resource {
            open.compared = Some(row.version_id);
        }
    });
    let rows = list("versions", "Versions", versions, |row| row.id.clone().into(), columns)
        .named(|row| format!("Version {}", row.version_id))
        .on_open(choose)
        .empty("No versions yet: it is saved as version 1.");
    col()
        .child(PanelSection::new("Versions").child(rows))
        .children(picked.map(|version| {
            let before = version.resource.as_ref().map(pretty).unwrap_or_default();
            PanelSection::new(against(version.version_id))
                .last(true)
                .child(diff(before, text))
        }))
}

/// The versions of a resource, the newest first.
pub fn versions_of(app: &Fhir, key: &str) -> Vec<Version> {
    let versions = app.backend.history.rows().iter().filter(|version| version.key == key);
    let mut versions: Vec<Version> = versions.cloned().collect();
    versions.sort_by_key(|version| std::cmp::Reverse(version.version_id));
    versions
}

/// The version drawn against the editor: the one chosen, else the one before the last.
pub fn compared(versions: &[Version], chosen: Option<i64>) -> Option<&Version> {
    let chosen = versions.iter().find(|version| Some(version.version_id) == chosen);
    chosen.or(versions.get(1)).or(versions.first())
}

pub fn against(version: i64) -> String {
    format!("Version {version} against the editor")
}

pub fn diff(before: String, text: SharedString) -> DiffView {
    DiffView::new("diff", before, text)
        .small()
        .unchanged("The editor holds this version.")
}

/// The resources this one points at and those that point at it, each opening its page.
fn references(links: &Links, hand: &Hand) -> gpui::Div {
    let linked = |id: &'static str, title: &'static str, rows: &Rc<Vec<Link>>, empty: &'static str| {
        let columns = [
            Column::new("title", "Resource", |row: &Link| Cell::text(row.title.clone()))
                .share(px(128.0), 1.0)
                .stack(StackPlace::Primary),
            Column::new("key", "Key", |row: &Link| Cell::code(row.key.clone()))
                .width(px(160.0))
                .stack(StackPlace::Secondary),
        ];
        let open = hand.hear(|app, row: &Link, _, _| app.go(&format!("resources/{}", row.key)));
        let rows = list(id, title, rows.clone(), |row| row.key.clone(), columns);
        PanelSection::new(title).child(rows.named(|row| row.title.clone()).on_open(open).empty(empty))
    };
    col()
        .child(linked(
            "out",
            "Points at",
            &links.out,
            "It points at no other resource.",
        ))
        .child(linked(
            "into",
            "Pointed at by",
            &links.into,
            "No resource points at it, so it can be deleted.",
        ))
}

/// A patient's vital signs over the year, one chart for each.
fn vitals(rows: &[Stored], key: &str) -> gpui::Div {
    let about = |row: &&Stored| {
        let subject = field(&row.resource, "subject");
        row.kind == "Observation" && subject.is_some_and(|subject| subject["reference"] == key)
    };
    let own: Vec<&Stored> = rows.iter().filter(about).collect();
    let charts = VITALS.iter().map(|vital| {
        let of = |row: &&&Stored| {
            let coding = field(&row.resource, "code").and_then(|code| code["coding"].as_array());
            coding.is_some_and(|coding| coding.iter().any(|one| one["code"] == vital.code))
        };
        let mut points: Vec<(String, f64)> = own
            .iter()
            .filter(of)
            .map(|row| {
                let at = field(&row.resource, "effectiveDateTime").map(js_string);
                let value = field(&row.resource, "valueQuantity").and_then(|value| value["value"].as_f64());
                (at.unwrap_or_default(), value.unwrap_or(0.0))
            })
            .collect();
        points.sort_by(|a, b| a.0.cmp(&b.0));
        let none = points.is_empty();
        let points = points
            .into_iter()
            .map(|(at, value)| Row::of([("day", Value::text(on_day(&at))), ("value", Value::from(value))]));
        let spec = ChartSpec::new(points.collect::<Vec<_>>())
            .x("day")
            .y("value")
            .unit(vital.unit)
            .fit(true)
            .label(format!("{} over the year", vital.display));
        let chart = ChartPanel::new(vital.id, vital.display, ChartKind::Line, spec)
            .subtitle(vital.unit)
            .legend(PanelLegend::None)
            .height(px(160.0));
        chart.empty(none)
    });
    col().gap(px(16.0)).children(charts)
}

pub fn draw(app: &mut Fhir, hand: &Hand, _: &mut Window, cx: &Context<Fhir>) -> Option<SidePanel> {
    let revision = app.backend.revision;
    let open = app.resource.as_mut()?;
    let text = if open.on_server() || open.is_new() {
        open.state.read(cx).text(cx)
    } else {
        SharedString::default()
    };
    if open.tab == "references" {
        open.links
            .read(&open.key, &text, app.backend.resources.rows(), revision);
    }
    let open = app.resource.as_ref()?;
    let found = open.state.read(cx).problems();
    let bad = found.iter().filter(|problem| problem.tone != MarkTone::Info).count();
    let named = if bad == 0 {
        "Problems".to_owned()
    } else {
        format!("Problems {bad}")
    };
    // only the tab shown is worked out
    let tab = |id: &'static str, label: SharedString, icon| {
        let tab = PaneTab::new(id, label).icon(icon);
        if open.tab != id {
            return tab;
        }
        match id {
            "history" => tab.content(history(app, open, text.clone(), hand, cx)),
            "references" => tab.content(references(&open.links, hand)),
            "vitals" => tab.content(vitals(app.backend.resources.rows(), &open.key)),
            _ => tab.content(problems(open, &found, hand)),
        }
    };
    let mut tabs = vec![tab("problems", named.into(), icons::TRIANGLE_ALERT)];
    if !open.is_new() {
        tabs.push(tab("history", "History".into(), icons::GIT_COMPARE));
        tabs.push(tab("references", "References".into(), icons::LINK_2));
        if open.kind == "Patient" {
            tabs.push(tab("vitals", "Vitals".into(), icons::ACTIVITY));
        }
    }
    let panel = SidePanel::new("resource", tabs)
        .value(open.tab.clone())
        .on_change(hand.hear(|app, to: &SharedString, _, _| {
            if let Some(open) = &mut app.resource {
                open.tab = to.clone();
            }
        }))
        .default_size(px(400.0))
        .sole_tab(SoleTab::Tab);
    Some(panel)
}
