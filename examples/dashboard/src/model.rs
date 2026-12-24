//! What the dashboards hold, as the web's `model.ts`: each is a list of widgets in their order, each
//! widget its kind, its width, its own title when given one, and its options. The dashboards
//! Tidevann starts with, and what each kind of widget starts as when added.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use sokkel_gpui::{Icon, icons};
use sokkel_gpui_charts::{DashboardItem, PanelSpan};
use tidevann_shared::backend::Row;

pub const JOBS: [&str; 5] = [
    "nightly-export",
    "sync-inventory",
    "rebuild-index",
    "send-digest",
    "import-orders",
];
pub const PROJECTS: [&str; 3] = ["harbor", "juniper", "larkspur"];
pub const PEOPLE: [&str; 4] = ["ada", "grace", "linus", "margaret"];
pub const STEPS: [&str; 5] = ["fetch", "transform", "validate", "upload", "notify"];

/// The one of a short list that a control names by its key.
pub fn keyed<T: Copy>(all: &[T], key: fn(T) -> &'static str, wanted: &str) -> Option<T> {
    all.iter().copied().find(|one| key(*one) == wanted)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Service {
    #[default]
    Api,
    Worker,
    Scheduler,
}

impl Service {
    pub const ALL: [Self; 3] = [Self::Api, Self::Worker, Self::Scheduler];

    pub fn word(self) -> &'static str {
        match self {
            Self::Api => "api",
            Self::Worker => "worker",
            Self::Scheduler => "scheduler",
        }
    }
}

/// A figure the live source reads every tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Metric {
    #[default]
    Runs,
    Failures,
    Success,
    Queue,
    Latency,
    Cpu,
    Memory,
}

impl Metric {
    pub const ALL: [Self; 7] = [
        Self::Runs,
        Self::Failures,
        Self::Success,
        Self::Queue,
        Self::Latency,
        Self::Cpu,
        Self::Memory,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Runs => "Runs",
            Self::Failures => "Failures",
            Self::Success => "Success rate",
            Self::Queue => "Queue depth",
            Self::Latency => "api latency p95",
            Self::Cpu => "Worker CPU",
            Self::Memory => "Worker memory",
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            Self::Runs | Self::Failures => "/min",
            Self::Success | Self::Cpu | Self::Memory => "%",
            Self::Queue => "",
            Self::Latency => "ms",
        }
    }

    pub fn decimals(self) -> usize {
        usize::from(self == Self::Success)
    }

    /// The token it is drawn in.
    pub fn color(self) -> &'static str {
        match self {
            Self::Runs | Self::Memory => "chart-1",
            Self::Failures => "status-failed",
            Self::Success => "chart-3",
            Self::Queue => "chart-4",
            Self::Latency => "chart-2",
            Self::Cpu => "chart-5",
        }
    }

    /// The colors its value takes from where on; none for one that is neither good nor bad.
    pub fn steps(self) -> Option<[(Option<f64>, &'static str); 3]> {
        let high_is_bad =
            |warning, critical| [(None, "good"), (Some(warning), "warning"), (Some(critical), "critical")];
        Some(match self {
            Self::Runs => return None,
            Self::Failures => high_is_bad(4.0, 8.0),
            Self::Success => [(None, "critical"), (Some(90.0), "warning"), (Some(95.0), "good")],
            Self::Queue => high_is_bad(25.0, 45.0),
            Self::Latency => high_is_bad(200.0, 300.0),
            Self::Cpu => high_is_bad(70.0, 85.0),
            Self::Memory => high_is_bad(75.0, 88.0),
        })
    }
}

/// How a chart of a figure over time is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    #[default]
    Line,
    Area,
}

impl Style {
    pub const ALL: [Self; 2] = [Self::Line, Self::Area];

    pub fn label(self) -> &'static str {
        match self {
            Self::Line => "Line",
            Self::Area => "Area",
        }
    }
}

/// What the bars count runs by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Group {
    #[default]
    Job,
    Project,
    Person,
}

impl Group {
    pub const ALL: [Self; 3] = [Self::Job, Self::Project, Self::Person];

