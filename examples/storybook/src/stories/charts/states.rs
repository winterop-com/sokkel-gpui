//! What every kind shares: gaps, the legend, the keyboard, and points of many sizes.

use gpui::prelude::*;
use sokkel_gpui::{col, tokens};
use sokkel_gpui_charts::data::{Aggregate, Cell, Row};
use sokkel_gpui_charts::{ChartKind, ChartLegend, ChartSpec, Fill, LegendStat, Stack, chart_legend};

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

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Chart", "Scatter", (1040.0, 364.0), |_, cx| still(cx, |_, _| scatter()))
            .act("hover", |s| s.move_to(at(289.0, 179.0))),
        Story::new("Chart", "Gaps", (1040.0, 684.0), |_, cx| still(cx, |_, _| gaps()))
            .act("hover", |s| s.move_to(at(270.0, 160.0))),
        Story::new("Chart", "Options", (1040.0, 1004.0), |_, cx| {
            still(cx, |_, _| options())
        }),
        Story::new("Chart", "Legend", (1040.0, 684.0), |_, cx| still(cx, |_, _| legend()))
            .act("hover", |s| s.hover("failed"))
            .act("focus", |s| s.keys("tab tab tab"))
            .act("hidden", |s| s.keys("tab tab tab space")),
        Story::new("Chart", "Legend table", (480.0, 200.0), |_, cx| {
            still(cx, |window, cx| {
                let t = tokens(window, cx);
                let spec = daily().series("project").format(|v| format!("{v:.0}"));
                let items = chart_legend(ChartKind::Line, &spec, &t, cx);
                col().w_full().child(
                    ChartLegend::new("legend", items)
                        .table(LegendStat::ALL)
                        .hidden(["juniper".to_owned()])
                        .on_toggle(|_, _, _| {}),
                )
            })
        })
        .act("focus", |s| s.keys("tab")),
        Story::new("Chart", "Keyboard", (1040.0, 364.0), |_, cx| {
            still(cx, |_, _| legend_pair())
        })
        .act("focus", |s| s.keys("tab"))
        .act("stepped", |s| s.keys("tab right right right"))
        .act("end", |s| s.keys("tab end")),
        Story::new("Chart", "Norwegian", (1040.0, 364.0), |_, cx| {
            still(cx, |_, _| norwegian())
        })
        .light_only()
        .act("hover", |s| s.move_to(at(109.0, 175.0)))
        .act("share", |s| s.move_to(at(847.0, 148.0))),
        Story::new("Chart", "Phone", (390.0, 360.0), |_, cx| {
            still(cx, |_, _| {
                board([panel("Duration by project", "", ChartKind::Line, daily().series("project")).into_any_element()])
            })
        })
        .phone(),
    ]
}

fn wander(a: usize, b: usize, spread: usize) -> f64 {
    ((a * 37 + b * 101 + a * b * 13) % spread) as f64
}

/// The runs of a fortnight by project: how many each day, and the average time they took.
fn runs() -> Vec<Row> {
    let mut rows = Vec::new();
    for day in 1..=14 {
        for (j, job) in JOBS.iter().enumerate() {
            let swell = 1.0 + 0.35 * (day as f64 * 0.8 + j as f64).sin();
            rows.push(Row::of([
                ("job", Cell::from(*job)),
                ("project", Cell::from(PROJECTS[j % 3])),
                ("day", Cell::from(format!("Oct {day}"))),
                (
                    "state",
                    Cell::from(if (day + j) % 5 == 0 { "failed" } else { "succeeded" }),
                ),
                ("runs", Cell::Number((swell * 12.0 + wander(j, day, 5)).round())),
                (
                    "duration",
                    Cell::Number((120.0 + 40.0 * j as f64 + 45.0 * (day as f64 * 0.7 + j as f64 * 1.3).sin()).round()),
                ),
            ]));
        }
    }
    rows
}

fn daily() -> ChartSpec {
    ChartSpec::new(runs())
        .x("day")
        .y("duration")
        .aggregate(Aggregate::Avg)
        .unit(" s")
}

/// Numbers as another language writes them, whatever the app's is.
fn norwegian() -> impl IntoElement {
    let sent = [18_250.5, 9_420.0, 12_800.0, 4_310.25, 7_905.0];
    let rows: Vec<Row> = JOBS
        .into_iter()
        .zip(sent)
        .map(|(job, runs)| super::job_runs(job, runs))
        .collect();
    let spec = || ChartSpec::new(rows.clone()).x("job").y("runs").locale("nb-NO");
    let rows_sent = panel("Rows sent", "", ChartKind::Bar, spec());
    pair(rows_sent, panel("Share of the rows", "", ChartKind::Donut, spec()))
}

