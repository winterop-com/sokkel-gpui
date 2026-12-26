//! The panels of a dashboard: charts in the frame they share, readings and stat tiles, and every
//! way one stands apart from its data.

use std::time::Duration;

use gpui::{IntoElement, SharedString, div, prelude::*, px};
use sokkel_gpui::{ChangeWay, MenuItem, TextExt, TextRole, col, icons, row, tokens};
use sokkel_gpui_charts::{
    BarGauge, BarPanel, ChartKind, ChartPanel, ChartSpec, ChartStep, ChartTarget, DashboardGrid, DashboardPanel, Fill,
    GaugePanel, HeatmapPanel, LegendStat, PanelFigure, PanelLegend, PanelSeries, PanelSpan, Stack, StatColor,
    StatPanel, ThresholdLegend, TimeSeriesPanel,
};

use super::at;
use crate::{Story, still};

/// How long the nightly export and the inventory sync took, a run every hour, in seconds.
const EXPORT: [f64; 12] = [
    182.0, 176.0, 191.0, 214.0, 238.0, 226.0, 251.0, 244.0, 262.0, 233.0, 219.0, 204.0,
];
const SYNC: [f64; 12] = [
    121.0, 118.0, 133.0, 140.0, 152.0, 149.0, 161.0, 158.0, 166.0, 150.0, 143.0, 137.0,
];
const QUEUED: [f64; 12] = [3.0, 3.0, 5.0, 8.0, 8.0, 6.0, 11.0, 9.0, 9.0, 4.0, 2.0, 2.0];
const TREND: [f64; 10] = [18.0, 32.0, 21.0, 44.0, 30.0, 52.0, 38.0, 61.0, 70.0, 55.0];

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Time series panel", "Panels", (1040.0, 900.0), |_, cx| {
            still(cx, |_, _| time_series())
        })
        .act("hover", |s| s.move_to(at(300.0, 150.0)))
        .act("data", |s| {
            s.move_to(at(300.0, 150.0));
            s.click("Data");
        })
        .act("focus", |s| s.keys("tab tab"))
        .act("expanded", |s| {
            s.move_to(at(300.0, 150.0));
            s.click("Expand");
        }),
        Story::new("Time series panel", "States", (1040.0, 800.0), |_, cx| {
            still(cx, |_, _| time_series_states())
        })
        .act("details", |s| s.click("Technical details"))
        .act("loading", |s| s.advance(Duration::from_millis(900))),
        Story::new("Time series panel", "Long labels", (1040.0, 330.0), |_, cx| {
            still(cx, |_, _| long_labels())
        })
        .light_only(),
        Story::new("Time series panel", "Phone", (390.0, 650.0), |_, cx| {
            still(cx, |_, _| {
                DashboardGrid::new("phone")
                    .panel(PanelSpan::Half, durations("phone-duration").subtitle("seconds, today"))
                    .panel(
                        PanelSpan::Half,
                        queued("phone-queue").figure(PanelFigure::new("2").change("-2").good(true)),
                    )
            })
        })
        .phone(),
        Story::new("Bar panel", "Panels", (1040.0, 600.0), |_, cx| still(cx, |_, _| bars()))
            .act("hover", |s| s.move_to(at(300.0, 150.0))),
        Story::new("Heatmap panel", "Panels", (1040.0, 780.0), |_, cx| {
            still(cx, |_, _| heatmaps())
        })
        .act("hover", |s| s.move_to(at(300.0, 150.0))),
        Story::new("Gauge panel", "Panels", (1040.0, 410.0), |_, cx| {
            still(cx, |_, _| gauges())
        })
        .act("info", |s| s.hover("About this panel")),
        Story::new("Gauge panel", "Phone", (390.0, 400.0), |_, cx| {
            still(cx, |_, _| {
                DashboardGrid::new("phone")
                    .gauge(
                        PanelSpan::Third,
                        GaugePanel::new("cpu", "Worker CPU", 74.0).unit("%").thresholds(load()),
                    )
                    .gauge(
                        PanelSpan::Third,
                        GaugePanel::new("depth", "Queue depth", 23.0).label("mean"),
                    )
                    .gauge(PanelSpan::Third, GaugePanel::new("disk", "Disk", None).unit("%"))
            })
        })
        .phone(),
        Story::new("Bar gauge", "Panels", (1040.0, 560.0), |_, cx| {
            still(cx, |_, _| bar_gauges())
        }),
        Story::new("Stat panel", "Tiles", (1040.0, 320.0), |_, cx| {
            still(cx, |_, _| tiles())
        })
        .act("hover", |s| s.hover("Runs today: 3,526"))
        .act("focus", |s| s.keys("tab"))
        .act("menu", |s| s.click("Panel actions")),
        Story::new("Stat panel", "States", (1040.0, 320.0), |_, cx| {
            still(cx, |_, _| tile_states())
        })
        .act("loading", |s| s.advance(Duration::from_millis(900))),
        Story::new("Threshold legend", "Layouts", (560.0, 230.0), |_, cx| {
            still(cx, |_, _| legends())
        }),
        Story::new("Dashboard panel", "Panels", (1040.0, 580.0), |_, cx| {
            still(cx, |_, _| panels())
        })
        .act("hover", |s| s.move_to(at(200.0, 100.0)))
        .act("expanded", |s| {
            s.move_to(at(200.0, 100.0));
            s.click("Expand");
        })
        .act("loading", |s| s.advance(Duration::from_millis(900))),
    ]
}

