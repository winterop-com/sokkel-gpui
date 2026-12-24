//! A panel drawn by its kind from what it read.

use std::rc::Rc;

use gpui::{AnyElement, App, Pixels, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{Cell, Column, LogView, MenuItem, Sort, StackPlace, Table, Toast, ToastKind, dot, row, tokens};
use sokkel_gpui_charts::{
    BarGauge, BarPanel, ChartExport, ChartStep, DashboardPanel, GaugePanel, HeatmapPanel, LegendStat, PanelLegend,
    PanelSeries, Stack, StatPanel, TimeSeriesPanel, data::format_value, threshold_color,
};

use crate::app::Hand;
use crate::choice::Choice;
use crate::model::{Panel, PanelKind};
use crate::panel_data::{GroupRow, PanelData, Shape};
use crate::query::{Reduce, SeriesData};

/// Where a panel is drawn: on its dashboard with a menu, or across the editor's preview and taller.
pub struct View<'a> {
    pub hand: &'a Hand,
    pub loading: bool,
    /// Open in its window.
    pub expanded: bool,
    pub menu: Vec<MenuItem>,
    pub preview: bool,
}

/// Saves a chart under its panel's id, where the person says.
fn save(name: SharedString) -> impl Fn(&ChartExport, &mut Window, &mut App) + 'static {
    move |export, window, cx| {
        let saved = export.save(&name, cx);
        window
            .spawn(cx, async move |cx| {
                let Err(error) = saved.await else { return };
                let failed = Toast::new(format!("The chart was not saved: {error}")).kind(ToastKind::Error);
                cx.update(|window, cx| failed.show(window, cx)).ok();
            })
            .detach();
    }
}

fn drawn(series: &[(SeriesData, Option<String>)]) -> Vec<PanelSeries> {
    let drawn = series.iter().map(|(one, color)| {
        let series = PanelSeries::new(one.name.clone(), one.values.iter().copied());
        match color {
            Some(color) => series.color(color.clone()),
            None => series,
        }
    });
    drawn.collect()
}

/// A table of the groups, the highest last value first.
fn groups(rows: &[GroupRow], data: &PanelData, steps: Vec<ChartStep>) -> Table<GroupRow> {
    let (unit, decimals) = (data.unit.clone(), data.decimals);
    let figure = |id: &'static str, header: &'static str, read: fn(&GroupRow) -> f64| {
        let unit = unit.clone();
        Column::new(id, header, move |row: &GroupRow| {
            Cell::text(format!("{}{unit}", format_value(read(row), Some(decimals))))
        })
        .width(px(96.0))
        .end()
        .sort(read)
    };
    let name = Column::drawn("name", "Name", move |group: &GroupRow, window, cx| {
        let t = tokens(window, cx);
        let tone = threshold_color(Some(group.last), &steps).map(|token| dot(px(8.0), t.color(token)));
        let name = div().font_family(t.mono(400.0)).truncate().child(group.name.clone());
        Cell::element(row().min_w_0().gap(px(8.0)).children(tone).child(name))
    })
    .share(px(128.0), 1.0)
    .sort(|group| group.name.clone())
    .stack(StackPlace::Primary);
    let columns = [
        name,
        figure("last", "Last", |row| row.last),
        figure("mean", "Mean", |row| row.mean),
        figure("max", "Max", |row| row.max),
        figure("min", "Min", |row| row.min),
    ];
    Table::new(
        "groups",
        "Groups",
        rows.to_vec(),
        |row: &GroupRow| row.name.clone().into(),
        columns,
    )
    .named(|row| row.name.clone())
    .default_sort(Sort::down("last"))
    .stack_below(px(400.0))
    .min_width(None)
    .unframed()
    .fill()
}

