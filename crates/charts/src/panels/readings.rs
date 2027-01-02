//! The dashboard panels for readings: time series, bars, heatmap, gauge and bar gauge
//! (sokkel-design `parts/time-series-panel`, `heatmap-panel`, `gauge-panel`, `bar-gauge`).

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, ElementId, Hsla, Role, SharedString, Window, div, linear_color_stop, linear_gradient, prelude::*, px, relative,
};
use sokkel_gpui::{PaintExt, TextExt, TextRole, Tokens, Weight, col, locale, tokens};

use super::chart_panel::{ChartOptions, ChartPanel, PanelLegend, chart_frame, chart_options, press_option};
use super::frame::{Frame, Hears, frame_options};
use super::threshold_color;
use crate::data::{Cell, Row, format_value_in, share_on};
use crate::{
    ChartExport, ChartKind, ChartSpec, ChartStep, ChartTarget, Fill, Format, SERIES_ORDER, Stack, min_step_of,
    token_color,
};

const CATEGORY: &str = "category";
const SERIES: &str = "series";
const FIGURE: &str = "value";

/// How a panel writes its figures.
#[derive(Clone, Default)]
struct Writing {
    unit: String,
    decimals: Option<usize>,
    format: Option<Format>,
}

impl Writing {
    fn write(&self, value: f64, cx: &App) -> String {
        match &self.format {
            Some(format) => format(value),
            None => format!("{}{}", format_value_in(value, self.decimals, locale(cx)), self.unit),
        }
    }

    /// The axis' ticks never stand closer than one step of the last place written.
    fn over(self, spec: ChartSpec, cx: &App) -> ChartSpec {
        let spec = match self.decimals {
            Some(decimals) => spec.min_step(min_step_of(decimals)),
            None => spec,
        };
        match self.format {
            Some(format) => spec.format(move |value| format(value)),
            None => {
                let locale = locale(cx).to_owned();
                spec.format(move |value| format_value_in(value, self.decimals, &locale))
                    .unit(self.unit)
            }
        }
    }
}

/// How the figures are written as builder methods, on a panel that holds a [`Writing`] in
/// `writing`.
macro_rules! writing_options {
    () => {
        /// The unit after each figure: `%`, ` ms`.
        pub fn unit(mut self, unit: impl Into<String>) -> Self {
            self.writing.unit = unit.into();
            self
        }

        pub fn decimals(mut self, decimals: usize) -> Self {
            self.writing.decimals = Some(decimals);
            self
        }

        /// Writes every figure, with its unit.
        pub fn format(mut self, format: impl Fn(f64) -> String + 'static) -> Self {
            self.writing.format = Some(Rc::new(format));
            self
        }
    };
}

fn titled(title: impl Into<SharedString>) -> Frame {
    Frame {
        title: title.into(),
        expandable: true,
        ..Frame::default()
    }
}

/// One line of a time series, or the bars of one color.
#[derive(Clone, Debug)]
pub struct PanelSeries {
    name: String,
    values: Vec<Option<f64>>,
    color: Option<String>,
    stack: Option<String>,
    dashed: bool,
}

impl PanelSeries {
    /// A series with a value for each time, or `None` when there is none.
    pub fn new<V: Into<Option<f64>>>(name: impl Into<String>, values: impl IntoIterator<Item = V>) -> Self {
        Self {
            name: name.into(),
            values: values.into_iter().map(Into::into).collect(),
            color: None,
            stack: None,
            dashed: false,
        }
    }

    /// The color token of the series, in place of the color for its position.
    pub fn color(mut self, token: impl Into<String>) -> Self {
        self.color = Some(token.into());
        self
    }

    /// The stack of the series, separate from the stack of the panel.
    pub fn stack(mut self, stack: impl Into<String>) -> Self {
        self.stack = Some(stack.into());
        self
    }

    /// Makes the series a reference: a thin dashed line without an area.
    pub fn dashed(mut self) -> Self {
        self.dashed = true;
        self
    }
}

/// Values over time: lines above an area, alone or stacked, with thresholds and targets.
#[derive(IntoElement)]
pub struct TimeSeriesPanel {
    id: ElementId,
    frame: Frame,
    options: ChartOptions,
    writing: Writing,
    x: Vec<String>,
    series: Vec<PanelSeries>,
    fill: Fill,
    stacked: bool,
    step: bool,
    spec: ChartSpec,
}

