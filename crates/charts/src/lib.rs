//! The charts and dashboard of sokkel-ui for gpui.
//!
//! A [`Chart`] draws rows ([`data::Row`]) as set in a [`ChartSpec`], in any of the [`ChartKind`]s.

mod axis;
mod chart;
mod dashboard;
pub mod data;
mod flows;
mod grid;
mod image;
mod kept;
mod legend;
mod line_kinds;
mod look;
mod panels;
mod pen;
mod points;
mod radial;
mod round;
mod series;
mod sheet;
mod slices;
mod sparkline;
mod spec;
mod spread_kinds;
mod stacked;
mod ticks;
mod treemap;

pub use chart::{Chart, ChartPress};
pub use dashboard::{
    DashboardArrange, DashboardEdit, DashboardEditActions, DashboardGrid, DashboardItem, DashboardRow, DashboardWidget,
    KpiRow, PanelSpan, Variable, VariablesBar,
};
pub use flows::{FlowLink, FlowNode, by_day, flows};
pub use grid::ChartGrid;
pub use image::{ChartExport, ChartFormat, ChartImage};
pub use legend::{ChartLegend, LegendItem, LegendStat, LegendState, chart_legend};
pub use look::{
    ChartMark, ChartStep, ChartTarget, RUN_STATUSES, SERIES_ORDER, series_color, status_token, token_color,
};
pub use panels::{
    BarGauge, BarPanel, ChartPanel, DashboardPanel, GaugePanel, HeatmapPanel, PanelFigure, PanelLegend, PanelSeries,
    PanelState, PanelTools, ScoreColumn, ScoreFill, ScoreRow, ScoreTable, StatColor, StatPanel, ThresholdLegend,
    TimeSeriesPanel, threshold_color,
};
pub use radial::{RingFigure, dial_splits, gauge_figure, ring_figures};
pub use sparkline::Sparkline;
pub use spec::{
    AxisSide, ChartAxis, ChartBand, ChartKind, ChartLayer, ChartSpec, ChartWords, Fill, Format, GaugeDial,
    HistogramBins, LayerMark, Stack,
};
pub use spread_kinds::{Spread, spread_of};
pub use stacked::{Candle, LinkedPanel, Ohlc, PanelMark, Scales, Zoom, candles_of, moving_average};
pub use ticks::min_step_of;