    pub fn label(self) -> &'static str {
        match self {
            Self::Job => "Job",
            Self::Project => "Project",
            Self::Person => "Person",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WidgetKind {
    Stat,
    Trend,
    Bars,
    Gauge,
    Runs,
    Activity,
    Log,
    Map,
    Note,
    Todo,
    Upcoming,
    Uptime,
    Oncall,
    Projects,
}

impl WidgetKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Stat => "Stat",
            Self::Trend => "Chart",
            Self::Bars => "Bar chart",
            Self::Gauge => "Gauge",
            Self::Runs => "Recent runs",
            Self::Activity => "Activity",
            Self::Log => "Log",
            Self::Map => "Sites map",
            Self::Note => "Note",
            Self::Todo => "To-do list",
            Self::Upcoming => "Upcoming",
            Self::Uptime => "Uptime",
            Self::Oncall => "On call",
            Self::Projects => "Projects",
        }
    }

    /// What the ids of its widgets start with.
    fn id(self) -> &'static str {
        match self {
            Self::Stat => "stat",
            Self::Trend => "trend",
            Self::Bars => "bars",
            Self::Gauge => "gauge",
            Self::Runs => "runs",
            Self::Activity => "activity",
            Self::Log => "log",
            Self::Map => "map",
            Self::Note => "note",
            Self::Todo => "todo",
            Self::Upcoming => "upcoming",
            Self::Uptime => "uptime",
            Self::Oncall => "oncall",
            Self::Projects => "projects",
        }
    }
}

/// What a widget is set to; each kind reads its own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetOptions {
    /// The figure a stat, a chart or a gauge reads.
    pub metric: Metric,
    /// A second figure a chart draws beside the first.
    pub compare: Option<Metric>,
    pub style: Style,
    pub group: Group,
    /// The service whose log is followed.
    pub service: Service,
    /// How many rows a list shows.
    pub rows: usize,
    pub failed_only: bool,
    /// The note's text, in Markdown.
    pub text: String,
    /// Hides the to-dos already done.
    pub hide_done: bool,
    /// Shows who is on call next.
    pub show_next: bool,
}

impl Default for WidgetOptions {
    fn default() -> Self {
        Self {
            metric: Metric::Runs,
            compare: None,
            style: Style::Line,
            group: Group::Job,
            service: Service::Api,
            rows: 6,
            failed_only: false,
            text: String::new(),
            hide_done: false,
            show_next: true,
        }
    }
}

impl WidgetOptions {
    /// The second figure, where it is another than the first.
    pub fn beside(&self) -> Option<Metric> {
        self.compare.filter(|compare| *compare != self.metric)
    }
}

/// A widget in its place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Widget {
    pub id: String,
    pub kind: WidgetKind,
    pub span: PanelSpan,
    /// Its own title, when given one.
    pub title: Option<String>,
    pub options: WidgetOptions,
}

impl Widget {
    fn new(id: &str, kind: WidgetKind, span: PanelSpan, options: WidgetOptions) -> Self {
        Self {
            id: id.to_owned(),
            kind,
            span,
            title: None,
            options,
        }
    }

    fn titled(self, title: &str) -> Self {
        Self {
            title: Some(title.to_owned()),
            ..self
        }
    }

    /// What it is called: its own title, or what its kind and options make it.
    pub fn title(&self) -> String {
        match &self.title {
            Some(title) if !title.trim().is_empty() => title.clone(),
            _ => self.usual_title(),
        }
    }

    pub fn usual_title(&self) -> String {
        let options = &self.options;
        let metric = options.metric.label();
        match self.kind {
            WidgetKind::Stat | WidgetKind::Gauge => metric.into(),
            WidgetKind::Trend => match options.beside() {
                Some(compare) => format!("{metric} and {}", compare.label().to_lowercase()),
                None => metric.into(),
            },
            WidgetKind::Bars => format!("Runs by {}", options.group.label().to_lowercase()),
            WidgetKind::Log => format!("{} log", options.service.word()),
            WidgetKind::Runs if options.failed_only => "Recent failures".into(),
            kind => kind.label().into(),
        }
    }

    pub fn item(&self) -> DashboardItem {
        DashboardItem::new(self.id.clone(), self.span)
    }
}