impl TimeSeriesPanel {
    /// A panel with the times in `x`, as text for a reader.
    pub fn new(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        x: impl IntoIterator<Item = impl Into<String>>,
        series: impl IntoIterator<Item = PanelSeries>,
    ) -> Self {
        Self {
            id: id.into(),
            frame: titled(title),
            options: ChartOptions::default(),
            writing: Writing::default(),
            x: x.into_iter().map(Into::into).collect(),
            series: series.into_iter().collect(),
            fill: Fill::Gradient,
            stacked: false,
            step: false,
            spec: ChartSpec::default(),
        }
    }

    frame_options!();
    chart_options!();
    press_option!();
    writing_options!();

    /// The fill below each line. The default fades.
    pub fn fill(mut self, fill: Fill) -> Self {
        self.fill = fill;
        self
    }

    pub fn stacked(mut self) -> Self {
        self.stacked = true;
        self
    }

    /// Keeps each value flat until the next one.
    pub fn step(mut self) -> Self {
        self.step = true;
        self
    }

    /// The threshold scale of the figures. Each step after the first is a dashed line across the
    /// chart.
    pub fn thresholds(mut self, steps: impl IntoIterator<Item = ChartStep>) -> Self {
        self.spec = self.spec.steps(steps);
        self
    }

    /// A line across the chart at a value, with its label at its end. The axis always includes the
    /// value.
    pub fn target(mut self, target: ChartTarget) -> Self {
        self.spec = self.spec.target(target);
        self
    }

    pub fn min(mut self, min: f64) -> Self {
        self.spec = self.spec.min(min);
        self
    }

    pub fn max(mut self, max: f64) -> Self {
        self.spec = self.spec.max(max);
        self
    }

    /// Shows the label of every `every`th time. The default is as many labels as fit.
    pub fn label_every(mut self, every: usize) -> Self {
        self.spec = self.spec.label_every(every);
        self
    }
}

/// A panel's series as rows a chart reads: one for each time of each series.
fn series_rows(x: &[String], series: &[PanelSeries]) -> Vec<Row> {
    series
        .iter()
        .flat_map(|one| {
            x.iter().enumerate().map(move |(at, time)| {
                let value = one.values.get(at).copied().flatten();
                Row::of([
                    (CATEGORY, Cell::from(time.as_str())),
                    (SERIES, Cell::from(one.name.as_str())),
                    (FIGURE, value.map_or(Cell::Null, Cell::Number)),
                ])
            })
        })
        .collect()
}

/// `spec` over a panel's series, each in its own color, or its place's.
fn series_spec(mut spec: ChartSpec, x: Vec<String>, series: Vec<PanelSeries>) -> ChartSpec {
    spec.rows = series_rows(&x, &series).into();
    spec = spec
        .x(CATEGORY)
        .y(FIGURE)
        .series(SERIES)
        .order(x)
        .series_order(series.iter().map(|one| one.name.clone()));
    for (at, one) in series.into_iter().enumerate() {
        let color = one
            .color
            .unwrap_or_else(|| SERIES_ORDER[at % SERIES_ORDER.len()].to_owned());
        spec = spec.color(one.name.clone(), color);
        if let Some(stack) = one.stack {
            spec = spec.stacked_in(one.name.clone(), stack);
        }
        if one.dashed {
            spec = spec.dashed(one.name);
        }
    }
    spec
}

fn field_names(spec: ChartSpec, cx: &App) -> ChartSpec {
    [
        (CATEGORY, "panel.category"),
        (SERIES, "panel.series"),
        (FIGURE, "panel.value"),
    ]
    .into_iter()
    .fold(spec, |spec, (field, id)| {
        spec.field_name(field, sokkel_gpui::word(cx, id))
    })
}

impl RenderOnce for TimeSeriesPanel {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        // a stacked area is filled evenly, so each band reads against the one under it
        let mut spec = self.spec.fill(match self.fill {
            Fill::Gradient if self.stacked => Fill::Solid,
            fill => fill,
        });
        if self.stacked {
            spec = spec.stack(Stack::Stacked);
        }
        let spec = series_spec(spec, self.x, self.series);
        let kind = match self.fill {
            _ if self.step => ChartKind::Step,
            Fill::None => ChartKind::Line,
            _ => ChartKind::Area,
        };
        ChartPanel {
            id: self.id,
            frame: self.frame,
            kind,
            spec: field_names(self.writing.over(spec, cx), cx),
            options: self.options,
        }
    }
}

/// Bars for categories. The bars of the series are side by side, stacked, or shares of the total of
/// each category.
#[derive(IntoElement)]
pub struct BarPanel {
    id: ElementId,
    frame: Frame,
    options: ChartOptions,
    writing: Writing,
    x: Vec<String>,
    series: Vec<PanelSeries>,
    spec: ChartSpec,
}

