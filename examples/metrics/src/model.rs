//! A dashboard and its panels, the demo's three dashboards, and the person's preferences.

use serde::{Deserialize, Serialize};
use sokkel_gpui::{Icon, icons};
use sokkel_gpui_charts::{ChartStep, DashboardItem, Fill, PanelSpan, StatColor};

use crate::choice::Choice;
use crate::query::{Preset, Reduce};
use crate::source::{Aggregation, Filter, Label, MetricId};

/// How a panel draws its query.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PanelKind {
    TimeSeries,
    Stat,
    Gauge,
    BarGauge,
    Bar,
    Heatmap,
    Table,
    Logs,
}

impl Choice for PanelKind {
    const ALL: &'static [Self] = &[
        Self::TimeSeries,
        Self::Stat,
        Self::Gauge,
        Self::BarGauge,
        Self::Bar,
        Self::Heatmap,
        Self::Table,
        Self::Logs,
    ];

    fn word(self) -> &'static str {
        match self {
            Self::TimeSeries => "Time series",
            Self::Stat => "Stat",
            Self::Gauge => "Gauge",
            Self::BarGauge => "Bar gauge",
            Self::Bar => "Bars",
            Self::Heatmap => "Heatmap",
            Self::Table => "Table",
            Self::Logs => "Logs",
        }
    }
}

impl PanelKind {
    pub fn icon(self) -> Icon {
        match self {
            Self::TimeSeries => icons::CHART_AREA,
            Self::Stat => icons::SQUARE_SIGMA,
            Self::Gauge => icons::GAUGE,
            Self::BarGauge => icons::TEXT_ALIGN_START,
            Self::Bar => icons::CHART_COLUMN,
            Self::Heatmap => icons::GRID_3X3,
            Self::Table => icons::TABLE_2,
            Self::Logs => icons::SCROLL_TEXT,
        }
    }
}

/// What is under a time series' lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PanelFill {
    Lines,
    Fading,
    Solid,
}

impl Choice for PanelFill {
    const ALL: &'static [Self] = &[Self::Lines, Self::Fading, Self::Solid];

    fn word(self) -> &'static str {
        match self {
            Self::Lines => "Lines",
            Self::Fading => "Fading",
            Self::Solid => "Solid",
        }
    }
}

impl PanelFill {
    pub fn drawn(self) -> Fill {
        match self {
            Self::Lines => Fill::None,
            Self::Fading => Fill::Gradient,
            Self::Solid => Fill::Solid,
        }
    }
}

/// Where a stat tile shows its threshold's color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TileColor {
    Value,
    Background,
    None,
}

impl Choice for TileColor {
    const ALL: &'static [Self] = &[Self::Value, Self::Background, Self::None];

    fn word(self) -> &'static str {
        match self {
            Self::Value => "The value",
            Self::Background => "The tile",
            Self::None => "Neither",
        }
    }
}

impl TileColor {
    pub fn drawn(self) -> StatColor {
        match self {
            Self::Value => StatColor::Value,
            Self::Background => StatColor::Background,
            Self::None => StatColor::None,
        }
    }
}

impl Choice for PanelSpan {
    const ALL: &'static [Self] = &PanelSpan::ALL;

    fn word(self) -> &'static str {
        match self {
            Self::Sixth => "1/6",
            Self::Quarter => "1/4",
            Self::Third => "1/3",
            Self::Half => "1/2",
            Self::TwoThirds => "2/3",
            Self::Full => "Full",
        }
    }
}

/// The colors a panel can be drawn in, by token.
pub const COLORS: [(&str, &str); 9] = [
    ("chart-1", "Chart 1"),
    ("chart-2", "Chart 2"),
    ("chart-3", "Chart 3"),
    ("chart-4", "Chart 4"),
    ("chart-5", "Chart 5"),
    ("good", "Good"),
    ("info", "Info"),
    ("warning", "Warning"),
    ("critical", "Critical"),
];

/// A step of a panel's scale: its color from a value up, or below every other step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Threshold {
    pub from: Option<f64>,
    pub color: String,
}

