//! The console's front page: how the last day went, what is going now, what failed and what comes
//! next, in panels a person arranges.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{AnyElement, App, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    Button, Cell, Column, ControlSize, Icon, PageHeader, RefreshBy, RefreshControl, Table, Toast, ToastKind, icons,
};
use sokkel_gpui_charts::data::{Cell as Value, Row};
use sokkel_gpui_charts::{
    ChartKind, ChartPanel, ChartSpec, ChartStep, DashboardArrange, DashboardEdit, DashboardEditActions, DashboardItem,
    DashboardPanel, DashboardWidget, PanelLegend, PanelSpan, Stack, StatColor, StatPanel,
};

use crate::console::{Console, Hand, LiveRun};
use crate::model::{HOUR, MINUTE, STATES, Status, Times, Trigger, clock, counted, js_round, took};
use crate::parts::{state, when};
use crate::schedule::{next_fire, say_schedule};

/// Every panel the overview can show, each fed by the console's runs and jobs. The first twelve are
/// the overview as it comes: the figures in a row, the charts, then the lists.
const WIDGETS: [(&str, &str, Icon, PanelSpan); 15] = [
    ("runs", "Runs", icons::LIST_CHECKS, PanelSpan::Sixth),
    ("success", "Success rate", icons::CIRCLE_CHECK, PanelSpan::Sixth),
    ("failed", "Failed", icons::CIRCLE_X, PanelSpan::Sixth),
    ("running", "Going now", icons::CIRCLE_DOT, PanelSpan::Sixth),
    ("queued", "Queued", icons::HOURGLASS, PanelSpan::Sixth),
    ("median", "Median duration", icons::TIMER, PanelSpan::Sixth),
    (
        "per-hour",
        "Runs per hour",
        icons::CHART_COLUMN_STACKED,
        PanelSpan::TwoThirds,
    ),
    ("by-job", "Failures by job", icons::CHART_PIE, PanelSpan::Third),
    ("durations", "Durations", icons::ACTIVITY, PanelSpan::Half),
    ("trouble", "Runs in trouble", icons::TRIANGLE_ALERT, PanelSpan::Half),
    ("going", "Running and queued", icons::CIRCLE_DOT, PanelSpan::Half),
    ("next", "Next up", icons::CLOCK, PanelSpan::Half),
    ("by-trigger", "Runs by trigger", icons::CHART_PIE, PanelSpan::Third),
    ("busiest", "Runs by job", icons::CHART_COLUMN, PanelSpan::Third),
    ("latest", "Latest runs", icons::LIST_ORDERED, PanelSpan::Half),
];

const TRIGGERS: [Trigger; 3] = [Trigger::Schedule, Trigger::Manual, Trigger::Retry];

fn default_layout() -> Vec<DashboardItem> {
    let first = WIDGETS.iter().take(12);
    first.map(|(id, _, _, span)| DashboardItem::new(*id, *span)).collect()
}

fn label(id: &str) -> SharedString {
    let widget = WIDGETS.iter().find(|widget| widget.0 == id);
    widget.map_or_else(SharedString::default, |widget| widget.1.into())
}

fn median(mut values: Vec<i64>) -> Option<i64> {
    values.sort_unstable();
    values.get(values.len() / 2).copied()
}

struct Fire {
    job: String,
    at: i64,
    schedule: String,
}

/// What the panels draw: the last day's runs, those going now, and the next to start.
struct Day {
    times: Times,
    recent: Vec<LiveRun>,
    going: Vec<LiveRun>,
    /// Each hour's name, oldest first.
    hours: Vec<String>,
    jobs: Vec<String>,
    fires: Vec<Fire>,
}