impl BarPanel {
    /// A panel with the categories in `x`, as text for a reader.
    pub fn new(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        x: impl IntoIterator<Item = impl Into<String>>,
        series: impl IntoIterator<Item = PanelSeries>,
    ) -> Self {
        Self {
            id: id.into(),
            frame: titled(title),
            options: ChartOptions::default(),
            writing: Writing::default(),
            x: x.into_iter().map(Into::into).collect(),
            series: series.into_iter().collect(),
            spec: ChartSpec::default(),
        }
    }

    frame_options!();
    chart_options!();
    press_option!();
    writing_options!();

    /// Stacks the series, or shows them as shares.
    pub fn stack(mut self, stack: Stack) -> Self {
        self.spec = self.spec.stack(stack);
        self
    }

    /// Makes the bars horizontal, with the first category at the top.
    pub fn horizontal(mut self) -> Self {
        self.spec = self.spec.horizontal(true);
        self
    }

    /// Makes the bars almost touch, as in a histogram.
    pub fn tight(mut self) -> Self {
        self.spec = self.spec.tight(true);
        self
    }

    /// Shows the label of every `every`th category. The default is as many labels as fit.
    pub fn label_every(mut self, every: usize) -> Self {
        self.spec = self.spec.label_every(every);
        self
    }
}

impl RenderOnce for BarPanel {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut options = self.options;
        // a list of one says what the title says
        if self.series.len() < 2 && options.legend == PanelLegend::List {
            options.legend = PanelLegend::None;
        }
        let spec = series_spec(self.spec, self.x, self.series);
        ChartPanel {
            id: self.id,
            frame: self.frame,
            kind: ChartKind::Bar,
            spec: field_names(self.writing.over(spec, cx), cx),
            options,
        }
    }
}

/// A value for each pair of an x and a y category, as a shade on a scale beside it.
#[derive(IntoElement)]
pub struct HeatmapPanel {
    id: ElementId,
    frame: Frame,
    options: ChartOptions,
    writing: Writing,
    x: Vec<String>,
    y: Vec<String>,
    cells: Vec<(usize, usize, f64)>,
    first_on_top: bool,
    spec: ChartSpec,
}

impl HeatmapPanel {
    /// A heatmap. Each item of `cells` is the position across, the position in `y`, and the value.
    pub fn new(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        x: impl IntoIterator<Item = impl Into<String>>,
        y: impl IntoIterator<Item = impl Into<String>>,
        cells: impl IntoIterator<Item = (usize, usize, f64)>,
    ) -> Self {
        Self {
            id: id.into(),
            frame: titled(title),
            options: ChartOptions::default(),
            writing: Writing::default(),
            x: x.into_iter().map(Into::into).collect(),
            y: y.into_iter().map(Into::into).collect(),
            cells: cells.into_iter().collect(),
            first_on_top: false,
            spec: ChartSpec::default().scale(["warning"]).show_scale(true),
        }
    }

    frame_options!();
    chart_options!();
    writing_options!();

    /// Puts the first of `y` at the top, as in a table, and not at the bottom, as on a value axis.
    pub fn first_on_top(mut self) -> Self {
        self.first_on_top = true;
        self
    }

    /// The color tokens of the shades. The default is `warning`.
    pub fn scale(mut self, tokens: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.spec = self.spec.scale(tokens);
        self
    }

    pub fn show_scale(mut self, show: bool) -> Self {
        self.spec = self.spec.show_scale(show);
        self
    }

    pub fn label_every(mut self, every: usize) -> Self {
        self.spec = self.spec.label_every(every);
        self
    }
}

/// A row for every pair of `x` and `y`, so a column or a row with no cells still keeps its place.
fn heatmap_rows(x: &[String], y: &[String], cells: &[(usize, usize, f64)]) -> Vec<Row> {
    let row = |category: &String, series: &String, value: Cell| {
        Row::of([
            (CATEGORY, Cell::from(category.as_str())),
            (SERIES, Cell::from(series.as_str())),
            (FIGURE, value),
        ])
    };
    let mut at: HashMap<(usize, usize), Vec<f64>> = HashMap::new();
    for (across, down, value) in cells {
        at.entry((*across, *down)).or_default().push(*value);
    }
    let mut rows = Vec::new();
    for (down, series) in y.iter().enumerate() {
        for (across, category) in x.iter().enumerate() {
            match at.get(&(across, down)) {
                Some(values) => rows.extend(values.iter().map(|value| row(category, series, Cell::Number(*value)))),
                None => rows.push(row(category, series, Cell::Null)),
            }
        }
    }
    rows
}

