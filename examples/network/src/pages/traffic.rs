//! Bytes a second in and out over the time chosen, for the whole machine and by process, with the
//! figures at the time shown and the processes then. The timeline at the foot moves the time shown
//! back; the charts end there.

use gpui::{App, SharedString, Window, prelude::*, px};
use sokkel_gpui::{Column, PageHeader, ShellPage, Sort, StackPlace, Table, Toast, ToastKind, zone};
use sokkel_gpui_charts::{
    ChartExport, DashboardGrid, DashboardPanel, LegendStat, PanelLegend, PanelSeries, PanelSpan, StatPanel,
    TimeSeriesPanel,
};
use sokkel_gpui_tracking::FlowGroup;
use tidevann_shared::order::locale_compare;

use super::choose;
use crate::app::{Hand, Network};
use crate::format::{bytes, clock, rate};
use crate::model::SPANS;
use crate::watch::Snapshot;

/// The colors of the processes named in a chart, the busiest first; the rest share one more line.
const COLORS: [&str; 5] = ["chart-1", "chart-2", "chart-3", "chart-4", "chart-5"];

fn name(group: &FlowGroup) -> SharedString {
    match group.key.is_empty() {
        true => "Unknown".into(),
        false => group.key.clone(),
    }
}

/// Each process's figure over the time shown, the busiest five by name and the rest as Other.
fn by_process(shown: &[&Snapshot], figure: fn(&FlowGroup) -> f64) -> Vec<PanelSeries> {
    let mut totals: Vec<(SharedString, f64)> = Vec::new();
    for group in shown.iter().flat_map(|one| one.processes.iter()) {
        let (name, moved) = (name(group), figure(group));
        match totals.iter_mut().find(|(one, _)| *one == name) {
            Some((_, total)) => *total += moved,
            None => totals.push((name, moved)),
        }
    }
    totals.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| locale_compare(&a.0, &b.0, false)));
    let others = totals.split_off(totals.len().min(COLORS.len()));
    let sum = |one: &Snapshot, of: &dyn Fn(&SharedString) -> bool| -> f64 {
        let groups = one.processes.iter().filter(|group| of(&name(group)));
        groups.map(figure).sum()
    };
    let named = totals.iter().zip(COLORS).map(|((process, _), color)| {
        let values = shown.iter().map(|one| sum(one, &|name| name == process));
        PanelSeries::new(process.to_string(), values).color(color)
    });
    let rest = (!others.is_empty()).then(|| {
        let among = |name: &SharedString| others.iter().any(|(other, _)| other == name);
        PanelSeries::new("Other", shown.iter().map(|one| sum(one, &among))).color("muted-foreground")
    });
    named.chain(rest).collect()
}

fn columns() -> [Column<FlowGroup>; 5] {
    let figure = |id: &'static str, header: &'static str, width: f32, of: fn(&FlowGroup) -> f64| {
        let column = Column::new(id, header, move |group: &FlowGroup| match id {
            "in" | "out" => rate(of(group)),
            _ => of(group).to_string(),
        });
        column.width(px(width)).end().sort(of).stack(StackPlace::Secondary)
    };
    [
        Column::new("process", "Process", name)
            .share(px(128.0), 1.0)
            .sort(|group: &FlowGroup| group.key.clone()),
        figure("connections", "Connections", 112.0, |group| group.connections as f64),
        figure("hosts", "Hosts", 80.0, |group| group.remote_addresses.len() as f64),
        figure("in", "In", 112.0, |group| group.rate.received),
        figure("out", "Out", 112.0, |group| group.rate.sent),
    ]
}