impl Day {
    fn of(console: &Console) -> Self {
        let now = console.now();
        let end = (now.div_euclid(MINUTE) + 1) * MINUTE;
        let start = end - 24 * HOUR;
        let runs = console.runs.iter();
        let recent = runs.filter(|run| run.run.created > start && run.run.created <= end);
        let first = (start + HOUR).div_euclid(HOUR) * HOUR;
        let jobs = console.backend.jobs.iter();
        let mut fires: Vec<Fire> = jobs
            .clone()
            .filter(|job| !job.paused)
            .filter_map(|job| {
                Some(Fire {
                    job: job.id.clone(),
                    at: next_fire(job.schedule.as_ref()?, now)?,
                    schedule: say_schedule(job.schedule.as_ref()),
                })
            })
            .collect();
        fires.sort_by_key(|fire| fire.at);
        fires.truncate(5);
        Self {
            times: console.prefs().times,
            recent: recent.cloned().collect(),
            going: console.runs.iter().filter(|run| run.live()).cloned().collect(),
            hours: (0..24).map(|hour| clock(first + hour * HOUR, false)).collect(),
            jobs: jobs.map(|job| job.id.clone()).collect(),
            fires,
        }
    }

    fn count(&self, keep: impl Fn(&LiveRun) -> bool) -> f64 {
        self.recent.iter().filter(|run| keep(run)).count() as f64
    }

    fn failed(&self) -> f64 {
        self.count(|run| run.at.state == Status::Failed)
    }

    fn within(hour: &str, run: &LiveRun) -> bool {
        clock(run.run.created.div_euclid(HOUR) * HOUR, false) == hour
    }

    fn spark(&self, keep: impl Fn(&LiveRun) -> bool) -> Vec<f64> {
        let hours = self.hours.iter();
        hours
            .map(|hour| self.count(|run| keep(run) && Self::within(hour, run)))
            .collect()
    }

    /// The share that succeeded of those that finished, in percent.
    fn success(&self) -> Option<f64> {
        let good = self.count(|run| run.at.state == Status::Succeeded);
        let all = good + self.failed();
        (all > 0.0).then_some(good / all * 100.0)
    }

    fn succeeded(&self) -> impl Iterator<Item = &LiveRun> {
        self.recent.iter().filter(|run| run.at.state == Status::Succeeded)
    }

    /// Each run against its job's usual time, so a job of seconds and one of minutes read on one
    /// scale.
    fn durations(&self) -> Vec<Row> {
        let mut usual: HashMap<&str, Vec<i64>> = HashMap::new();
        for run in self.succeeded() {
            usual.entry(&run.run.job).or_default().push(run.at.duration);
        }
        let usual: HashMap<&str, i64> = usual
            .into_iter()
            .filter_map(|(job, times)| Some((job, median(times)?)))
            .collect();
        let share = |run: &LiveRun| run.at.duration as f64 / usual[run.run.job.as_str()] as f64;
        self.succeeded()
            .map(|run| tally("job", &run.run.job, "share", js_round(share(run) * 100.0)))
            .collect()
    }

    fn by_job(&self, field: &str, keep: impl Fn(&LiveRun) -> bool) -> Vec<Row> {
        let jobs = self.jobs.iter();
        jobs.map(|job| tally("job", job, field, self.count(|run| keep(run) && run.run.job == *job)))
            .collect()
    }

    /// The latest failure of each job that failed.
    fn trouble(&self) -> Vec<LiveRun> {
        let mut latest: Vec<LiveRun> = Vec::new();
        for run in self.recent.iter().filter(|run| run.at.state == Status::Failed) {
            if !latest.iter().any(|one| one.run.job == run.run.job) {
                latest.push(run.clone());
            }
        }
        latest
    }
}

/// A chart's row: a name and a figure.
fn tally(name: &str, value: &str, field: &str, figure: f64) -> Row {
    Row::of([
        (name.to_owned(), Value::text(value)),
        (field.to_owned(), Value::from(figure)),
    ])
}

fn job_column(least: f32) -> Column<LiveRun> {
    Column::new("job", "Job", |run: &LiveRun| Cell::code(run.run.job.clone())).share(px(least), 1.0)
}

fn state_column() -> Column<LiveRun> {
    Column::drawn("state", "State", |run: &LiveRun, _, cx| {
        state(&run.run.id, run.at.state, cx)
    })
    .width(px(112.0))
}

fn when_column(day: &Day) -> Column<LiveRun> {
    let times = day.times;
    Column::new("when", "When", move |run: &LiveRun| Cell::element(when(run, times)))
        .width(px(96.0))
        .end()
}