/// `widgets` in the order and at the widths of `layout`, without those it leaves out.
pub fn arranged(widgets: &[Widget], layout: &[DashboardItem]) -> Vec<Widget> {
    let placed = |item: &DashboardItem| {
        let widget = widgets.iter().find(|widget| *widget.id == *item.id)?;
        Some(Widget {
            span: item.span,
            ..widget.clone()
        })
    };
    layout.iter().filter_map(placed).collect()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dashboard {
    pub id: String,
    pub name: String,
    pub widgets: Vec<Widget>,
    /// What Reset puts back: the widgets it started with.
    pub base: Vec<Widget>,
    pub created: i64,
}

impl Row for Dashboard {
    fn id(&self) -> &str {
        &self.id
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Todo {
    pub id: String,
    /// The to-do list it is on.
    pub widget: String,
    pub text: String,
    pub done: bool,
    pub created: i64,
}

impl Row for Todo {
    fn id(&self) -> &str {
        &self.id
    }
}

/// How often the live source is read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pace {
    Fast,
    #[default]
    Normal,
    Slow,
}

impl Pace {
    pub const ALL: [Self; 3] = [Self::Fast, Self::Normal, Self::Slow];

    pub fn label(self) -> &'static str {
        match self {
            Self::Fast => "Every second",
            Self::Normal => "Every 3 seconds",
            Self::Slow => "Every 10 seconds",
        }
    }

    /// Milliseconds between readings.
    pub fn every(self) -> i64 {
        match self {
            Self::Fast => 1000,
            Self::Normal => 3000,
            Self::Slow => 10_000,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// The dashboards by id in the order the rail lists them.
    pub order: Vec<String>,
    pub live: bool,
    pub pace: Pace,
    pub twelve_hour: bool,
    /// Whether leaving edit mode with changes asks first.
    pub confirm_cancel: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            order: PRESETS.map(|(id, _)| id.to_owned()).to_vec(),
            live: true,
            pace: Pace::Normal,
            twelve_hour: false,
            confirm_cancel: true,
        }
    }
}

fn metric(metric: Metric) -> WidgetOptions {
    WidgetOptions {
        metric,
        ..Default::default()
    }
}

fn trend(metric: Metric, compare: Option<Metric>, style: Style) -> WidgetOptions {
    WidgetOptions {
        metric,
        compare,
        style,
        ..Default::default()
    }
}

fn rows(rows: usize) -> WidgetOptions {
    WidgetOptions {
        rows,
        ..Default::default()
    }
}

fn group(group: Group) -> WidgetOptions {
    WidgetOptions {
        group,
        ..Default::default()
    }
}

fn log(service: Service) -> WidgetOptions {
    WidgetOptions {
        service,
        ..Default::default()
    }
}

fn text(text: &str) -> WidgetOptions {
    WidgetOptions {
        text: text.to_owned(),
        ..Default::default()
    }
}

const WELCOME: &str =
    "**Welcome to Tidevann.** This is the team's home: the runs, the services and who is on call, live.

- Press **Edit** to move, resize, configure or remove widgets
- Drag a widget in from the palette to add it
- **Cancel** throws the edits away, **Reset** puts the dashboard back";

const HANDOVER: &str = "### Hand-over

The person on call keeps an eye on **Recent failures** and hands over at 09:00.

1. Read the log of the worker
2. Retry what failed overnight
3. Write down what is left here";

/// The dashboards Tidevann starts with, by id and name.
pub const PRESETS: [(&str, &str); 3] = [("overview", "Overview"), ("operations", "Operations"), ("team", "Team")];

/// The widgets a starting dashboard comes with.
pub fn preset(id: &str) -> Vec<Widget> {
    use PanelSpan::*;
    use WidgetKind as Kind;
    let w = Widget::new;
    match id {
        "overview" => vec![
            w("o-runs", Kind::Stat, Sixth, metric(Metric::Runs)),
            w("o-success", Kind::Stat, Sixth, metric(Metric::Success)),
            w("o-failures", Kind::Stat, Sixth, metric(Metric::Failures)),
            w("o-queue", Kind::Stat, Sixth, metric(Metric::Queue)),
            w("o-latency", Kind::Stat, Sixth, metric(Metric::Latency)),
            w("o-cpu", Kind::Gauge, Sixth, metric(Metric::Cpu)),
            w(
                "o-trend",
                Kind::Trend,
                TwoThirds,
                trend(Metric::Runs, Some(Metric::Failures), Style::Area),
            ),
            w("o-note", Kind::Note, Third, text(WELCOME)).titled("Read me"),
            w("o-runs-table", Kind::Runs, Half, rows(6)),
            w("o-activity", Kind::Activity, Half, rows(8)),
            w("o-bars", Kind::Bars, Third, group(Group::Job)),
            w("o-upcoming", Kind::Upcoming, Third, rows(6)),
            w("o-oncall", Kind::Oncall, Third, WidgetOptions::default()),
        ],
        "operations" => vec![
            w("p-latency", Kind::Stat, Quarter, metric(Metric::Latency)),
            w("p-cpu", Kind::Gauge, Quarter, metric(Metric::Cpu)),
            w("p-memory", Kind::Gauge, Quarter, metric(Metric::Memory)),
            w("p-queue", Kind::Stat, Quarter, metric(Metric::Queue)),
            w("p-map", Kind::Map, TwoThirds, WidgetOptions::default()),
            w("p-uptime", Kind::Uptime, Third, WidgetOptions::default()),
            w("p-trend", Kind::Trend, Half, trend(Metric::Latency, None, Style::Line)),
            w(
                "p-queue-trend",
                Kind::Trend,
                Half,
                trend(Metric::Queue, None, Style::Area),
            ),
            w("p-log", Kind::Log, TwoThirds, log(Service::Worker)),
            w(
                "p-failed",
                Kind::Runs,
                Third,
                WidgetOptions {
                    failed_only: true,
                    ..Default::default()
                },
            )
            .titled("Recent failures"),
        ],
        "team" => vec![
            w("t-oncall", Kind::Oncall, Third, WidgetOptions::default()),
            w("t-todo", Kind::Todo, Third, WidgetOptions::default()).titled("This week"),
            w("t-upcoming", Kind::Upcoming, Third, rows(6)),
            w("t-people", Kind::Bars, Half, group(Group::Person)).titled("Runs started by person"),
            w("t-projects", Kind::Projects, Half, WidgetOptions::default()),
            w("t-activity", Kind::Activity, TwoThirds, rows(10)),
            w("t-note", Kind::Note, Third, text(HANDOVER)).titled("On-call notes"),
        ],
        _ => Vec::new(),
    }
}

/// The starting dashboards, made over the days before `now`.
pub fn seed_dashboards(now: i64) -> Vec<Dashboard> {
    let made = |(at, (id, name)): (usize, (&str, &str))| Dashboard {
        id: id.to_owned(),
        name: name.to_owned(),
        widgets: preset(id),
        base: preset(id),
        created: now - (PRESETS.len() - at) as i64 * 86_400_000,
    };
    PRESETS.into_iter().enumerate().map(made).collect()
}

/// The to-dos the team's dashboard starts with.
pub fn seed_todos(now: i64) -> Vec<Todo> {
    let todos = [
        ("Move nightly-export to the new worker", false),
        ("Review the larkspur sync schedule with grace", false),
        ("Rotate the api keys for harbor", true),
        ("Write up why rebuild-index was slow on Monday", false),
    ];
    let hours = todos.len() as i64;
    let made = |(at, (text, done)): (i64, (&str, bool))| Todo {
        id: format!("todo-{}", at + 1),
        widget: "t-todo".into(),
        text: text.to_owned(),
        done,
        created: now - (hours - at) * 3_600_000,
    };
    (0..).zip(todos).map(made).collect()
}

/// What the palette offers to add.
pub struct PaletteEntry {
    pub id: &'static str,
    pub label: &'static str,
    pub icon: Icon,
    pub kind: WidgetKind,
    pub span: PanelSpan,
    pub options: WidgetOptions,
}

pub fn palette() -> [PaletteEntry; 15] {
    use PanelSpan::*;
    use WidgetKind as Kind;
    let e = |id, label, icon, kind, span, options| PaletteEntry {
        id,
        label,
        icon,
        kind,
        span,
        options,
    };
    let plain = WidgetOptions::default;
    let latency = trend(Metric::Latency, None, Style::Line);
    let runs = trend(Metric::Runs, Some(Metric::Failures), Style::Area);
    let note = text("A note for the team, in **markdown**.");
    [
        e("stat", "Stat", icons::GAUGE, Kind::Stat, Sixth, metric(Metric::Runs)),
        e("line", "Line chart", icons::CHART_LINE, Kind::Trend, Half, latency),
        e("area", "Area chart", icons::CHART_AREA, Kind::Trend, Half, runs),
        e("bar", "Bar chart", icons::CHART_COLUMN, Kind::Bars, Third, plain()),
        e(
            "gauge",
            "Gauge",
            icons::CIRCLE_GAUGE,
            Kind::Gauge,
            Sixth,
            metric(Metric::Cpu),
        ),
        e("runs", "Recent runs", icons::TABLE_2, Kind::Runs, Half, rows(6)),
        e("activity", "Activity", icons::ACTIVITY, Kind::Activity, Third, rows(8)),
        e("log", "Log", icons::SCROLL_TEXT, Kind::Log, Half, log(Service::Api)),
        e("map", "Sites map", icons::GLOBE, Kind::Map, Half, plain()),
        e("note", "Note", icons::NOTEBOOK_PEN, Kind::Note, Third, note),
        e("todo", "To-do list", icons::LIST_CHECKS, Kind::Todo, Third, plain()),
        e(
            "upcoming",
            "Upcoming",
            icons::CALENDAR_CLOCK,
            Kind::Upcoming,
            Third,
            rows(6),
        ),
        e("uptime", "Uptime", icons::SIGNAL_HIGH, Kind::Uptime, Third, plain()),
        e("oncall", "On call", icons::PHONE_CALL, Kind::Oncall, Third, plain()),
        e(
            "projects",
            "Projects",
            icons::FOLDER_KANBAN,
            Kind::Projects,
            Third,
            plain(),
        ),
    ]
}

impl PaletteEntry {
    pub fn widget(&self, taken: &mut HashSet<String>) -> Widget {
        Widget::new(&fresh_id(self.kind, taken), self.kind, self.span, self.options.clone())
    }
}

/// An id for a new widget that is not among those taken, and is from now on.
fn fresh_id(kind: WidgetKind, taken: &mut HashSet<String>) -> String {
    let id = (1..).map(|nth| format!("{}-{nth}", kind.id()));
    let id = id.into_iter().find(|id| !taken.contains(id)).unwrap_or_default();
    taken.insert(id.clone());
    id
}

/// A copy of widgets under fresh ids, and which new id each old one took.
pub fn copy_widgets(widgets: &[Widget], taken: &mut HashSet<String>) -> (Vec<Widget>, Vec<(String, String)>) {
    let copy = |widget: &Widget| {
        let id = fresh_id(widget.kind, taken);
        let took = (widget.id.clone(), id.clone());
        (Widget { id, ..widget.clone() }, took)
    };
    widgets.iter().map(copy).unzip()
}

/// The dashboards in the order the person put them; those not in it follow, oldest first.
pub fn in_order<'a>(all: &'a [Dashboard], order: &[String]) -> Vec<&'a Dashboard> {
    let place = |board: &Dashboard| order.iter().position(|id| *id == board.id).unwrap_or(order.len());
    let mut all: Vec<&Dashboard> = all.iter().collect();
    all.sort_by_key(|board| (place(board), board.created));
    all
}

