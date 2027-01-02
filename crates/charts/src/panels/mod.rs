//! The panels of a dashboard: their common frame, the panels with charts and readings, and the stat
//! tile.

mod chart_panel;
mod dashboard_panel;
mod figure;
mod frame;
mod loading;
mod readings;
mod score_table;
mod stat_panel;
mod thresholds;

pub use chart_panel::{ChartPanel, PanelLegend};
pub use dashboard_panel::DashboardPanel;
pub use figure::PanelFigure;
pub(crate) use frame::{Arranged, Hears};
pub use frame::{PanelState, PanelTools};
pub use readings::{BarGauge, BarPanel, GaugePanel, HeatmapPanel, PanelSeries, TimeSeriesPanel};
pub use score_table::{ScoreColumn, ScoreFill, ScoreRow, ScoreTable};
pub use stat_panel::{StatColor, StatPanel};
pub use thresholds::{ThresholdLegend, threshold_color};