fn steps<const N: usize>(base: &str, steps: [(f64, &str); N]) -> Vec<ChartStep> {
    std::iter::once(ChartStep::new(None).color(base))
        .chain(steps.map(|(from, color)| ChartStep::new(Some(from)).color(color)))
        .collect()
}

/// How busy a worker may be before it is hot.
fn load() -> Vec<ChartStep> {
    steps("good", [(60.0, "warning"), (85.0, "critical")])
}

fn hours(count: usize) -> Vec<String> {
    (1..=count).map(|hour| format!("{hour:02}:00")).collect()
}

fn durations(id: &'static str) -> TimeSeriesPanel {
    TimeSeriesPanel::new(
        id,
        "Run duration",
        hours(12),
        [
            PanelSeries::new("nightly-export", EXPORT),
            PanelSeries::new("sync-inventory", SYNC),
        ],
    )
    .unit(" s")
    .label_every(3)
}

fn queued(id: &'static str) -> TimeSeriesPanel {
    TimeSeriesPanel::new(id, "Queued runs", hours(12), [PanelSeries::new("queued", QUEUED)])
        .step()
        .min(0.0)
        .label_every(3)
}

fn time_series() -> impl IntoElement {
    let gaps = EXPORT
        .iter()
        .enumerate()
        .map(|(hour, took)| (!matches!(hour, 3 | 4 | 6)).then_some(*took));
    DashboardGrid::new("time-series")
        .panel(
            PanelSpan::Half,
            durations("duration")
                .subtitle("seconds, today")
                .info("How long each run took, from its start to its last row.")
                .thresholds(steps("good", [(200.0, "warning"), (240.0, "critical")]))
                .target(ChartTarget::new(280.0).label("Target").color("info"))
                .menu([MenuItem::action("Copy link", |_, _, _| {}).icon(icons::LINK).into()]),
        )
        .panel(
            PanelSpan::Half,
            queued("queue")
                .subtitle("every hour, held until the next reading")
                .max(16.0),
        )
        .panel(
            PanelSpan::Half,
            durations("stacked").subtitle("stacked, against last week").stacked(),
        )
        .panel(
            PanelSpan::Half,
            TimeSeriesPanel::new(
                "gaps",
                "Run duration",
                hours(12),
                [
                    PanelSeries::new("nightly-export", gaps),
                    PanelSeries::new("last week", SYNC).dashed().color("muted-foreground"),
                ],
            )
            .subtitle("three runs missed")
            .fill(Fill::None)
            .unit(" s")
            .label_every(3),
        )
        .panel(
            PanelSpan::Full,
            durations("table")
                .subtitle("seconds, today")
                .height(px(160.0))
                .legend(PanelLegend::Table(LegendStat::ALL.to_vec())),
        )
}