fn listed<R: 'static>(
    id: &'static str,
    rows: Vec<R>,
    key: impl Fn(&R) -> SharedString + 'static,
    columns: Vec<Column<R>>,
) -> Table<R> {
    Table::new((id, 0usize), label(id), rows, key, columns)
        .list()
        .unframed()
        .stack_below(px(420.0))
}

fn run_list(id: &'static str, rows: Vec<LiveRun>, columns: Vec<Column<LiveRun>>, hand: &Hand) -> impl IntoElement {
    let hand = hand.clone();
    listed(id, rows, |run| run.run.id.clone().into(), columns).on_open(move |run, window, cx| {
        let id = run.run.id.clone();
        hand.act(move |console, _, _| console.open(&id))(window, cx);
    })
}

/// A chart in its panel, which its reader can keep as a picture.
fn chart(id: SharedString, title: SharedString, kind: ChartKind, spec: ChartSpec) -> ChartPanel {
    let name = id.clone();
    ChartPanel::new(id, title, kind, spec).on_export(move |export, window, cx| {
        let saved = export.save(&name, cx);
        window
            .spawn(cx, async move |cx| {
                let Err(error) = saved.await else { return };
                let failed = Toast::new(format!("The chart was not saved: {error}")).kind(ToastKind::Error);
                cx.update(|window, cx| failed.show(window, cx)).ok();
            })
            .detach();
    })
}

