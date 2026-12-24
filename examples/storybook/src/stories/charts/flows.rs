//! Treemaps, sunbursts, sankeys, calendars and parallel coordinates.

use gpui::prelude::*;
use sokkel_gpui_charts::data::{Cell, Row};
use sokkel_gpui_charts::{ChartKind, ChartSpec};

use super::{at, board, figures, pair, panel};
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
const PEOPLE: [&str; 4] = ["ada", "grace", "linus", "margaret"];

/// A figure that wanders but always reads the same, from a few whole numbers.
fn wander(a: usize, b: usize, spread: usize) -> f64 {
    ((a * 37 + b * 101 + a * b * 13) % spread) as f64
}

/// Tidevann's runs: a row per project, job and state, with how many, who started them and how long
/// they took.
fn runs() -> Vec<Row> {
    let mut rows = Vec::new();
    for (p, project) in PROJECTS.iter().enumerate() {
        for (j, job) in JOBS.iter().enumerate() {
            // not every project runs every job
            if (p + j) % 4 == 3 {
                continue;
            }
            for (s, state) in STATES.iter().enumerate() {
                let base = [60.0, 6.0, 2.0][s];
                let count = (base * (1.0 + 0.5 * ((j as f64 * 1.3 + p as f64).sin())) + wander(p, j + s, 5)).round();
                rows.push(Row::of([
                    ("project", Cell::from(*project)),
                    ("job", Cell::from(*job)),
                    ("state", Cell::from(*state)),
                    ("person", Cell::from(PEOPLE[(p + j + s) % 4])),
                    ("runs", Cell::Number(count)),
                    (
                        "duration",
                        Cell::Number(60.0 + 30.0 * j as f64 + 15.0 * p as f64 + wander(p, j, 25)),
                    ),
                    (
                        "rows",
                        Cell::Number(800.0 + 450.0 * j as f64 + wander(p, j + s, 300) * 3.0),
                    ),
                ]));
            }
        }
    }
    rows
}

/// A run a day from `from` for `days`, its count wandering, the weekends quieter.
fn daily(from: (i32, u32), days: u32) -> Vec<Row> {
    let (year, month) = from;
    let lengths = |m: u32| match m {
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    let (mut m, mut d) = (month, 1);
    (0..days)
        .map(|i| {
            let row = Row::of([
                ("day", Cell::from(format!("{year:04}-{m:02}-{d:02}"))),
                (
                    "runs",
                    Cell::Number(
                        (40.0 + 18.0 * ((i as f64) * 0.45).sin() + wander(i as usize, 3, 15)
                            - if (i + 6) % 7 >= 5 { 25.0 } else { 0.0 })
                        .max(2.0),
                    ),
                ),
            ]);
            d += 1;
            if d > lengths(m) {
                d = 1;
                m += 1;
            }
            row
        })
        .collect()
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Chart", "Treemap and sunburst", (1040.0, 684.0), |_, cx| {
            still(cx, |_, _| nested())
        })
        .act("hover", |s| s.move_to(at(250.0, 150.0))),
        Story::new("Chart", "Sankey", (1040.0, 684.0), |_, cx| still(cx, |_, _| flows()))
            .act("hover", |s| s.move_to(at(500.0, 120.0))),
        Story::new("Chart", "Calendar", (1040.0, 364.0), |_, cx| {
            still(cx, |_, _| calendar())
        })
        .act("hover", |s| s.move_to(at(250.0, 180.0))),
        Story::new("Chart", "Parallel", (1040.0, 364.0), |_, cx| {
            still(cx, |_, _| parallel())
        })
        .act("hover", |s| s.move_to(at(160.0, 180.0))),
    ]
}

fn nested() -> impl IntoElement {
    let rows = runs();
    let tree = ChartSpec::new(rows.clone())
        .path(["project", "job"])
        .y("runs")
        .format(figures());
    let burst = ChartSpec::new(rows.clone())
        .path(["project", "job", "state"])
        .y("runs")
        .color("failed", "critical")
        .format(figures());
    let top = pair(
        panel("Runs by project and job", "A treemap", ChartKind::Treemap, tree),
        panel(
            "Runs by project, job and state",
            "A sunburst",
            ChartKind::Sunburst,
            burst,
        ),
    );
    let counted = ChartSpec::new(rows.clone()).path(["person", "project"]);
    let hidden = ChartSpec::new(rows)
        .path(["project", "job"])
        .y("runs")
        .hidden(["juniper"])
        .format(figures());
    let under = pair(
        panel(
            "Runs started by each person",
            "Rows counted",
            ChartKind::Sunburst,
            counted,
        ),
        panel("Runs by project and job", "Juniper hidden", ChartKind::Treemap, hidden),
    );
    board([top.into_any_element(), under.into_any_element()])
}

fn flows() -> impl IntoElement {
    let rows = runs();
    let three = ChartSpec::new(rows.clone())
        .path(["project", "job", "state"])
        .y("runs")
        .color("succeeded", "good")
        .color("failed", "critical")
        .color("cancelled", "muted-foreground")
        .format(figures());
    let top = panel(
        "Runs from project to job to state",
        "Weighed by runs",
        ChartKind::Sankey,
        three,
    );
    let two = ChartSpec::new(rows).path(["person", "project"]);
    let under = panel("Who starts each project's runs", "Rows counted", ChartKind::Sankey, two);
    board([top.into_any_element(), under.into_any_element()])
}

fn calendar() -> impl IntoElement {
    let month = ChartSpec::new(daily((2026, 11), 30))
        .x("day")
        .y("runs")
        .field_name("runs", "Runs")
        .format(figures());
    let season = ChartSpec::new(daily((2026, 9), 91))
        .x("day")
        .y("runs")
        .field_name("runs", "Runs")
        .color("value", "kind-teal")
        .format(figures());
    let top = pair(
        panel(
            "Runs in November",
            "One month, a wall calendar",
            ChartKind::Calendar,
            month,
        ),
        panel(
            "Runs this autumn",
            "Three months, weeks across",
            ChartKind::Calendar,
            season,
        ),
    );
    board([top.into_any_element()])
}

fn parallel() -> impl IntoElement {
    let rows = runs();
    let plain = ChartSpec::new(rows.clone())
        .y("runs")
        .y("duration")
        .y("rows")
        .field_name("runs", "Runs")
        .field_name("duration", "Duration")
        .field_name("rows", "Rows moved");
    let grouped = ChartSpec::new(rows)
        .y("runs")
        .y("job")
        .y("duration")
        .y("state")
        .series("project")
        .field_name("job", "Job")
        .field_name("runs", "Runs")
        .field_name("duration", "Duration")
        .field_name("state", "State")
        .smooth(true);
    let top = pair(
        panel(
            "Runs, duration and rows moved",
            "A line per row",
            ChartKind::Parallel,
            plain,
        ),
        panel("By project", "Labels on their own axes", ChartKind::Parallel, grouped),
    );
    board([top.into_any_element()])
}