/// Days written out, wider than the space beside the first and the last point.
fn long_labels() -> impl IntoElement {
    let days = |id: &'static str| {
        TimeSeriesPanel::new(
            id,
            "Runs",
            ["Monday 14 December", "Wednesday 16 December", "Friday 18 December"],
            [PanelSeries::new("nightly-export", [81.0, 96.0, 74.0])],
        )
        .subtitle("each day")
    };
    DashboardGrid::new("long-labels")
        .panel(
            PanelSpan::Half,
            days("every")
                .label_every(1)
                .figure(PanelFigure::new("74").unit("runs").change("-22").good(false)),
        )
        .panel(PanelSpan::Half, days("chosen"))
}

fn time_series_states() -> impl IntoElement {
    DashboardGrid::new("time-series-states")
        .panel(
            PanelSpan::Third,
            durations("figure").figure(
                PanelFigure::new("204")
                    .unit("s")
                    .change("-7%")
                    .good(true)
                    .compared("vs. last hour"),
            ),
        )
        .panel(PanelSpan::Third, queued("stale").stale("Updated 12 min ago"))
        .panel(
            PanelSpan::Third,
            durations("failed")
                .subtitle("seconds, today")
                .failed("The run history could not be read.")
                .technical("GET https://api.example.org/runs/history: 503 Service Unavailable")
                .on_retry(|_, _, _| {}),
        )
        .panel(
            PanelSpan::Third,
            queued("rows").subtitle("the rows in its place").default_data(),
        )
        .panel(
            PanelSpan::Third,
            durations("loading").subtitle("still reading").loading(true),
        )
        .panel(PanelSpan::Third, queued("empty").empty(true))
        .panel(
            PanelSpan::Full,
            ChartPanel::new(
                "bars",
                "Runs by job",
                ChartKind::Bar,
                ChartSpec::new([
                    super::job_runs("nightly-export", 52.0),
                    super::job_runs("sync-inventory", 47.0),
                    super::job_runs("rebuild-index", 44.0),
                ])
                .x("job")
                .y("runs")
                .horizontal(true),
            )
            .subtitle("since midnight")
            .height(px(144.0)),
        )
}

fn bars() -> impl IntoElement {
    let runs = |id: &'static str| {
        BarPanel::new(
            id,
            "Runs by project",
            DAYS,
            [
                PanelSeries::new("harbor", [22.0, 26.0, 24.0, 31.0, 28.0, 9.0, 7.0]),
                PanelSeries::new("juniper", [14.0, 12.0, 17.0, 15.0, 19.0, 6.0, 5.0]),
                PanelSeries::new("larkspur", [8.0, 9.0, 7.0, 11.0, 10.0, 3.0, 2.0]),
            ],
        )
    };
    DashboardGrid::new("bars")
        .panel(PanelSpan::Half, runs("grouped").subtitle("side by side"))
        .panel(
            PanelSpan::Half,
            runs("stacked").subtitle("stacked").stack(Stack::Stacked),
        )
        .panel(
            PanelSpan::Half,
            runs("shares").subtitle("as shares").stack(Stack::Percent).horizontal(),
        )
        .panel(
            PanelSpan::Half,
            BarPanel::new("queue", "Queued runs", hours(12), [PanelSeries::new("queued", QUEUED)])
                .subtitle("every hour")
                .tight()
                .decimals(0)
                .label_every(3),
        )
}