fn panel(id: &SharedString, day: &Day, hand: &Hand) -> AnyElement {
    let title = label(id);
    let going = |state: Status| day.going.iter().filter(|run| run.at.state == state).count() as f64;
    let to = |words: &'static str, path: &'static str| {
        let go = hand.go(path);
        Button::new(path, words)
            .size(ControlSize::Xs)
            .ghost()
            .on_click(move |_, window, cx| go(window, cx))
    };
    let step = |from: Option<f64>, color: &'static str| ChartStep::new(from).color(color);
    let id = id.clone();
    match id.as_ref() {
        "runs" => StatPanel::new(id, title, day.recent.len() as f64)
            .sparkline(day.spark(|_| true))
            .color("chart-2")
            .note("in 24 hours")
            .into_any_element(),
        "success" => StatPanel::new(id, title, day.success())
            .unit("%")
            .decimals(1)
            .thresholds([
                step(None, "critical"),
                step(Some(85.0), "warning"),
                step(Some(95.0), "good"),
            ])
            .note("of those finished")
            .into_any_element(),
        "failed" => StatPanel::new(id, title, day.failed())
            .thresholds([
                step(None, "good"),
                step(Some(1.0), "warning"),
                step(Some(10.0), "critical"),
            ])
            .color_mode(StatColor::Background)
            .sparkline(day.spark(|run| run.at.state == Status::Failed))
            .into_any_element(),
        "running" => StatPanel::new(id, title, going(Status::Running))
            .color("status-running")
            .into_any_element(),
        "queued" => StatPanel::new(id, title, going(Status::Queued))
            .color("status-queued")
            .into_any_element(),
        "median" => {
            let usual = median(day.succeeded().map(|run| run.at.duration).collect());
            StatPanel::new(id, title, usual.map(|ms| ms as f64 / 1000.0))
                .unit("s")
                .decimals(1)
                .into_any_element()
        }
        "per-hour" => {
            let rows = day.hours.iter().flat_map(|hour| {
                STATES.map(|state| {
                    let runs = day.count(|run| run.at.state == state && Day::within(hour, run));
                    Row::of([
                        ("hour".to_owned(), Value::text(hour)),
                        ("state".to_owned(), Value::text(state.word())),
                        ("runs".to_owned(), Value::from(runs)),
                    ])
                })
            });
            let spec = ChartSpec::new(rows.collect::<Vec<_>>())
                .x("hour")
                .y("runs")
                .series("state")
                .stack(Stack::Stacked)
                .order(day.hours.clone())
                .series_order(STATES.map(|state| state.word()))
                .statuses(true)
                .label_every(3);
            chart(id, title, ChartKind::Bar, spec)
                .subtitle("by state")
                .into_any_element()
        }
        "by-job" => {
            let rows = day.by_job("failures", |run| run.at.state == Status::Failed);
            let spec = ChartSpec::new(rows).x("job").y("failures").total("failed");
            chart(id, title, ChartKind::Donut, spec)
                .subtitle("24 hours")
                .empty(day.failed() == 0.0)
                .into_any_element()
        }
        "durations" => {
            let rows = day.durations();
            let none = rows.is_empty();
            let spec = ChartSpec::new(rows).x("job").y("share").unit("%");
            chart(id, title, ChartKind::Boxplot, spec)
                .subtitle("each run against its job's median")
                .info(
                    "How long each run that succeeded took, as a share of its job's median: 100% is a usual run, \
                     200% one that took twice as long.",
                )
                .legend(PanelLegend::None)
                .empty(none)
                .into_any_element()
        }
        "by-trigger" => {
            let rows = TRIGGERS.map(|trigger| {
                let runs = day.count(|run| run.run.trigger == trigger);
                tally("trigger", trigger.word(), "runs", runs)
            });
            let spec = ChartSpec::new(rows.to_vec()).x("trigger").y("runs").total("runs");
            chart(id, title, ChartKind::Donut, spec)
                .subtitle("24 hours")
                .empty(day.recent.is_empty())
                .into_any_element()
        }
        "busiest" => {
            let mut jobs: Vec<(&String, f64)> = day
                .jobs
                .iter()
                .map(|job| (job, day.count(|run| run.run.job == *job)))
                .filter(|(_, runs)| *runs > 0.0)
                .collect();
            jobs.sort_by(|a, b| b.1.total_cmp(&a.1));
            let none = jobs.is_empty();
            let rows: Vec<Row> = jobs
                .iter()
                .map(|(job, runs)| tally("job", job, "runs", *runs))
                .collect();
            let spec = ChartSpec::new(rows).x("job").y("runs").horizontal(true);
            chart(id, title, ChartKind::Bar, spec)
                .subtitle("24 hours")
                .legend(PanelLegend::None)
                .empty(none)
                .into_any_element()
        }
        "trouble" => {
            let rows = day.trouble();
            let columns = vec![
                Column::new("job", "Job", |run: &LiveRun| Cell::code(run.run.job.clone())).width(px(136.0)),
                Column::new("step", "Failed at", |run: &LiveRun| {
                    Cell::code(run.at.step.clone().unwrap_or_default())
                })
                .width(px(104.0)),
                Column::new("error", "What it said", |run: &LiveRun| {
                    Cell::text(run.run.error.clone().unwrap_or_default()).muted()
                })
                .share(px(96.0), 1.0),
                when_column(day),
            ];
            DashboardPanel::new(id, title)
                .subtitle(counted(rows.len() as i64, "job"))
                .flush()
                .action(to("All runs", "runs"))
                .when(rows.is_empty(), |panel| {
                    panel.empty("No job failed in the last 24 hours.")
                })
                .child(run_list("trouble", rows, columns, hand))
                .into_any_element()
        }
        "going" => {
            let columns = vec![
                job_column(128.0),
                state_column(),
                Column::new("step", "Step", |run: &LiveRun| match &run.at.step {
                    Some(step) => Cell::code(step.clone()).muted(),
                    None => Cell::missing(),
                })
                .width(px(112.0)),
                Column::new("took", "So far", |run: &LiveRun| {
                    Cell::text(took(run.at.duration as f64))
                })
                .width(px(80.0))
                .end(),
            ];
            DashboardPanel::new(id, title)
                .subtitle(counted(day.going.len() as i64, "run"))
                .flush()
                .when(day.going.is_empty(), |panel| {
                    panel.empty("Nothing is running. Start a job from Jobs or the palette.")
                })
                .child(run_list("going", day.going.clone(), columns, hand))
                .into_any_element()
        }
        "latest" => {
            let mut rows = day.recent.clone();
            rows.sort_by_key(|run| std::cmp::Reverse(run.run.created));
            rows.truncate(8);
            let columns = vec![
                job_column(128.0),
                state_column(),
                Column::new("by", "By", |run: &LiveRun| Cell::text(run.run.by.word()).muted()).width(px(96.0)),
                when_column(day),
            ];
            DashboardPanel::new(id, title)
                .subtitle("the last 24 hours")
                .flush()
                .action(to("All runs", "runs"))
                .when(rows.is_empty(), |panel| panel.empty("No run in the last 24 hours."))
                .child(run_list("latest", rows, columns, hand))
                .into_any_element()
        }
        "next" => {
            let fires: Vec<Fire> = day
                .fires
                .iter()
                .map(|fire| Fire {
                    job: fire.job.clone(),
                    schedule: fire.schedule.clone(),
                    ..*fire
                })
                .collect();
            let columns = vec![
                Column::new("job", "Job", |fire: &Fire| Cell::code(fire.job.clone())).share(px(128.0), 1.0),
                Column::new("schedule", "Schedule", |fire: &Fire| {
                    Cell::text(fire.schedule.clone()).muted()
                })
                .width(px(176.0)),
                Column::new("at", "At", |fire: &Fire| Cell::text(clock(fire.at, false)))
                    .width(px(72.0))
                    .end(),
            ];
            let opens = hand.clone();
            DashboardPanel::new(id, title)
                .subtitle("on the schedules")
                .flush()
                .action(to("Schedules", "schedules"))
                .when(fires.is_empty(), |panel| panel.empty("No schedule is on."))
                .child(
                    listed("next", fires, |fire| fire.job.clone().into(), columns)
                        .on_open(move |fire, window, cx| opens.go(format!("jobs/{}", fire.job))(window, cx)),
                )
                .into_any_element()
        }
        _ => gpui::Empty.into_any_element(),
    }
}