fn scatter() -> impl IntoElement {
    // a run per row: the rows it moved against how long it took, by project, sized by its retries
    let rows: Vec<Row> = (0..60)
        .map(|i| {
            let moved = 40.0 + 9.0 * i as f64 + wander(i, 3, 70);
            Row::of([
                ("project", Cell::from(PROJECTS[i % 3])),
                ("rows", Cell::Number(moved)),
                (
                    "duration",
                    Cell::Number(30.0 + moved * 0.05 * (1.0 + (i % 3) as f64 * 0.4) + wander(i, 7, 12)),
                ),
                ("retries", Cell::Number([0.0, 0.0, 1.0, 0.0, 3.0, 0.0, 1.0, 6.0][i % 8])),
            ])
        })
        .collect();
    let plain = ChartSpec::new(rows.clone())
        .x("rows")
        .y("duration")
        .fit(true)
        .field_name("duration", "Duration")
        .unit(" s");
    let grouped = ChartSpec::new(rows)
        .x("rows")
        .y("duration")
        .series("project")
        .value("retries")
        .field_name("rows", "Rows moved")
        .field_name("duration", "Duration")
        .field_name("retries", "Retries")
        .unit(" s");
    pair(
        panel(
            "Duration by rows moved",
            "Fitted to the points",
            ChartKind::Scatter,
            plain,
        ),
        panel("By project", "Sized by retries, from zero", ChartKind::Scatter, grouped),
    )
}

/// Readings that stop and start: a gap, and one alone between two gaps.
fn readings() -> ChartSpec {
    let harbor = [
        Some(12.0),
        Some(15.0),
        None,
        Some(14.0),
        None,
        None,
        Some(11.0),
        Some(16.0),
        Some(18.0),
        None,
    ];
    let juniper = [
        None,
        Some(7.0),
        Some(6.0),
        Some(8.0),
        Some(9.0),
        None,
        Some(5.0),
        None,
        Some(6.0),
        Some(7.0),
    ];
    let rows: Vec<Row> = (0..10)
        .flat_map(|i| {
            [("harbor", harbor[i]), ("juniper", juniper[i])].map(|(project, value)| {
                Row::of([
                    ("hour", Cell::from(format!("{:02}:00", i + 8))),
                    ("project", Cell::from(project)),
                    ("depth", value.map_or(Cell::Null, Cell::Number)),
                ])
            })
        })
        .collect();
    ChartSpec::new(rows).x("hour").y("depth").series("project")
}

fn gaps() -> impl IntoElement {
    let top = pair(
        panel("Queue depth", "Line", ChartKind::Line, readings()),
        panel("Queue depth", "Area", ChartKind::Area, readings()),
    );
    let under = pair(
        panel("Queue depth", "Step", ChartKind::Step, readings().fill(Fill::Solid)),
        panel(
            "Queue depth",
            "Fading",
            ChartKind::Area,
            readings().fill(Fill::Gradient),
        ),
    );
    board([top.into_any_element(), under.into_any_element()])
}

fn options() -> impl IntoElement {
    let by_state = || ChartSpec::new(runs()).x("day").y("runs").series("state").statuses(true);
    let changes: Vec<Row> = [
        ("Mon", 12.0),
        ("Tue", -7.0),
        ("Wed", 0.0),
        ("Thu", 18.0),
        ("Fri", -11.0),
    ]
    .map(|(day, change)| Row::of([("day", Cell::from(day)), ("change", Cell::Number(change))]))
    .to_vec();
    let top = pair(
        panel(
            "Runs a day",
            "Tight and quiet",
            ChartKind::Bar,
            by_state().stack(Stack::Stacked).tight(true).quiet(true),
        ),
        panel(
            "Queue change",
            "Below zero, a baseline",
            ChartKind::Bar,
            ChartSpec::new(changes).x("day").y("change").baseline(true),
        ),
    );
    let under = pair(
        panel(
            "Runs by project",
            "Two stacks",
            ChartKind::Bar,
            ChartSpec::new(runs())
                .x("day")
                .y("runs")
                .series("project")
                .stacked_in("harbor", "coast")
                .stacked_in("juniper", "coast"),
        ),
        panel(
            "Duration by project",
            "Smooth, fitted, one dashed",
            ChartKind::Line,
            daily().series("project").smooth(true).fit(true).dashed("larkspur"),
        ),
    );
    let last = pair(
        panel(
            "Share of runs",
            "Areas to 100%",
            ChartKind::Area,
            by_state().stack(Stack::Percent),
        ),
        panel(
            "Runs by project",
            "Stacked and fading",
            ChartKind::Area,
            ChartSpec::new(runs())
                .x("day")
                .y("runs")
                .series("project")
                .stack(Stack::Stacked)
                .fill(Fill::Gradient),
        ),
    );
    board([
        top.into_any_element(),
        under.into_any_element(),
        last.into_any_element(),
    ])
}

fn legend_pair() -> impl IntoElement {
    pair(
        panel(
            "Duration by project",
            "Lines",
            ChartKind::Line,
            daily().series("project"),
        ),
        panel(
            "Runs by job and state",
            "Bars",
            ChartKind::Bar,
            ChartSpec::new(runs())
                .x("job")
                .y("runs")
                .series("state")
                .statuses(true)
                .format(figures()),
        ),
    )
}

fn legend() -> impl IntoElement {
    let pie = ChartSpec::new(runs())
        .x("project")
        .y("runs")
        .format(figures())
        .hidden(["harbor"]);
    let scatter = ChartSpec::new(runs())
        .x("runs")
        .y("duration")
        .series("project")
        .fit(true)
        .hovered(Some("larkspur"));
    let under = pair(
        panel("Runs by project", "Harbor hidden", ChartKind::Pie, pie),
        panel(
            "Runs against duration",
            "Larkspur emphasized",
            ChartKind::Scatter,
            scatter,
        ),
    );
    board([legend_pair().into_any_element(), under.into_any_element()])
}