const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// Runs by hour and weekday: the nights quiet, the export at two, working hours busy.
fn runs_by_hour() -> Vec<(usize, usize, f64)> {
    (0..7)
        .flat_map(|day| {
            (0..24).map(move |hour| {
                let busy = match hour {
                    2 => 28,
                    8..=17 if day < 5 => 20,
                    _ => 3,
                };
                (hour, day, f64::from(busy + ((day * 7 + hour * 5) % 9) as i32))
            })
        })
        .collect()
}

fn heatmaps() -> impl IntoElement {
    let hours: Vec<String> = (0..24).map(|hour| format!("{hour:02}:00")).collect();
    let heatmap = move |id: &'static str| {
        HeatmapPanel::new(id, "Runs by hour", hours.clone(), DAYS, runs_by_hour()).label_every(6)
    };
    DashboardGrid::new("heatmaps")
        .panel(PanelSpan::Half, heatmap("bottom").subtitle("Monday at the bottom"))
        .panel(
            PanelSpan::Half,
            heatmap("top")
                .subtitle("Monday at the top, stepped")
                .first_on_top()
                .scale(["good", "warning", "critical"])
                .label_every(4),
        )
        .panel(
            PanelSpan::Half,
            heatmap("bare").subtitle("no scale").show_scale(false).scale(["good"]),
        )
        .panel(PanelSpan::Half, heatmap("rows").subtitle("as rows").default_data())
        .panel(
            PanelSpan::Half,
            heatmap("failed")
                .failed("The metrics store did not answer.")
                .on_retry(|_, _, _| {}),
        )
        .panel(PanelSpan::Half, heatmap("empty").empty(true))
}

fn gauges() -> impl IntoElement {
    let cpu = |id: &'static str, value: f64| GaugePanel::new(id, "Worker CPU", value).unit("%").thresholds(load());
    DashboardGrid::new("gauges")
        .gauge(PanelSpan::Third, cpu("cpu", 74.0))
        .gauge(
            PanelSpan::Third,
            GaugePanel::new("depth", "Queue depth", 23.0)
                .max(60.0)
                .color("chart-4")
                .label("mean")
                .info("How many runs waited, on average over the last hour."),
        )
        .gauge(
            PanelSpan::Third,
            GaugePanel::new("latency", "p95 latency", 0.31)
                .max(0.5)
                .format(|seconds| format!("{seconds:.2} s")),
        )
        .gauge(
            PanelSpan::Third,
            GaugePanel::new("disk", "Disk", None).unit("%").thresholds(load()),
        )
        .gauge(PanelSpan::Third, cpu("stale", 41.0).stale("Updated 12 min ago"))
        .gauge(
            PanelSpan::Third,
            cpu("failed", 0.0)
                .failed("The metrics store did not answer.")
                .on_retry(|_, _, _| {}),
        )
}

fn bar_gauges() -> impl IntoElement {
    const WORKERS: [(&str, f64); 4] = [
        ("worker-1", 34.0),
        ("worker-2", 58.0),
        ("worker-3", 72.0),
        ("worker-4", 91.0),
    ];
    let load_of = |id: &'static str| BarGauge::new(id, "Worker load", WORKERS).unit("%").thresholds(load());
    DashboardGrid::new("bar-gauges")
        .panel(PanelSpan::Half, load_of("gradient").subtitle("gradient"))
        .panel(PanelSpan::Half, load_of("flat").subtitle("flat").flat())
        .panel(
            PanelSpan::Half,
            BarGauge::new(
                "duration",
                "Mean duration",
                [
                    ("nightly-export", Some(31.0)),
                    ("sync-inventory", None),
                    ("rebuild-index-of-every-project", Some(7.0)),
                    ("send-digest", Some(60.0)),
                ],
            )
            .max(60.0)
            .unit(" min")
            .info("From a run's start to its last row."),
        )
        .panel(
            PanelSpan::Half,
            BarGauge::new("depth", "Queue depth", WORKERS)
                .decimals(1)
                .color("chart-4")
                .stale("Updated 12 min ago"),
        )
        .panel(
            PanelSpan::Half,
            load_of("failed")
                .failed("The metrics store did not answer.")
                .technical("503 Service Unavailable")
                .on_retry(|_, _, _| {}),
        )
        .panel(PanelSpan::Half, load_of("empty").empty(true))
}

