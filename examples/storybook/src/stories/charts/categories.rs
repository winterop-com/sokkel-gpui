//! Bars, lines, slices, cells and points from rows.

use gpui::prelude::*;
use sokkel_gpui_charts::data::{Aggregate, Cell, Row};
use sokkel_gpui_charts::{ChartGrid, ChartImage, ChartKind, ChartMark, ChartSpec, ChartStep, ChartTarget, Stack};

use super::{at, board, figures, pair, panel};
use crate::{Story, still};

const JOBS: [&str; 5] = [
    "nightly-export",
    "sync-inventory",
    "rebuild-index",
    "send-digest",
    "import-orders",
];
const STATES: [&str; 3] = ["succeeded", "failed", "cancelled"];
const PROJECTS: [&str; 3] = ["harbor", "juniper", "larkspur"];
const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// A figure that wanders but always reads the same, from a few whole numbers.
fn wander(a: usize, b: usize, spread: usize) -> f64 {
    ((a * 37 + b * 101 + a * b * 13) % spread) as f64
}

/// Tidevann's runs in October: a row per job, day and state, with how many and how long.
fn runs() -> Vec<Row> {
    let mut rows = Vec::new();
    for (j, job) in JOBS.iter().enumerate() {
        for day in 1..=14 {
            for (s, state) in STATES.iter().enumerate() {
                // fewer at the weekend, a swell through the fortnight, each job its own size
                let base = [40.0, 4.0, 1.0][s];
                let weekend = if (day + 2) % 7 >= 5 { 0.55 } else { 1.0 };
                let swell = 1.0 + 0.35 * (day as f64 * 0.8 + j as f64).sin();
                let runs = (base * (5 - j) as f64 / 3.0 * weekend * swell + wander(j, day + s, 3)).round();
                let duration = 120.0 + 40.0 * j as f64 + 45.0 * (day as f64 * 0.7 + j as f64 * 1.3).sin();
                rows.push(Row::of([
                    ("job", Cell::from(*job)),
                    ("project", Cell::from(PROJECTS[j % 3])),
                    ("day", Cell::from(format!("Oct {day}"))),
                    ("weekday", Cell::from(DAYS[(day + 2) % 7])),
                    ("state", Cell::from(*state)),
                    ("runs", Cell::Number(runs)),
                    ("duration", Cell::Number((duration + wander(j, day, 20)).round())),
                ]));
            }
        }
    }
    rows
}

/// Runs by weekday in a chart for each project, all on one scale.
fn multiples() -> impl IntoElement {
    let spec = |rows: Vec<Row>| {
        ChartSpec::new(rows)
            .x("weekday")
            .y("runs")
            .series("state")
            .order(DAYS)
            .series_order(STATES)
            .statuses(true)
            .stack(Stack::Stacked)
    };
    let slow = ChartSpec::new(runs())
        .x("day")
        .y("duration")
        .aggregate(Aggregate::Avg)
        .fit(true)
        .unit(" s");
    board([
        ChartGrid::new("runs", ChartKind::Bar, spec(runs()), "project").into_any_element(),
        ChartGrid::new("slow", ChartKind::Line, slow, "project").into_any_element(),
    ])
}

/// The picture a panel's Export hands the app, in the window's own theme.
fn exported(window: &mut gpui::Window, cx: &mut gpui::App) -> impl IntoElement + use<> {
    let spec = ChartSpec::new(runs())
        .x("day")
        .y("runs")
        .series("job")
        .stack(Stack::Stacked)
        .unit(" runs");
    let room = gpui::size(gpui::px(600.0), gpui::px(240.0));
    let image = ChartImage::new(
        ChartKind::Area,
        &spec,
        "Runs by job",
        gpui::SharedString::from("October, <all> & sundry"),
        room,
        window,
        cx,
    );
    let drawn = cx.svg_renderer().render_single_frame(image.svg().as_bytes(), 1.0);
    gpui::img(drawn.expect("the picture reads"))
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Chart", "Bars", (1040.0, 684.0), |_, cx| still(cx, |_, _| bars()))
            .act("hover", |s| s.move_to(at(250.0, 180.0))),
        Story::new("Chart", "Lines and areas", (1040.0, 684.0), |_, cx| {
            still(cx, |_, _| lines())
        })
        .act("hover", |s| s.move_to(at(250.0, 180.0))),
        Story::new("Chart", "Pie and donut", (1040.0, 364.0), |_, cx| {
            still(cx, |_, _| slices())
        })
        .act("hover", |s| s.move_to(at(330.0, 160.0))),
        Story::new("Chart", "Heatmap", (1040.0, 684.0), |_, cx| still(cx, |_, _| heatmap()))
            .act("hover", |s| s.move_to(at(500.0, 160.0))),
        Story::new("Chart", "Small multiples", (1040.0, 480.0), |_, cx| {
            still(cx, |_, _| multiples())
        }),
        Story::new("Chart", "Exported", (680.0, 380.0), |_, cx| still(cx, exported)),
        Story::new("Chart", "Statuses, steps and marks", (1040.0, 684.0), |_, cx| {
            still(cx, |_, _| statuses_and_lines())
        }),
    ]
}

