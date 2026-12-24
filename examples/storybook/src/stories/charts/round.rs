//! Radars, roses, gauges and rings.

use gpui::prelude::*;
use sokkel_gpui_charts::data::{Aggregate, Cell, Row};
use sokkel_gpui_charts::{ChartKind, ChartSpec, ChartStep, Fill, GaugeDial};

use super::{at, board, figures, panel, three};
use crate::{Story, still};

const JOBS: [&str; 5] = [
    "nightly-export",
    "sync-inventory",
    "rebuild-index",
    "send-digest",
    "import-orders",
];
const PROJECTS: [&str; 3] = ["harbor", "juniper", "larkspur"];
const STATES: [&str; 3] = ["succeeded", "failed", "cancelled"];
const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// Tidevann's runs in a week: a row per project, job, weekday and state, with how many and how
/// long they took.
fn runs() -> Vec<Row> {
    let mut rows = Vec::new();
    for (p, project) in PROJECTS.iter().enumerate() {
        for (j, job) in JOBS.iter().enumerate() {
            for (d, day) in DAYS.iter().enumerate() {
                for (s, state) in STATES.iter().enumerate() {
                    let base = [30.0, 3.0, 1.0][s];
                    let weekend = if d >= 5 { 0.5 } else { 1.0 };
                    let shape = 1.0 + 0.45 * ((j as f64 * 1.7 + p as f64 * 2.3).sin());
                    let count = (base * shape * weekend + ((p * 7 + j * 3 + d * 5 + s) % 4) as f64).round();
                    rows.push(Row::of([
                        ("project", Cell::from(*project)),
                        ("job", Cell::from(*job)),
                        ("weekday", Cell::from(*day)),
                        ("state", Cell::from(*state)),
                        ("runs", Cell::Number(count)),
                        (
                            "duration",
                            Cell::Number((60.0 + 35.0 * j as f64 + 20.0 * p as f64 + 9.0 * d as f64).round()),
                        ),
                    ]));
                }
            }
        }
    }
    rows
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Chart", "Radar", (1040.0, 364.0), |_, cx| still(cx, |_, _| radar()))
            .act("hover", |s| s.move_to(at(265.0, 150.0))),
        Story::new("Chart", "Rose", (1040.0, 364.0), |_, cx| still(cx, |_, _| rose()))
            .act("hover", |s| s.move_to(at(265.0, 120.0))),
        Story::new("Chart", "Gauge", (1040.0, 684.0), |_, cx| still(cx, |_, _| gauge())),
        Story::new("Chart", "Rings", (1040.0, 364.0), |_, cx| still(cx, |_, _| rings()))
            .act("hover", |s| s.move_to(at(345.0, 160.0))),
    ]
}

/// A success rate's three steps: under 90 critical, under 97 warning, then success.
fn rate_steps() -> Vec<ChartStep> {
    vec![
        ChartStep {
            value: None,
            color: Some("critical".into()),
            label: Some("Failing".into()),
        },
        ChartStep {
            value: Some(90.0),
            color: Some("warning".into()),
            label: Some("Slipping".into()),
        },
        ChartStep {
            value: Some(97.0),
            color: Some("good".into()),
            label: Some("Healthy".into()),
        },
    ]
}

/// A figure per project: its success rate this week.
fn rates() -> Vec<Row> {
    [("harbor", 98.4), ("juniper", 93.1), ("larkspur", 86.5)]
        .into_iter()
        .map(|(project, rate)| Row::of([("project", Cell::from(project)), ("rate", Cell::Number(rate))]))
        .collect()
}