fn tiles() -> impl IntoElement {
    let menu = || [MenuItem::action("Copy link", |_, _, _| {}).icon(icons::LINK).into()];
    DashboardGrid::new("tiles")
        .panel(
            PanelSpan::Quarter,
            StatPanel::new("runs", "Runs", 55.0)
                .unit("/min")
                .color("chart-1")
                .sparkline(TREND)
                .change("+12%")
                .good(true),
        )
        .panel(
            PanelSpan::Quarter,
            StatPanel::new("latency", "api latency p95 in every project", 271.0)
                .unit("ms")
                .thresholds(steps("good", [(200.0, "warning"), (400.0, "critical")]))
                .sparkline(TREND)
                .change("+80%")
                .good(false)
                .compared("vs. yesterday"),
        )
        .panel(PanelSpan::Quarter, StatPanel::new("depth", "Queue depth", None))
        .panel(
            PanelSpan::Quarter,
            StatPanel::new("today", "Runs today", 3526.0)
                .on_select(|_, _, _| {})
                .info("Every run since midnight, whatever came of it.")
                .menu(menu())
                .change("0")
                .way(ChangeWay::Flat)
                .compared("vs. an hour ago"),
        )
        .panel(
            PanelSpan::Quarter,
            StatPanel::new("rate", "Success rate", 98.7)
                .unit("%")
                .thresholds(steps("critical", [(90.0, "warning"), (97.0, "good")]))
                .target(99.0)
                .target_range(95.0, 100.0)
                .sparkline(TREND)
                .change("+0.2%")
                .good(true),
        )
        .panel(
            PanelSpan::Quarter,
            StatPanel::new("covered", "Jobs covered", 72.0)
                .unit("%")
                .thresholds(steps("critical", [(60.0, "warning"), (90.0, "good")]))
                .color_mode(StatColor::Background)
                .target(80.0)
                .note("18 of 25 jobs")
                .change("+3%")
                .menu(menu()),
        )
        .panel(
            PanelSpan::Quarter,
            StatPanel::new("failed", "Failed now", 2.0)
                .thresholds(steps("good", [(1.0, "critical")]))
                .color_mode(StatColor::Background)
                .sparkline(TREND)
                .href("https://example.org/runs?state=failed"),
        )
        .panel(
            PanelSpan::Quarter,
            StatPanel::new(
                "plain",
                "Rows written by sync-inventory into every project since midnight",
                182_400.0,
            )
            .thresholds(steps("good", [(200.0, "warning")]))
            .color_mode(StatColor::None)
            .sparkline(TREND),
        )
}

fn tile_states() -> impl IntoElement {
    let failing = |id: &'static str| {
        StatPanel::new(id, "Failed now", 2.0)
            .thresholds(steps("good", [(1.0, "critical")]))
            .failed(true)
            .on_retry(|_, _, _| {})
    };
    DashboardGrid::new("tile-states")
        .panel(
            PanelSpan::Sixth,
            StatPanel::new("stale", "Runs today", 248.0).stale("Updated 12 min ago"),
        )
        .panel(PanelSpan::Sixth, failing("failed"))
        .panel(
            PanelSpan::Sixth,
            StatPanel::new("loading", "Running now", 3.0).loading(true),
        )
        .panel(
            PanelSpan::Sixth,
            StatPanel::new("missing", "Queue depth", None).stale(true),
        )
        .panel(
            PanelSpan::Sixth,
            StatPanel::new("narrow", "Rows imported by sync-inventory", 96.0)
                .change("+9%")
                .good(true)
                .compared("vs. yesterday at this time"),
        )
        .panel(
            PanelSpan::Sixth,
            StatPanel::new("filled", "Failed now", 2.0)
                .thresholds(steps("good", [(1.0, "critical")]))
                .color_mode(StatColor::Background)
                .stale(true)
                .change("+1")
                .good(false),
        )
        .panel(
            PanelSpan::Sixth,
            StatPanel::new("never", "Longest outage", None).none("None yet"),
        )
}