impl RenderOnce for HeatmapPanel {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut spec = self.spec;
        spec.rows = heatmap_rows(&self.x, &self.y, &self.cells).into();
        let mut down = self.y;
        if !self.first_on_top {
            down.reverse();
        }
        let spec = spec
            .x(CATEGORY)
            .y(FIGURE)
            .series(SERIES)
            .order(self.x)
            .series_order(down)
            .min(0.0);
        ChartPanel {
            id: self.id,
            frame: self.frame,
            kind: ChartKind::Heatmap,
            spec: field_names(self.writing.over(spec, cx), cx),
            options: self.options,
        }
    }
}

/// One reading on an arc, in the color of its threshold. The thresholds are a band outside the arc.
#[derive(IntoElement)]
pub struct GaugePanel {
    id: ElementId,
    frame: Frame,
    writing: Writing,
    value: Option<f64>,
    color: String,
    height: Option<gpui::Pixels>,
    export: Option<Hears<ChartExport>>,
    spec: ChartSpec,
}

impl GaugePanel {
    /// A gauge with a scale from 0 to 100. `None` is no reading.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>, value: impl Into<Option<f64>>) -> Self {
        Self {
            id: id.into(),
            frame: titled(title),
            writing: Writing::default(),
            value: value.into(),
            color: "chart-2".to_owned(),
            height: None,
            export: None,
            spec: ChartSpec::default(),
        }
    }

    frame_options!();
    writing_options!();

    /// An explanation of the content of the panel, behind an info marker beside its title.
    pub fn info(mut self, words: impl Into<SharedString>) -> Self {
        self.frame.info = Some(words.into());
        self
    }

    pub fn min(mut self, min: f64) -> Self {
        self.spec = self.spec.min(min);
        self
    }

    pub fn max(mut self, max: f64) -> Self {
        self.spec = self.spec.max(max);
        self
    }

    pub fn thresholds(mut self, steps: impl IntoIterator<Item = ChartStep>) -> Self {
        self.spec = self.spec.steps(steps);
        self
    }

    /// The color token of the arc when there are no thresholds.
    pub fn color(mut self, token: impl Into<String>) -> Self {
        self.color = token.into();
        self
    }

    /// The text below the figure: the name of the measure.
    pub fn label(mut self, words: impl Into<String>) -> Self {
        self.spec = self.spec.total(words);
        self
    }

    /// The height of the dial. The default is 128, and 112 on a phone.
    pub fn height(mut self, height: impl Into<gpui::Pixels>) -> Self {
        self.height = Some(height.into());
        self
    }

    /// Adds an export of the dial to the head, as an SVG or a PNG. `export` is called with the
    /// dial, and [`ChartExport::save`] asks the user for a place.
    pub fn on_export(mut self, export: impl Fn(&ChartExport, &mut Window, &mut App) + 'static) -> Self {
        self.export = Some(Rc::new(export));
        self
    }
}

impl RenderOnce for GaugePanel {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let phone = tokens(window, cx).phone;
        let mut spec = self.spec;
        spec.rows = vec![Row::of([(FIGURE, self.value.map_or(Cell::Null, Cell::Number))])].into();
        let spec = spec.y(FIGURE).color(FIGURE, self.color).small(phone);
        ChartPanel {
            id: self.id,
            frame: self.frame,
            kind: ChartKind::Gauge,
            spec: self.writing.over(spec, cx),
            options: ChartOptions {
                legend: PanelLegend::None,
                height: self.height.unwrap_or(px(if phone { 112.0 } else { 128.0 })),
                data: false,
                on_export: self.export,
                ..ChartOptions::default()
            },
        }
    }
}

/// Readings as bars on one scale, each in the color of its threshold.
#[derive(IntoElement)]
pub struct BarGauge {
    id: ElementId,
    frame: Frame,
    writing: Writing,
    bars: Vec<(SharedString, Option<f64>)>,
    min: f64,
    max: f64,
    steps: Vec<ChartStep>,
    color: String,
    flat: bool,
}

impl BarGauge {
    /// A panel with a name and a value for each reading, on a scale from 0 to 100.
    pub fn new<N: Into<SharedString>, V: Into<Option<f64>>>(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        bars: impl IntoIterator<Item = (N, V)>,
    ) -> Self {
        Self {
            id: id.into(),
            frame: titled(title),
            writing: Writing::default(),
            bars: bars
                .into_iter()
                .map(|(name, value)| (name.into(), value.into()))
                .collect(),
            min: 0.0,
            max: 100.0,
            steps: Vec::new(),
            color: "chart-2".to_owned(),
            flat: false,
        }
    }