impl Threshold {
    pub fn base(color: &str) -> Self {
        Self {
            from: None,
            color: color.into(),
        }
    }

    pub fn step(from: f64, color: &str) -> Self {
        Self {
            from: Some(from),
            color: color.into(),
        }
    }

    pub fn drawn(&self) -> ChartStep {
        ChartStep::new(self.from).color(self.color.clone())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Panel {
    pub id: String,
    pub title: String,
    pub kind: PanelKind,
    pub metric: MetricId,
    pub aggregation: Aggregation,
    pub group_by: Option<Label>,
    pub reduce: Reduce,
    /// Labels the panel always filters by, before the dashboard's variables.
    pub filter: Filter,
    /// The unit written after each figure; the metric's own when `None`.
    pub unit: Option<String>,
    /// The metric's own when `None`.
    pub decimals: Option<usize>,
    pub thresholds: Vec<Threshold>,
    /// The color token of a single series, a tile or a dial with no thresholds.
    pub color: String,
    pub span: PanelSpan,
    pub fill: PanelFill,
    pub stacked: bool,
    pub tile_color: TileColor,
    /// A gauge's and a bar gauge's ends.
    pub min: f64,
    pub max: f64,
}

impl Panel {
    pub fn new(title: &str, kind: PanelKind, metric: MetricId) -> Self {
        Self {
            id: String::new(),
            title: title.into(),
            kind,
            metric,
            aggregation: Aggregation::Avg,
            group_by: None,
            reduce: Reduce::Last,
            filter: Filter::new(),
            unit: None,
            decimals: None,
            thresholds: Vec::new(),
            color: "chart-2".into(),
            span: if matches!(kind, PanelKind::Stat | PanelKind::Gauge) {
                PanelSpan::Sixth
            } else {
                PanelSpan::Half
            },
            fill: PanelFill::Fading,
            stacked: false,
            tile_color: TileColor::Value,
            min: 0.0,
            max: 100.0,
        }
    }

    /// A panel as it starts in the editor: requests over time, summed by service.
    pub fn fresh() -> Self {
        Self::new("New panel", PanelKind::TimeSeries, MetricId::Requests)
            .agg(Aggregation::Sum)
            .by(Label::Service)
    }

    /// Its place on a dashboard.
    pub fn item(&self) -> DashboardItem {
        DashboardItem::new(self.id.clone(), self.span)
    }

    fn agg(mut self, aggregation: Aggregation) -> Self {
        self.aggregation = aggregation;
        self
    }

    fn by(mut self, label: Label) -> Self {
        self.group_by = Some(label);
        self
    }

    fn only(mut self, label: Label, value: &str) -> Self {
        self.filter.push((label, value.into()));
        self
    }

    fn scale(mut self, thresholds: Vec<Threshold>) -> Self {
        self.thresholds = thresholds;
        self
    }

    fn span(mut self, span: PanelSpan) -> Self {
        self.span = span;
        self
    }

    fn color(mut self, color: &str) -> Self {
        self.color = color.into();
        self
    }

    fn reduce(mut self, reduce: Reduce) -> Self {
        self.reduce = reduce;
        self
    }

    fn stacked(mut self) -> Self {
        self.stacked = true;
        self
    }

    fn fill(mut self, fill: PanelFill) -> Self {
        self.fill = fill;
        self
    }

    fn background(mut self) -> Self {
        self.tile_color = TileColor::Background;
        self
    }

    fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = Some(decimals);
        self
    }

    fn ends(mut self, min: f64, max: f64) -> Self {
        self.min = min;
        self.max = max;
        self
    }
}

/// The panels in the places and widths of `layout`, those it has left out gone.
pub fn arranged(panels: &[Panel], layout: &[DashboardItem]) -> Vec<Panel> {
    layout
        .iter()
        .filter_map(|item| {
            let panel = panels.iter().find(|panel| *panel.id == *item.id)?;
            Some(Panel {
                span: item.span,
                ..panel.clone()
            })
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dashboard {
    pub id: String,
    pub title: String,
    pub description: String,
    pub panels: Vec<Panel>,
}

impl Dashboard {
    pub fn panel(&self, id: &str) -> Option<&Panel> {
        self.panels.iter().find(|panel| panel.id == id)
    }

    /// The panels the demo came with in their places and widths, each keeping what it was edited
    /// to read.
    pub fn as_seeded(&self) -> Option<Vec<Panel>> {
        let seeded = seed_dashboards().into_iter().find(|board| board.id == self.id)?;
        let own = |panel: Panel| Panel {
            span: panel.span,
            ..self.panel(&panel.id).cloned().unwrap_or(panel)
        };
        Some(seeded.panels.into_iter().map(own).collect())
    }
}

/// Good below `warning`, then warning, then critical from `critical` up.
fn good_low(warning: f64, critical: f64) -> Vec<Threshold> {
    vec![
        Threshold::base("good"),
        Threshold::step(warning, "warning"),
        Threshold::step(critical, "critical"),
    ]
}

/// The demo's dashboards, each panel under an id of its place.
pub fn seed_dashboards() -> Vec<Dashboard> {
    use Label::{Host, Job, Project, Service};
    use MetricId as M;
    use PanelKind as K;
    let board = |id: &str, title: &str, description: &str, panels: Vec<Panel>| Dashboard {
        id: id.into(),
        title: title.into(),
        description: description.into(),
        panels: panels
            .into_iter()
            .enumerate()
            .map(|(i, mut p)| {
                p.id = format!("{id}-{}", i + 1);
                p
            })
            .collect(),
    };
    vec![
        board(
            "services",
            "Services overview",
            "Requests, errors and latency across the api, the workers and the scheduler.",
            vec![
                Panel::new("Requests", K::Stat, M::Requests)
                    .agg(Aggregation::Sum)
                    .decimals(0)
                    .color("chart-2"),
                Panel::new("Error rate", K::Stat, M::Errors)
                    .scale(good_low(1.0, 3.0))
                    .background(),
                Panel::new("api p95", K::Stat, M::LatencyP95)
                    .only(Service, "api")
                    .scale(good_low(200.0, 300.0)),
                Panel::new("Queue depth", K::Stat, M::QueueDepth)
                    .agg(Aggregation::Sum)
                    .scale(good_low(90.0, 130.0)),
                Panel::new("api CPU", K::Gauge, M::Cpu)
                    .only(Service, "api")
                    .scale(good_low(70.0, 85.0)),
                Panel::new("Worker CPU", K::Gauge, M::Cpu)
                    .only(Service, "worker")
                    .scale(good_low(70.0, 85.0)),
                Panel::new("Requests by service", K::TimeSeries, M::Requests)
                    .agg(Aggregation::Sum)
                    .by(Service)
                    .stacked()
                    .span(PanelSpan::Half),
                Panel::new("Latency p95 by service", K::TimeSeries, M::LatencyP95)
                    .by(Service)
                    .fill(PanelFill::Lines)
                    .scale(vec![Threshold::base("good"), Threshold::step(250.0, "critical")])
                    .span(PanelSpan::Half),
                Panel::new("Error rate by service", K::TimeSeries, M::Errors)
                    .by(Service)
                    .scale(vec![Threshold::base("good"), Threshold::step(3.0, "critical")])
                    .span(PanelSpan::Third),
                Panel::new("CPU by host", K::BarGauge, M::Cpu)
                    .by(Host)
                    .scale(good_low(70.0, 85.0))
                    .span(PanelSpan::Third),
                Panel::new("Requests by project", K::Bar, M::Requests)
                    .agg(Aggregation::Sum)
                    .by(Project)
                    .stacked()
                    .span(PanelSpan::Third),
                Panel::new("Latency p95 by host", K::Heatmap, M::LatencyP95)
                    .by(Host)
                    .scale(vec![
                        Threshold::base("chart-2"),
                        Threshold::step(150.0, "warning"),
                        Threshold::step(250.0, "critical"),
                    ])
                    .span(PanelSpan::Half),
                Panel::new("Hosts by p95", K::Table, M::LatencyP95)
                    .by(Host)
                    .scale(good_low(200.0, 300.0))
                    .span(PanelSpan::Half),
                Panel::new("Logs", K::Logs, M::Requests).span(PanelSpan::Full),
            ],
        ),
        board(
            "workers",
            "Workers",
            "The workers\u{2019} queue, load and memory, and what they log.",
            vec![
                Panel::new("Queue depth", K::Stat, M::QueueDepth)
                    .agg(Aggregation::Sum)
                    .scale(good_low(90.0, 130.0))
                    .background(),
                Panel::new("Mean run", K::Stat, M::JobDuration)
                    .reduce(Reduce::Mean)
                    .color("chart-3"),
                Panel::new("CPU", K::Gauge, M::Cpu)
                    .only(Service, "worker")
                    .scale(good_low(70.0, 85.0)),
                Panel::new("Memory", K::Gauge, M::Memory)
                    .decimals(1)
                    .only(Service, "worker")
                    .ends(0.0, 4.0)
                    .scale(good_low(3.0, 3.5)),
                Panel::new("Memory by host", K::BarGauge, M::Memory)
                    .by(Host)
                    .only(Service, "worker")
                    .ends(0.0, 4.0)
                    .scale(good_low(3.0, 3.5))
                    .span(PanelSpan::Third),
                Panel::new("Queue depth by host", K::TimeSeries, M::QueueDepth)
                    .agg(Aggregation::Sum)
                    .by(Host)
                    .stacked()
                    .fill(PanelFill::Solid)
                    .span(PanelSpan::Half),
                Panel::new("CPU by host", K::TimeSeries, M::Cpu)
                    .by(Host)
                    .only(Service, "worker")
                    .fill(PanelFill::Lines)
                    .scale(vec![Threshold::base("good"), Threshold::step(85.0, "critical")])
                    .span(PanelSpan::Half),
                Panel::new("CPU heat", K::Heatmap, M::Cpu)
                    .by(Host)
                    .only(Service, "worker")
                    .scale(vec![
                        Threshold::base("chart-2"),
                        Threshold::step(70.0, "warning"),
                        Threshold::step(85.0, "critical"),
                    ])
                    .span(PanelSpan::Half),
                Panel::new("Worker logs", K::Logs, M::Requests)
                    .only(Service, "worker")
                    .span(PanelSpan::Half),
            ],
        ),
        board(
            "jobs",
            "Jobs",
            "How long each job\u{2019}s runs take, and how many runs wait for a slot.",
            vec![
                Panel::new("Slowest run", K::Stat, M::JobDuration)
                    .agg(Aggregation::Max)
                    .reduce(Reduce::Max)
                    .scale(good_low(120.0, 160.0)),
                Panel::new("Mean run", K::Stat, M::JobDuration)
                    .reduce(Reduce::Mean)
                    .color("chart-3"),
                Panel::new("Waiting", K::Stat, M::QueueDepth)
                    .agg(Aggregation::Sum)
                    .color("chart-4"),
                Panel::new("Worker errors", K::Stat, M::Errors)
                    .only(Service, "worker")
                    .scale(good_low(0.5, 1.0))
                    .background(),
                Panel::new("Duration by job", K::TimeSeries, M::JobDuration)
                    .by(Job)
                    .fill(PanelFill::Lines)
                    .span(PanelSpan::TwoThirds),
                Panel::new("Mean by job", K::BarGauge, M::JobDuration)
                    .by(Job)
                    .reduce(Reduce::Mean)
                    .ends(0.0, 150.0)
                    .scale(good_low(60.0, 120.0))
                    .span(PanelSpan::Third),
                Panel::new("Queue by project", K::Bar, M::QueueDepth)
                    .agg(Aggregation::Sum)
                    .by(Project)
                    .stacked()
                    .span(PanelSpan::Half),
                Panel::new("Jobs", K::Table, M::JobDuration)
                    .by(Job)
                    .scale(good_low(60.0, 120.0))
                    .span(PanelSpan::Half),
            ],
        ),
    ]
}

/// The panels a dashboard being edited can add from its palette, by title.
const CATALOG: [&str; 14] = [
    "Requests",
    "Error rate",
    "Queue depth",
    "api CPU",
    "Memory",
    "Mean run",
    "Requests by service",
    "Latency p95 by service",
    "Duration by job",
    "CPU by host",
    "Requests by project",
    "Latency p95 by host",
    "Hosts by p95",
    "Logs",
];

/// The seeded panels the palette offers.
pub fn widget_catalog() -> Vec<Panel> {
    let seeded: Vec<Panel> = seed_dashboards().into_iter().flat_map(|b| b.panels).collect();
    CATALOG
        .iter()
        .filter_map(|title| seeded.iter().find(|p| p.title == *title).cloned())
        .collect()
}

/// `count` of something: `1 panel`, `3 panels`.
pub fn counted(count: usize, one: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {one}s")
    }
}

/// The clock the times are read on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReadsIn {
    #[default]
    Local,
    Utc,
}

impl Choice for ReadsIn {
    const ALL: &'static [Self] = &[Self::Local, Self::Utc];

    fn word(self) -> &'static str {
        match self {
            Self::Local => "This computer",
            Self::Utc => "UTC",
        }
    }
}

/// How long what has fired is kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Keep {
    Hour,
    #[default]
    Day,
    Week,
}