fn legends() -> impl IntoElement {
    let named = |steps: Vec<ChartStep>, names: [&str; 3]| -> Vec<ChartStep> {
        steps
            .into_iter()
            .zip(names)
            .map(|(step, name)| step.label(name))
            .collect()
    };
    let duration = steps("good", [(200.0, "warning"), (240.0, "critical")]);
    let succeeded = steps("critical", [(90.0, "warning"), (95.0, "good")]);
    col()
        .w_full()
        .gap(px(20.0))
        .child(
            ThresholdLegend::new("duration", named(duration, ["On time", "Slow", "Late"]))
                .title("Run duration")
                .unit(" s"),
        )
        .child(ThresholdLegend::new("rate", succeeded.clone()).unit("%").no_data())
        .child(
            ThresholdLegend::new("bar", named(succeeded, ["Failing", "Behind", "Healthy"]))
                .title("Runs that succeeded")
                .bar()
                .unit("%")
                .no_data(),
        )
}

/// The busiest jobs, as an app draws them in a panel of its own.
#[derive(IntoElement)]
pub(super) struct Busiest;

impl RenderOnce for Busiest {
    fn render(self, window: &mut gpui::Window, cx: &mut gpui::App) -> impl IntoElement {
        let t = tokens(window, cx);
        let jobs = [("nightly-export", 52), ("sync-inventory", 47), ("rebuild-index", 44)];
        col()
            .w_full()
            .gap(px(8.0))
            .text_role(&t, TextRole::Body)
            .children(jobs.map(|(job, runs)| {
                row()
                    .justify_between()
                    .child(div().text_color(t.color("muted-foreground")).child(job))
                    .child(div().tabular().child(SharedString::from(runs.to_string())))
            }))
    }
}

fn panels() -> impl IntoElement {
    DashboardGrid::new("panels")
        .panel(
            PanelSpan::Half,
            DashboardPanel::new("runs", "Runs")
                .subtitle("today")
                .figure(
                    PanelFigure::new("81")
                        .unit("runs")
                        .change("+40%")
                        .good(true)
                        .compared("vs. yesterday at this time"),
                )
                .expandable(true)
                .menu([MenuItem::action("Copy link", |_, _, _| {}).icon(icons::LINK).into()])
                .child(Busiest),
        )
        .panel(
            PanelSpan::Half,
            DashboardPanel::new("failures", "Failures")
                .figure(PanelFigure::new("3").change("-2").good(true))
                .footer("Press a job to see its runs.")
                .child(Busiest),
        )
        .panel(
            PanelSpan::Third,
            DashboardPanel::new("by-job", "Runs by job")
                .subtitle("since midnight")
                .figure(
                    PanelFigure::new("143")
                        .unit("runs")
                        .change("+12%")
                        .good(true)
                        .compared("vs. yesterday at this time"),
                )
                .child(Busiest),
        )
        .panel(
            PanelSpan::Third,
            DashboardPanel::new("empty", "Queue").subtitle("last hour").empty(true),
        )
        .panel(
            PanelSpan::Third,
            DashboardPanel::new("failed", "Workers")
                .subtitle("now")
                .failed("The workers could not be read.")
                .technical("503 Service Unavailable")
                .on_retry(|_, _, _| {}),
        )
        .panel(
            PanelSpan::Half,
            DashboardPanel::new("stale", "Busiest jobs")
                .subtitle("October")
                .stale("Updated 2 h ago")
                .child(Busiest),
        )
        .panel(
            PanelSpan::Half,
            DashboardPanel::new("loading", "Slowest jobs")
                .loading(true)
                .child(Busiest),
        )
}
