//! What each view a chart is drawn as suits, and its icon.

use sokkel_gpui::{Icon, icons};
use sokkel_gpui_charts::ChartKind;

use crate::model::ViewKind;

impl ViewKind {
    pub fn description(self) -> &'static str {
        match self {
            Self::Bar => "Figures by category, side by side or stacked",
            Self::Line => "Figures over time or along an order",
            Self::Area => "Lines with the area under them filled, alone or stacked",
            Self::Scatter => "One number against another, a point per row",
            Self::Pie => "Each category\u{2019}s share of the whole",
            Self::Heatmap => "A figure for each pair of categories, shaded",
            Self::Map => "Regions shaded by their figure",
            Self::Table => "The figures as rows and columns",
            Self::Stat => "One figure, with its course over time",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Bar => icons::CHART_COLUMN,
            Self::Line => icons::CHART_LINE,
            Self::Area => icons::CHART_AREA,
            Self::Scatter => icons::CHART_SCATTER,
            Self::Pie => icons::CHART_PIE,
            Self::Heatmap => icons::GRID_3X3,
            Self::Map => icons::MAP,
            Self::Table => icons::TABLE_2,
            Self::Stat => icons::SQUARE_SIGMA,
        }
    }

    /// The chart it is drawn by; the map, the table and the figure are no charts.
    pub fn chart(self) -> Option<ChartKind> {
        match self {
            Self::Bar => Some(ChartKind::Bar),
            Self::Line => Some(ChartKind::Line),
            Self::Area => Some(ChartKind::Area),
            Self::Scatter => Some(ChartKind::Scatter),
            Self::Pie => Some(ChartKind::Pie),
            Self::Heatmap => Some(ChartKind::Heatmap),
            Self::Map | Self::Table | Self::Stat => None,
        }
    }
}