/// Keeps a chart as a picture, and says where it could not.
fn save(name: &'static str) -> impl Fn(&ChartExport, &mut Window, &mut App) + 'static {
    move |export, window, cx| {
        let saved = export.save(name, cx);
        window
            .spawn(cx, async move |cx| {
                let Err(error) = saved.await else { return };
                let failed = Toast::new(format!("The chart was not saved: {error}")).kind(ToastKind::Error);
                cx.update(|window, cx| failed.show(window, cx)).ok();
            })
            .detach();
    }
}

pub fn draw(app: &Network, hand: &Hand, cx: &App) -> ShellPage {
    let zone = zone(cx);
    let (shown_at, now) = (app.shown_at, app.shown());
    let shown = app.watch.window(shown_at.unwrap_or(app.watch.at()), app.prefs.span);
    let span = SPANS.iter().find(|(seconds, _)| *seconds == app.prefs.span);
    let span = span.map_or_else(|| format!("{} s", app.prefs.span), |(_, label)| (*label).to_owned());
    let header = PageHeader::new("header", "Traffic")
        .count(match shown_at {
            None => format!("The last {span}"),
            Some(at) => format!("{span} up to {}", clock(at, &zone)),
        })
        .action(choose(
            "span",
            "Time shown",
            SPANS,
            app.prefs.span,
            |app, span| app.prefs.span = span,
            hand,
        ));

    let received: Vec<f64> = shown.iter().map(|one| one.rate.received).collect();
    let sent: Vec<f64> = shown.iter().map(|one| one.rate.sent).collect();
    let peak = |values: &[f64]| values.iter().copied().fold(0.0, f64::max);
    let stat = |id: &'static str, title: String, value: f64, color: &'static str| {
        StatPanel::new(id, title, value).format(rate).color(color)
    };
    let every = ((shown.len() as f64 / 6.0).round() as usize).max(1);
    let panel = |id: &'static str, title: &'static str, about: &'static str, series: Vec<PanelSeries>| {
        let x = shown.iter().map(|one| clock(one.at, &zone));
        TimeSeriesPanel::new(id, title, x, series)
            .subtitle(about)
            .format(rate)
            .label_every(every)
            .height(px(224.0))
            .empty(shown.is_empty())
            .on_export(save(id))
    };
    let whole = [
        PanelSeries::new("In", received.iter().copied()).color("chart-1"),
        PanelSeries::new("Out", sent.iter().copied()).color("chart-2"),
    ];
    let figures = vec![LegendStat::Max, LegendStat::Avg, LegendStat::Current];
    let whole = panel(
        "traffic-total",
        "Whole machine",
        "bytes a second, in and out",
        whole.into(),
    )
    .legend(PanelLegend::Table(figures));
    let into = by_process(&shown, |group| group.rate.received);
    let into = panel("traffic-in", "In by process", "bytes a second received", into).stacked();
    let out = by_process(&shown, |group| group.rate.sent);
    let out = panel("traffic-out", "Out by process", "bytes a second sent", out).stacked();

    let moved = now.processes.iter().map(|group| group.bytes.sum()).sum();
    let table = Table::new("processes", "Processes", now.processes.clone(), name, columns())
        .list()
        .unframed()
        .default_sort(Sort::down("in"))
        .foot(format!("{} moved in the last 10 seconds", bytes(moved)))
        .empty("No process has a connection open.");
    let processes = DashboardPanel::new("processes", "Processes")
        .subtitle(match shown_at {
            None => "now".to_owned(),
            Some(at) => format!("at {}", clock(at, &zone)),
        })
        .flush()
        .child(table);

    let (in_now, out_now) = (now.rate.received, now.rate.sent);
    let (peak_in, peak_out) = (peak(&received), peak(&sent));
    let grid = DashboardGrid::new("traffic")
        .panel(
            PanelSpan::Quarter,
            stat("in-now", "In now".into(), in_now, "chart-1").sparkline(received),
        )
        .panel(
            PanelSpan::Quarter,
            stat("out-now", "Out now".into(), out_now, "chart-2").sparkline(sent),
        )
        .panel(
            PanelSpan::Quarter,
            stat("peak-in", format!("Peak in, {span}"), peak_in, "chart-3"),
        )
        .panel(
            PanelSpan::Quarter,
            stat("peak-out", format!("Peak out, {span}"), peak_out, "chart-4"),
        )
        .panel(PanelSpan::Full, whole)
        .panel(PanelSpan::Half, into)
        .panel(PanelSpan::Half, out)
        .panel(PanelSpan::Full, processes);
    ShellPage::new().child(header).child(grid)
}