pub fn draw(panel: &Panel, data: &PanelData, view: View) -> AnyElement {
    let id = SharedString::from(format!("panel-{}", panel.id));
    let title = panel.title.clone();
    let steps = || panel.thresholds.iter().map(|step| step.drawn());
    let own = panel.id.clone();
    let expand = view
        .hand
        .hear(move |app, open: &bool, _, _| app.viewing = open.then(|| own.clone()));
    let tall = |on_board: Option<Pixels>| if view.preview { Some(px(320.0)) } else { on_board };
    let file = || save(panel.id.clone().into());

    // a panel of the app's own content, which fills the window it is opened in
    let filled = |content: AnyElement, height: Pixels| {
        let height = tall(Some(height)).filter(|_| !view.expanded);
        let content = div().flex().flex_col().w_full().child(content);
        DashboardPanel::new(id.clone(), title.clone())
            .flush()
            .expandable(true)
            .empty(data.empty)
            .child(match height {
                Some(height) => content.h(height),
                None => content.flex_1().min_h_0(),
            })
    };

    match &data.shape {
        Shape::Series { x, series } if panel.kind == PanelKind::Bar => {
            let bars = BarPanel::new(id, title, x.clone(), drawn(series))
                .unit(data.unit.clone())
                .decimals(data.decimals)
                .empty(data.empty)
                .loading(view.loading)
                .menu(view.menu)
                .expanded(view.expanded)
                .on_expanded_change(expand)
                .on_export(file());
            let bars = if panel.stacked {
                bars.stack(Stack::Stacked)
            } else {
                bars
            };
            match tall(None) {
                Some(height) => bars.height(height).into_any_element(),
                None => bars.into_any_element(),
            }
        }
        Shape::Series { x, series } => {
            let stats = vec![LegendStat::Avg, LegendStat::Max, LegendStat::Current];
            let legend = if series.len() > 3 || view.preview {
                PanelLegend::Table(stats)
            } else {
                PanelLegend::List
            };
            let lines = TimeSeriesPanel::new(id, title, x.clone(), drawn(series))
                .unit(data.unit.clone())
                .decimals(data.decimals)
                .fill(panel.fill.drawn())
                .thresholds(steps())
                .legend(legend)
                .empty(data.empty)
                .loading(view.loading)
                .menu(view.menu)
                .expanded(view.expanded)
                .on_expanded_change(expand)
                .on_export(file());
            let lines = if panel.stacked { lines.stacked() } else { lines };
            match tall(None) {
                Some(height) => lines.height(height).into_any_element(),
                None => lines.into_any_element(),
            }
        }
        Shape::Stat {
            value,
            sparkline,
            delta,
            good,
        } => {
            let mut stat = StatPanel::new(id, title, *value)
                .decimals(data.decimals)
                .thresholds(steps())
                .color(panel.color.clone())
                .color_mode(panel.tile_color.drawn())
                .sparkline(sparkline.iter().copied())
                .loading(view.loading)
                .menu(view.menu);
            let unit = data.unit.trim();
            if !unit.is_empty() {
                stat = stat.unit(unit.to_owned());
            }
            if let Some(delta) = delta {
                stat = stat.change(delta.clone());
            }
            if let Some(good) = good {
                stat = stat.good(*good);
            }
            if view.preview {
                div().flex().min_h(px(224.0)).child(stat).into_any_element()
            } else {
                stat.into_any_element()
            }
        }
        Shape::Gauge { value } => {
            let mut gauge = GaugePanel::new(id, title, *value)
                .min(panel.min)
                .max(panel.max)
                .thresholds(steps())
                .color(panel.color.clone())
                .unit(data.unit.clone())
                .decimals(data.decimals)
                .loading(view.loading)
                .menu(view.menu)
                .expandable(true)
                .expanded(view.expanded)
                .on_expanded_change(expand)
                .on_export(file());
            if panel.reduce != Reduce::Last {
                gauge = gauge.label(panel.reduce.word().to_lowercase());
            }
            if view.preview {
                gauge = gauge.height(px(288.0));
            }
            gauge.into_any_element()
        }
        Shape::BarGauge { bars } => BarGauge::new(id, title, bars.clone())
            .min(panel.min)
            .max(panel.max)
            .thresholds(steps())
            .color(panel.color.clone())
            .unit(data.unit.clone())
            .decimals(data.decimals)
            .empty(data.empty)
            .loading(view.loading)
            .menu(view.menu)
            .expandable(true)
            .expanded(view.expanded)
            .on_expanded_change(expand)
            .into_any_element(),
        Shape::Heatmap { x, y, cells } => {
            let scale: Vec<String> = if panel.thresholds.len() > 1 {
                panel.thresholds.iter().map(|step| step.color.clone()).collect()
            } else {
                vec![panel.color.clone()]
            };
            let heat = HeatmapPanel::new(id, title, x.clone(), y.clone(), cells.iter().copied())
                .scale(scale)
                .unit(data.unit.clone())
                .decimals(data.decimals)
                .empty(data.empty)
                .loading(view.loading)
                .menu(view.menu)
                .expanded(view.expanded)
                .on_expanded_change(expand)
                .on_export(file());
            match tall(None) {
                Some(height) => heat.height(height).into_any_element(),
                None => heat.into_any_element(),
            }
        }
        Shape::Table { rows } => {
            let table = groups(rows, data, steps().collect());
            filled(table.into_any_element(), px(224.0))
                .loading(view.loading)
                .menu(view.menu)
                .expanded(view.expanded)
                .on_expanded_change(expand)
                .into_any_element()
        }
        Shape::Logs { lines } => {
            let log = LogView::new("log", Rc::clone(lines)).follow(true).wrap().unframed();
            filled(log.into_any_element(), px(256.0))
                .loading(view.loading)
                .menu(view.menu)
                .expanded(view.expanded)
                .on_expanded_change(expand)
                .into_any_element()
        }
    }
}