impl Choice for Keep {
    const ALL: &'static [Self] = &[Self::Hour, Self::Day, Self::Week];

    fn word(self) -> &'static str {
        match self {
            Self::Hour => "An hour",
            Self::Day => "A day",
            Self::Week => "A week",
        }
    }
}

impl Keep {
    pub fn seconds(self) -> f64 {
        match self {
            Self::Hour => 3600.0,
            Self::Day => 86_400.0,
            Self::Week => 7.0 * 86_400.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// The range and the seconds between refreshes of a dashboard whose address names none.
    pub range: Preset,
    pub refresh: u32,
    pub reads_in: ReadsIn,
    /// Whether the rules are read at all.
    pub evaluate: bool,
    /// Whether a rule that fires says so in a toast.
    pub notify: bool,
    pub keep: Keep,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            range: Preset::default(),
            refresh: 5,
            reads_in: ReadsIn::default(),
            evaluate: true,
            notify: true,
            keep: Keep::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_dashboards_are_the_web_s() {
        let boards = seed_dashboards();
        let counts: Vec<(&str, usize)> = boards.iter().map(|one| (one.id.as_str(), one.panels.len())).collect();
        assert_eq!(counts, [("services", 14), ("workers", 9), ("jobs", 8)]);
        assert_eq!(boards[0].panels[1].id, "services-2");
        assert_eq!(boards[0].panels[0].span, PanelSpan::Sixth, "a stat a sixth wide");
        assert_eq!(widget_catalog().len(), CATALOG.len());
    }

    #[test]
    fn a_reset_keeps_what_a_panel_was_edited_to_read() {
        let mut board = seed_dashboards().remove(2);
        board.panels[0].metric = MetricId::Cpu;
        board.panels[0].span = PanelSpan::Full;
        board.panels.remove(1);
        let reset = board.as_seeded().expect("a seeded dashboard");
        assert_eq!(reset.len(), 8);
        assert_eq!((reset[0].metric, reset[0].span), (MetricId::Cpu, PanelSpan::Sixth));
        board.id = "mine".into();
        assert_eq!(board.as_seeded(), None);
    }

    #[test]
    fn what_the_layout_leaves_out_is_gone() {
        let panels = seed_dashboards().remove(2).panels;
        let layout = [
            DashboardItem::new("jobs-3", PanelSpan::Full),
            DashboardItem::new("jobs-1", PanelSpan::Sixth),
            DashboardItem::new("elsewhere", PanelSpan::Half),
        ];
        let kept = arranged(&panels, &layout);
        let places: Vec<_> = kept.iter().map(|panel| (panel.id.as_str(), panel.span)).collect();
        assert_eq!(places, [("jobs-3", PanelSpan::Full), ("jobs-1", PanelSpan::Sixth)]);
    }
}