/// "1 widget", "13 widgets".
pub fn counted(count: usize, one: &str) -> String {
    format!("{count} {one}{}", if count == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_starting_dashboards() {
        let boards = seed_dashboards(0);
        let held: Vec<usize> = boards.iter().map(|board| board.widgets.len()).collect();
        assert_eq!(held, [13, 10, 7]);
        assert!(boards.iter().all(|board| board.widgets == board.base));
        assert!(boards.windows(2).all(|two| two[0].created < two[1].created));
        let list = &seed_todos(0)[0].widget;
        assert!(preset("team").iter().any(|widget| widget.id == *list));
    }

    #[test]
    fn a_widget_is_called_by_its_own_title_or_by_its_options() {
        let mut widget = Widget::new(
            "a",
            WidgetKind::Trend,
            PanelSpan::Half,
            trend(Metric::Runs, Some(Metric::Cpu), Style::Line),
        );
        assert_eq!(widget.title(), "Runs and worker cpu");
        widget.options.metric = Metric::Cpu;
        assert_eq!(widget.title(), "Worker CPU", "a figure is not drawn beside itself");
        widget.title = Some(" ".into());
        assert_eq!(widget.title(), "Worker CPU");
        assert_eq!(widget.titled("Load").title(), "Load");
    }

    #[test]
    fn copies_take_ids_of_their_own() {
        let widgets = preset("team");
        let mut taken: HashSet<String> = ["todo-1".to_owned()].into();
        let (copies, ids) = copy_widgets(&widgets, &mut taken);
        assert_eq!(ids[1], ("t-todo".to_owned(), "todo-2".to_owned()));
        assert_eq!(copies[1].title(), "This week");
        let (more, _) = copy_widgets(&widgets, &mut taken);
        assert!(more.iter().all(|one| copies.iter().all(|copy| copy.id != one.id)));
    }

    #[test]
    fn an_arrangement_moves_sizes_and_leaves_out() {
        let widgets = preset("team");
        let layout = [
            DashboardItem::new("t-note", PanelSpan::Full),
            DashboardItem::new("t-oncall", PanelSpan::Third),
        ];
        let now = arranged(&widgets, &layout);
        assert_eq!(now.len(), 2);
        assert_eq!(
            (now[0].title().as_str(), now[0].span),
            ("On-call notes", PanelSpan::Full)
        );
    }

    #[test]
    fn the_order_is_the_person_s_then_the_oldest_first() {
        let boards = seed_dashboards(0);
        let ids = |order: &[&str]| -> Vec<String> {
            let order: Vec<String> = order.iter().map(|id| (*id).to_owned()).collect();
            in_order(&boards, &order).iter().map(|board| board.id.clone()).collect()
        };
        assert_eq!(ids(&["team"]), ["team", "overview", "operations"]);
        assert_eq!(ids(&[]), ["overview", "operations", "team"]);
    }
}