fn bars() -> impl IntoElement {
    let rows = runs();
    let stacked = ChartSpec::new(rows.clone())
        .x("job")
        .y("runs")
        .series("state")
        .stack(Stack::Stacked)
        .format(figures());
    let lying = ChartSpec::new(rows.clone())
        .x("job")
        .y("duration")
        .aggregate(Aggregate::Avg)
        .horizontal(true)
        .unit(" s")
        .palette(["kind-teal"]);
    let top = pair(
        panel("Runs by job and state", "Stacked", ChartKind::Bar, stacked),
        panel("Average duration", "Lying down", ChartKind::Bar, lying),
    );
    let side = ChartSpec::new(rows.clone())
        .x("weekday")
        .y("runs")
        .series("project")
        .order(DAYS)
        .format(figures());
    let shares = ChartSpec::new(rows)
        .x("job")
        .y("runs")
        .series("state")
        .stack(Stack::Percent)
        .color("failed", "status-failed")
        .color("cancelled", "muted-foreground/45");
    let under = pair(
        panel("Runs by weekday", "Side by side, in their order", ChartKind::Bar, side),
        panel(
            "Share of runs by state",
            "To 100%, a color per state",
            ChartKind::Bar,
            shares,
        ),
    );
    board([top.into_any_element(), under.into_any_element()])
}

fn lines() -> impl IntoElement {
    let rows = runs();
    let days: Vec<String> = (1..=14).map(|d| format!("Oct {d}")).collect();
    let line = ChartSpec::new(rows.clone())
        .x("day")
        .y("duration")
        .series("project")
        .aggregate(Aggregate::Avg)
        .order(days.clone())
        .unit(" s");
    let area = ChartSpec::new(rows.clone())
        .x("day")
        .y("runs")
        .order(days.clone())
        .format(figures());
    let top = pair(
        panel("Duration through October", "By project", ChartKind::Line, line),
        panel("Runs through October", "Every job", ChartKind::Area, area),
    );
    let stacked = ChartSpec::new(rows.clone())
        .x("day")
        .y("runs")
        .series("state")
        .order(days)
        .stack(Stack::Stacked)
        .format(figures());
    let counted = ChartSpec::new(rows).x("project");
    let under = pair(
        panel("Runs by state", "Stacked areas", ChartKind::Area, stacked),
        panel("Rows per project", "No y: the rows counted", ChartKind::Bar, counted),
    );
    board([top.into_any_element(), under.into_any_element()])
}

fn slices() -> impl IntoElement {
    let rows = runs();
    let pie = ChartSpec::new(rows.clone())
        .x("state")
        .y("runs")
        .palette(["kind-teal", "kind-green", "kind-pink"])
        .format(figures());
    let donut = ChartSpec::new(rows)
        .x("project")
        .y("runs")
        .total("runs")
        .format(figures());
    let top = pair(
        panel("Runs by state", "A palette of three", ChartKind::Pie, pie),
        panel("Runs by project", "With the total", ChartKind::Donut, donut),
    );
    board([top.into_any_element()])
}

fn heatmap() -> impl IntoElement {
    let rows = runs();
    let spec = ChartSpec::new(rows.clone())
        .x("weekday")
        .y("runs")
        .series("job")
        .order(DAYS)
        .show_scale(true)
        .field_name("runs", "Runs")
        .format(figures());
    let top = panel(
        "Runs by job and weekday",
        "The scale beside it",
        ChartKind::Heatmap,
        spec,
    );
    let days: Vec<String> = (1..=14).map(|d| format!("Oct {d}")).collect();
    let stepped = ChartSpec::new(rows)
        .x("day")
        .y("duration")
        .series("project")
        .aggregate(Aggregate::Max)
        .order(days)
        .scale(["kind-green", "warning", "critical"])
        .show_scale(true)
        .unit(" s");
    let under = panel(
        "Longest run by project",
        "A scale through three tokens",
        ChartKind::Heatmap,
        stepped,
    );
    board([top.into_any_element(), under.into_any_element()])
}

fn statuses_and_lines() -> impl IntoElement {
    let rows = runs();
    let days: Vec<String> = (1..=14).map(|d| format!("Oct {d}")).collect();
    let states = ChartSpec::new(rows.clone())
        .x("job")
        .y("runs")
        .series("state")
        .stack(Stack::Stacked)
        .statuses(true)
        .format(figures());
    let own = ChartSpec::new(
        ["ok", "warn", "fail", "ok", "ok", "warn"]
            .iter()
            .zip(JOBS.iter().cycle())
            .map(|(check, job)| {
                Row::of([
                    ("check", Cell::from(*check)),
                    ("job", Cell::from(*job)),
                    ("checks", Cell::Number(1.0)),
                ])
            })
            .collect::<Vec<_>>(),
    )
    .x("check")
    .y("checks")
    .status("ok", "good")
    .status("warn", "warning")
    .status("fail", "critical")
    .total("checks");
    let top = pair(
        panel("Runs by job and state", "Statuses", ChartKind::Bar, states),
        panel("Health checks", "The app's own states", ChartKind::Donut, own),
    );
    let steps = ChartSpec::new(rows.clone())
        .x("day")
        .y("duration")
        .aggregate(Aggregate::Max)
        .order(days.clone())
        .unit(" s")
        .steps([
            ChartStep::new(None).color("good"),
            ChartStep::new(Some(200.0)).color("warning"),
            ChartStep::new(Some(240.0)).color("critical"),
        ])
        .mark(ChartMark::new("Oct 8").label("Release"));
    let target = ChartSpec::new(rows)
        .x("day")
        .y("runs")
        .series("state")
        .order(days)
        .statuses(true)
        .format(figures())
        .target(ChartTarget::new(260.0).label("Target"))
        .mark(ChartMark::new("Oct 4"))
        .mark(ChartMark::new("Oct 11").color("info"));
    let under = pair(
        panel("Longest run", "Steps and a release", ChartKind::Line, steps),
        panel("Runs by state", "A target the axis reaches", ChartKind::Line, target),
    );
    board([top.into_any_element(), under.into_any_element()])
}