fn radar() -> impl IntoElement {
    let rows = runs();
    let radar = ChartSpec::new(rows.clone())
        .x("job")
        .y("runs")
        .series("project")
        .format(figures());
    // a target drawn dashed beside the week's runs, on circles in five rings
    let mut targets = rows.clone();
    for job in JOBS {
        targets.push(Row::of([
            ("job", Cell::from(job)),
            ("project", Cell::from("target")),
            ("runs", Cell::Number(160.0)),
        ]));
    }
    let round = ChartSpec::new(targets)
        .x("job")
        .y("runs")
        .series("project")
        .series_order(["harbor", "target"])
        .color("target", "muted-foreground")
        .dashed("target")
        .hidden(["juniper", "larkspur"])
        .round(true)
        .levels(5)
        .max(250.0)
        .fill(Fill::None)
        .format(figures());
    let top = three([
        panel("Runs by job", "By project", ChartKind::Radar, radar),
        panel(
            "Harbor against its target",
            "Round, outlines alone",
            ChartKind::Radar,
            round,
        ),
    ]);
    board([top.into_any_element()])
}

fn rose() -> impl IntoElement {
    let rows = runs();
    let weekdays = ChartSpec::new(rows.clone())
        .x("weekday")
        .y("runs")
        .order(DAYS)
        .color("Sat", "kind-teal")
        .color("Sun", "kind-teal")
        .format(figures());
    let stacked = ChartSpec::new(rows)
        .x("weekday")
        .y("runs")
        .series("state")
        .order(DAYS)
        .color("succeeded", "good")
        .color("failed", "critical")
        .color("cancelled", "muted-foreground")
        .format(figures());
    let top = three([
        panel(
            "Runs by weekday",
            "The weekend in its own color",
            ChartKind::Rose,
            weekdays,
        ),
        panel("Runs by weekday and state", "Stacked outward", ChartKind::Rose, stacked),
    ]);
    board([top.into_any_element()])
}

fn gauge() -> impl IntoElement {
    let rates = rates();
    let rate = |project: &str, dial: GaugeDial| {
        ChartSpec::new(
            rates
                .iter()
                .filter(|row| row.get("project").and_then(Cell::as_text) == Some(project))
                .cloned()
                .collect::<Vec<_>>(),
        )
        .y("rate")
        .unit("%")
        .steps(rate_steps())
        .dial(dial)
    };
    let arc = rate("harbor", GaugeDial::Arc).total("Success rate");
    let ring = rate("juniper", GaugeDial::Ring).total("Success rate");
    let half = rate("larkspur", GaugeDial::Half).total("Success rate");
    let top = three([
        panel("Harbor", "Arc", ChartKind::Gauge, arc),
        panel("Juniper", "Ring", ChartKind::Gauge, ring),
        panel("Larkspur", "Half", ChartKind::Gauge, half),
    ]);
    let bands = rate("juniper", GaugeDial::Bands).total("Success rate").min(80.0);
    // the longest run of nightly-export, in seconds, on a needle from 0 to 600
    let longest = ChartSpec::new(runs())
        .y("duration")
        .aggregate(Aggregate::Max)
        .max(600.0)
        .unit(" s")
        .steps(vec![
            ChartStep {
                value: None,
                color: Some("good".into()),
                label: None,
            },
            ChartStep {
                value: Some(300.0),
                color: Some("warning".into()),
                label: None,
            },
            ChartStep {
                value: Some(480.0),
                color: Some("critical".into()),
                label: None,
            },
        ])
        .dial(GaugeDial::Needle)
        .total("Longest run");
    let small = rate("harbor", GaugeDial::Arc).small(true);
    let under = three([
        panel("Juniper", "Bands, from 80", ChartKind::Gauge, bands),
        panel("Longest run", "Needle", ChartKind::Gauge, longest),
        panel("Harbor", "Small, no label", ChartKind::Gauge, small),
    ]);
    board([top.into_any_element(), under.into_any_element()])
}

fn rings() -> impl IntoElement {
    let rates = rates();
    let projects = ChartSpec::new(rates.clone())
        .y("rate")
        .series("project")
        .min(80.0)
        .unit("%");
    let one = ChartSpec::new(rates.into_iter().take(1).collect::<Vec<_>>())
        .y("rate")
        .unit("%");
    let top = three([
        panel("Success rate", "By project, from 80", ChartKind::Rings, projects),
        panel("Harbor", "One ring", ChartKind::Rings, one),
    ]);
    board([top.into_any_element()])
}