/// The layout the person kept, less what the console no longer shows.
fn kept(console: &Console) -> Vec<DashboardItem> {
    let kept = console.prefs().overview.unwrap_or_else(default_layout);
    kept.into_iter().filter(|item| !label(&item.id).is_empty()).collect()
}

pub fn draw(console: &Console, hand: &Hand) -> [AnyElement; 2] {
    let edit = &console.overview;
    let kept = kept(console);
    let refresh = RefreshControl::new("refresh")
        .interval(console.every)
        .on_refresh(hand.hear(|console, _: &RefreshBy, _, _| console.updated = console.now()))
        .on_interval(hand.hear(|console, every: &Duration, _, _| console.every = *every))
        .updated(format!("updated {}", clock(console.updated, true)));
    let actions = DashboardEditActions::new("edit", edit, &kept)
        .default_layout(&default_layout())
        .action(refresh)
        .on_change(hand.hear(|console, edit: &DashboardEdit, _, _| console.overview = edit.clone()))
        .on_save(hand.hear(|console, layout: &[DashboardItem], _, _| {
            console.set_prefs(|prefs| prefs.overview = Some(layout.to_vec()));
        }));
    let header = PageHeader::new("header", "Overview")
        .description(if edit.editing() {
            "Drag a panel by its grip to move it, set its width or remove it, and drag a widget in to add it."
        } else {
            "The last 24 hours of Tidevann's runs, on the UTC clock."
        })
        .action(actions);

    let layout = edit.layout(&kept);
    let shown = |id: &str| layout.iter().any(|item| item.id == id);
    let spare = WIDGETS.iter().filter(|(id, ..)| !shown(id));
    let spare = spare.map(|(id, label, icon, span)| DashboardWidget::new(*id, *label).icon(*icon).span(*span));
    let (day, draws, adds) = (Rc::new(Day::of(console)), hand.clone(), hand.clone());
    let draw = move |item: &DashboardItem, _: &mut Window, _: &mut App| panel(&item.id, &day, &draws);
    let add = {
        let layout = layout.to_vec();
        move |widget: &DashboardWidget, index: usize, window: &mut Window, cx: &mut App| {
            let mut layout = layout.clone();
            layout.insert(
                index.min(layout.len()),
                DashboardItem::new(widget.id.clone(), widget.span),
            );
            adds.act(move |console, _, _| console.overview.change(&layout))(window, cx);
        }
    };
    let arrange = DashboardArrange::new("overview", layout, |item| label(&item.id), draw)
        .arranging(edit.editing())
        .palette(spare.collect::<Vec<_>>(), add)
        .on_change(hand.hear(|console, layout: &[DashboardItem], _, _| console.overview.change(layout)));
    [header.into_any_element(), arrange.into_any_element()]
}