    frame_options!();
    writing_options!();

    /// An explanation of the content of the panel, behind an info marker beside its title.
    pub fn info(mut self, words: impl Into<SharedString>) -> Self {
        self.frame.info = Some(words.into());
        self
    }

    pub fn min(mut self, min: f64) -> Self {
        self.min = min;
        self
    }

    pub fn max(mut self, max: f64) -> Self {
        self.max = max;
        self
    }

    pub fn thresholds(mut self, steps: impl IntoIterator<Item = ChartStep>) -> Self {
        self.steps = steps.into_iter().collect();
        self
    }

    /// The color token of the bars when there are no thresholds.
    pub fn color(mut self, token: impl Into<String>) -> Self {
        self.color = token.into();
        self
    }

    /// Gives the bars an even fill, without a fade from the track.
    pub fn flat(mut self) -> Self {
        self.flat = true;
        self
    }
}

/// One bar of a gauge: its name, its color, how full it is and the figure written.
struct Bar {
    name: SharedString,
    tone: Hsla,
    share: f32,
    written: SharedString,
}

impl Bar {
    fn draw(&self, id: ElementId, flat: bool, t: &Tokens) -> impl IntoElement + use<> {
        let radius = t.length("radius") * 0.4;
        let ground = if flat {
            gpui::Background::from(self.tone)
        } else {
            linear_gradient(
                90.0,
                linear_color_stop(self.tone.opacity(0.3), 0.0),
                linear_color_stop(self.tone, 1.0),
            )
        };
        div()
            .id(id)
            .role(Role::Meter)
            .aria_label(self.name.clone())
            .aria_value(self.written.clone())
            .h(px(16.0))
            .overflow_hidden()
            .rounded(radius)
            .paint(t.paint("bar-gauge.base.rest.track"))
            .child(div().h_full().w(relative(self.share)).rounded(radius).bg(ground))
    }
}

impl RenderOnce for BarGauge {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let bars: Vec<Bar> = self
            .bars
            .iter()
            .map(|(name, value)| Bar {
                name: name.clone(),
                tone: token_color(&t, threshold_color(*value, &self.steps).unwrap_or(&self.color)),
                share: value.map_or(0.0, |value| share_on(value, self.min, self.max) as f32),
                written: value.map_or_else(|| "\u{2014}".into(), |value| self.writing.write(value, cx).into()),
            })
            .collect();
        let (id, flat) = (self.id.clone(), self.flat);
        let body = move |_, _: &mut Window, _: &mut App| {
            let column = || col().gap(px(6.0)).code_role(&t, TextRole::Help);
            let line = || div().h(px(16.0));
            // three columns, so the figures' takes the room of the widest
            div()
                .flex()
                .gap(px(8.0))
                .py(px(4.0))
                .child(
                    column()
                        .w(px(96.0))
                        .flex_shrink_1()
                        .min_w_0()
                        .children(bars.iter().map(|bar| {
                            line()
                                .truncate()
                                .paint(t.paint("bar-gauge.base.rest.name"))
                                .child(bar.name.clone())
                        })),
                )
                .child(
                    column().flex_1().min_w_0().children(
                        bars.iter()
                            .enumerate()
                            .map(|(at, bar)| bar.draw((id.clone(), at.to_string()).into(), flat, &t)),
                    ),
                )
                .child(column().flex_none().min_w(px(40.0)).children(bars.iter().map(|bar| {
                    line()
                        .text_right()
                        .font_family(t.mono(t.weight(Weight::Medium)))
                        .tabular()
                        .text_color(bar.tone)
                        .child(bar.written.clone())
                })))
                .into_any_element()
        };
        chart_frame(&self.id, self.frame, None, Vec::new(), px(160.0), body, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_heatmap_keeps_a_row_with_no_cells() {
        let names = |names: [&str; 2]| names.map(str::to_owned);
        let rows = heatmap_rows(&names(["Mon", "Tue"]), &names(["ada", "grace"]), &[(1, 0, 4.0)]);
        let figures: Vec<Option<f64>> = rows
            .iter()
            .map(|row| row.get(FIGURE).and_then(Cell::as_number))
            .collect();
        assert_eq!(figures, [None, Some(4.0), None, None]);
    }

    #[test]
    fn a_series_too_short_is_missing_its_last_values() {
        let times = ["08:00", "09:00"].map(str::to_owned);
        let rows = series_rows(&times, &[PanelSeries::new("harbor", [3.0])]);
        assert_eq!(rows.len(), 2);
        assert!(rows[1].get(FIGURE).is_some_and(Cell::is_null));
    }
}
