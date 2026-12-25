//! What a chart draws, read from rows: its kind and its [`ChartSpec`].

use std::rc::Rc;
use std::sync::LazyLock;

use gpui::{App, Hsla, SharedString};
use sokkel_gpui::words::fill;
use sokkel_gpui::{Tokens, locale, word};

use crate::data::{
    Aggregate, ENGLISH, Pivot, PivotSpec, Row, as_shares, format_number_in, format_tick_in, format_value_in, ordered,
};
use crate::kept::{kept_pivot, labels};
use crate::look::{
    Across, ChartMark, ChartStep, ChartTarget, Down, RUN_STATUSES, SERIES_ORDER, status_token, token_color,
};
use crate::ticks::compact_written;

/// How a chart writes a figure, such as money.
pub type Format = Rc<dyn Fn(f64) -> String>;

/// How the areas under a line chart's series are filled: not at all, fading from each line toward
/// the axis (40% of its color to 4%), or evenly (15%).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fill {
    #[default]
    None,
    Gradient,
    Solid,
}

/// The kinds of chart, by sokkel-ui's names for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChartKind {
    /// Bars per category, the series side by side, stacked, or lying down with `horizontal`.
    Bar,
    /// A line per series across the categories.
    Line,
    /// A line per series with the area under it filled, stacked with `stack`.
    Area,
    /// A full circle of slices, one per category.
    Pie,
    /// A ring of slices, one per category, with the total in its middle where `total` names it.
    Donut,
    /// A grid of cells, `x` along and `series` down, each shaded by its figure.
    Heatmap,
    /// A point per row, `x` against `y`, colored by `series` and sized by `value`.
    Scatter,
    /// The spread of one number: `x` cut into bins on round edges, each bar the rows in it.
    Histogram,
    /// Each category's spread of `y`: the quartiles' box, the median, whiskers and outliers.
    Boxplot,
    /// A running total: each category's change from where the one before ended, then the total.
    Waterfall,
    /// Stages narrowing by their figure, each with its share of the first.
    Funnel,
    /// A figure against its target and the bands of `steps` it falls in, a bar per category.
    Bullet,
    /// A line that holds each figure until the next category, then steps.
    Step,
    /// A band from low to high with a line through its middle, per category.
    Range,
    /// A forecast's nested bands and median against the truth.
    Fan,
    /// Each series a band flowing along `x`, stacked about a middle line.
    Stream,
    /// Bars and lines over the same categories, on a value axis each side.
    Dual,
    /// Panels stacked on one shared axis of `x`, one per `y` field or label of `series`, pointed
    /// at and zoomed together.
    Linked,
    /// A candle per category of `x` from the fields `ohlc` names, with moving averages and a
    /// panel of volume.
    Candlestick,
    /// A polygon per series over a spoke per category.
    Radar,
    /// A wedge per category round a circle, as long as its figure, the series stacked outward.
    Rose,
    /// One figure on a dial, in the shape `dial` names, colored by its step.
    Gauge,
    /// A ring per figure, from the outermost in, each filling toward its share of the scale.
    Rings,
    /// Boxes nested field by field along `path`, each as large as its figure.
    Treemap,
    /// Rings nested field by field along `path` from the middle out, each slice its share.
    Sunburst,
    /// The rows flowing from stage to stage along `path`, each band as wide as its weight.
    Sankey,
    /// The days of the months the rows fall in, each shaded by its figure.
    Calendar,
    /// An upright axis per `y` field and a line per row through its values.
    Parallel,
}

impl ChartKind {
    /// The kind by the web's name for it: `bar`, `line`, `area`, `pie`, `donut`, `heatmap`,
    /// `scatter`, `histogram`, `boxplot`, `waterfall`, `funnel`, `bullet`, `step`, `range`, `fan`,
    /// `stream`, `dual`, `linked`, `candlestick`, `radar`, `rose`, `gauge`, `rings`, `treemap`,
    /// `sunburst`, `sankey`, `calendar`, `parallel`.
    pub fn from_id(id: &str) -> Option<ChartKind> {
        Some(match id {
            "bar" => ChartKind::Bar,
            "line" => ChartKind::Line,
            "area" => ChartKind::Area,
            "pie" => ChartKind::Pie,
            "donut" => ChartKind::Donut,
            "heatmap" => ChartKind::Heatmap,
            "scatter" => ChartKind::Scatter,
            "histogram" => ChartKind::Histogram,
            "boxplot" => ChartKind::Boxplot,
            "waterfall" => ChartKind::Waterfall,
            "funnel" => ChartKind::Funnel,
            "bullet" => ChartKind::Bullet,
            "step" => ChartKind::Step,
            "range" => ChartKind::Range,
            "fan" => ChartKind::Fan,
            "stream" => ChartKind::Stream,
            "dual" => ChartKind::Dual,
            "linked" => ChartKind::Linked,
            "candlestick" => ChartKind::Candlestick,
            "radar" => ChartKind::Radar,
            "rose" => ChartKind::Rose,
            "gauge" => ChartKind::Gauge,
            "rings" => ChartKind::Rings,
            "treemap" => ChartKind::Treemap,
            "sunburst" => ChartKind::Sunburst,
            "sankey" => ChartKind::Sankey,
            "calendar" => ChartKind::Calendar,
            "parallel" => ChartKind::Parallel,
            _ => return None,
        })
    }

    pub fn id(self) -> &'static str {
        match self {
            ChartKind::Bar => "bar",
            ChartKind::Line => "line",
            ChartKind::Area => "area",
            ChartKind::Pie => "pie",
            ChartKind::Donut => "donut",
            ChartKind::Heatmap => "heatmap",
            ChartKind::Scatter => "scatter",
            ChartKind::Histogram => "histogram",
            ChartKind::Boxplot => "boxplot",
            ChartKind::Waterfall => "waterfall",
            ChartKind::Funnel => "funnel",
            ChartKind::Bullet => "bullet",
            ChartKind::Step => "step",
            ChartKind::Range => "range",
            ChartKind::Fan => "fan",
            ChartKind::Stream => "stream",
            ChartKind::Dual => "dual",
            ChartKind::Linked => "linked",
            ChartKind::Candlestick => "candlestick",
            ChartKind::Radar => "radar",
            ChartKind::Rose => "rose",
            ChartKind::Gauge => "gauge",
            ChartKind::Rings => "rings",
            ChartKind::Treemap => "treemap",
            ChartKind::Sunburst => "sunburst",
            ChartKind::Sankey => "sankey",
            ChartKind::Calendar => "calendar",
            ChartKind::Parallel => "parallel",
        }
    }
}

/// How bars and areas stack: on each other, or as shares of each category's total.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stack {
    Stacked,
    Percent,
}

/// The words a chart writes itself, beside the names its rows give, from the catalog's `chart.*`.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartWords {
    pub count: String,
    pub all: String,
    pub total: String,
    pub rise: String,
    pub fall: String,
    pub change: String,
    pub low: String,
    pub lower: String,
    pub median: String,
    pub upper: String,
    pub high: String,
    pub outlier: String,
    pub of_first: String,
    pub target: String,
    pub observed: String,
    pub to: String,
    pub open: String,
    pub close: String,
    pub average: String,
    /// The months, short.
    pub months: [String; 12],
    /// The weekdays by a letter, Monday first.
    pub weekdays: [String; 7],
}

impl Default for ChartWords {
    fn default() -> Self {
        Self::of(|id| sokkel_gpui::words::english_word(id))
    }
}

impl ChartWords {
    /// The words in the app's catalog.
    pub fn read(cx: &App) -> Self {
        Self::of(|id| word(cx, id))
    }

    fn of(word: impl Fn(&str) -> SharedString) -> Self {
        let word = |id: &str| word(id).to_string();
        let weekday = word("repeatField.weekdayName");
        Self {
            count: word("chart.count"),
            all: word("chart.all"),
            total: word("chart.total"),
            rise: word("chart.rise"),
            fall: word("chart.fall"),
            change: word("chart.change"),
            low: word("chart.low"),
            lower: word("chart.lower"),
            median: word("chart.median"),
            upper: word("chart.upper"),
            high: word("chart.high"),
            outlier: word("chart.outlier"),
            of_first: word("chart.ofFirst"),
            target: word("chart.target"),
            observed: word("chart.observed"),
            to: word("chart.to"),
            open: word("chart.open"),
            close: word("chart.close"),
            average: word("chart.average"),
            months: std::array::from_fn(|i| word(&format!("periodLabel.shortMonthNames.{i}"))),
            weekdays: std::array::from_fn(|i| {
                let day = ((i + 1) % 7).to_string();
                let name = fill(&weekday, &[("day", day.into())]);
                name.chars().take(1).flat_map(char::to_uppercase).collect()
            }),
        }
    }
}

/// How a histogram cuts its numbers into bins, as the web's `bins`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HistogramBins {
    /// About this many bins on round edges.
    Count(usize),
    /// Bins this wide; from `start`, `count` of them, where both are given, as a grid of charts
    /// gives each so they bin alike.
    Width {
        width: f64,
        start: Option<f64>,
        count: Option<usize>,
    },
}

/// One band of a fan, from its `low` field to its `high` field, as the web's `ChartBand`.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartBand {
    pub low: String,
    pub high: String,
    /// What the band is called in the legend and the tooltip; the fields' figures by default,
    /// `10-90` for `q10` and `q90`.
    pub label: Option<String>,
}

impl ChartBand {
    pub fn new(low: impl Into<String>, high: impl Into<String>) -> Self {
        Self {
            low: low.into(),
            high: high.into(),
            label: None,
        }
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
}

/// How a two-axis chart draws one series: bars or a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerMark {
    Bar,
    Line,
}

/// A two-axis chart's value axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisSide {
    Left,
    Right,
}

/// How a two-axis chart draws one series, as the web's `ChartLayer`: the first series is bars on
/// the left axis and the rest lines on the right by default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChartLayer {
    pub mark: Option<LayerMark>,
    pub axis: Option<AxisSide>,
}

/// One value axis of a two-axis chart, as the web's `ChartAxis`: its name written over it, a unit,
/// a format and a least step in place of the spec's, and its range.
#[derive(Clone, Default)]
pub struct ChartAxis {
    pub name: Option<String>,
    pub unit: Option<String>,
    pub format: Option<Format>,
    /// The least step between its ticks, in place of the spec's `min_step`.
    pub min_step: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

impl ChartAxis {
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: Some(name.into()),
            ..Self::default()
        }
    }

    pub fn unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    pub fn format(mut self, format: impl Fn(f64) -> String + 'static) -> Self {
        self.format = Some(Rc::new(format));
        self
    }

    /// The least step between its ticks, in place of the spec's: 1 for counts.
    pub fn min_step(mut self, step: f64) -> Self {
        self.min_step = Some(step);
        self
    }

    pub fn range(mut self, min: Option<f64>, max: Option<f64>) -> Self {
        self.min = min;
        self.max = max;
        self
    }
}

/// What a chart draws, read from rows, as the web's `ChartSpec` as far as these kinds read it.
/// Each kind says which fields it reads: most put `x`'s labels along an axis, combine `y` by
/// `aggregate` and split the rows into series by `series`.
#[derive(Clone, Default)]
pub struct ChartSpec {
    /// What the chart shows, for a screen reader: the chart is one image node named by it, as the
    /// web's `label` names its `role="img"`.
    pub label: String,
    pub rows: Rc<[Row]>,
    /// The field along the category axis, or the first number of a scatter.
    pub x: Option<String>,
    /// The fields whose numbers are drawn, one series each; without one the rows are counted.
    pub y: Vec<String>,
    /// The field that splits the rows into series.
    pub series: Option<String>,
    /// A third field: a scatter's point size.
    pub value: Option<String>,
    /// How the values that fall in one place are combined, one way for all or one per `y` field;
    /// the sum when none is given.
    pub aggregate: Vec<Aggregate>,
    pub stack: Option<Stack>,
    /// The stack a series joins, by its name, apart from the one `stack` draws.
    pub stacks: Vec<(String, String)>,
    /// Bars nearly touching, as a history of runs shows them.
    pub tight: bool,
    /// No value axis and no lines across, the categories in the code face.
    pub quiet: bool,
    /// A bar of zero as a line one pixel high.
    pub baseline: bool,
    /// Bars running sideways, the categories down the side; a bullet runs sideways unless this
    /// is `Some(false)`.
    pub horizontal: Option<bool>,
    /// Categories in this order first.
    pub order: Option<Vec<String>>,
    /// Series in this order first.
    pub series_order: Option<Vec<String>>,
    /// A color token for a series or a category by its name; `name/45` draws it that opaque.
    pub colors: Vec<(String, String)>,
    /// The color tokens series and categories take in turn where `colors` names none; the theme's
    /// order ([`SERIES_ORDER`]) by default. The first is also a heatmap's scale.
    pub palette: Option<Vec<String>>,
    /// How a figure is written in tooltips, and short on the value axis' ticks.
    pub format: Option<Format>,
    /// A unit written after each figure, on the value axis too.
    pub unit: String,
    /// What a field is called where the chart names it: a scatter's axes and tooltip, a heatmap's
    /// tooltip.
    pub field_names: Vec<(String, String)>,
    /// A heatmap's color scale shown beside the grid.
    pub show_scale: bool,
    /// A heatmap's labels along its category axis, every `n`th; as many as fit when left out, as
    /// the web's `labelEvery`.
    pub label_every: Option<usize>,
    /// A scatter's axes, or a line's value axis, fitted to the values rather than starting at zero.
    pub fit: bool,
    /// The least step between the value axis' ticks and grid lines (a scatter's y axis), as the
    /// web's `minStep` (ECharts' `minInterval`): 1 for counts, so whole figures from 0 to 1 tick at
    /// 0 and 1, never at 0.2 and 0.4. A two-axis chart's axes each take their own in `left_axis`
    /// and `right_axis`, this where they set none; left out, the round steps however fine.
    pub min_step: Option<f64>,
    /// A ring's total written in its middle, with this word under it.
    pub total: Option<String>,
    /// The color tokens a heatmap's scale runs through: one shades from the card to it, several
    /// are stepped through. The palette's first by default.
    pub scale: Vec<String>,
    /// Where a heatmap's scale starts and ends; the smallest and largest figure by default.
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// A gauge's dial.
    pub dial: GaugeDial,
    /// A gauge's figure at the small figure size.
    pub small: bool,
    /// A radar's rings, 4 by default.
    pub levels: Option<usize>,
    /// A radar's rings as circles, not polygons.
    pub round: bool,
    /// A radar's spokes that end elsewhere than `max`, by category.
    pub rims: Vec<(String, f64)>,
    /// The fields a treemap, a sunburst or a sankey nests or flows along, outermost or first first.
    pub path: Vec<String>,
    /// The app's own words for what the chart names itself; the catalog's without them. To change
    /// one: `ChartWords { total: "Sum".into(), ..ChartWords::read(cx) }`.
    pub words: Option<ChartWords>,
    /// The locale figures are written in without a `format`, `nb-NO`; the app's without one.
    pub locale: Option<String>,
    /// How a histogram cuts its numbers; about one more bin than the base-2 log of how many there
    /// are, from 5 to 30, by default.
    pub bins: Option<HistogramBins>,
    /// The area under a step chart's line (none by default) or an area chart's (even by default),
    /// evenly or fading; a radar's polygons' fill, none leaving them outlines.
    pub fill: Option<Fill>,
    /// A range's, a fan's or a two-axis chart's lines drawn smooth rather than straight between
    /// points; a parallel chart's lines curved between its axes.
    pub smooth: bool,
    /// A fan's bands from the outermost in.
    pub bands: Vec<ChartBand>,
    /// The field drawn as dots against a fan: the truth.
    pub points: Option<String>,
    /// The field drawn as a solid line on the rows before a fan's forecast starts.
    pub history: Option<String>,
    /// Whether a fan's median is drawn from the last `history` figure before the forecast; true
    /// when not given.
    pub bridge: Option<bool>,
    /// How a two-axis chart draws each series or `y` field, by its name.
    pub layers: Vec<(String, ChartLayer)>,
    /// A two-axis chart's value axes: each one's name, unit, format and range.
    pub left_axis: Option<ChartAxis>,
    pub right_axis: Option<ChartAxis>,
    /// Series and categories named for a state drawn in its status color, as the web's
    /// `statuses`: `Some` knows the run states ([`RUN_STATUSES`]), and the app's own states
    /// it lists, each with the color it is drawn in (`good`, `critical`, `warning`, `info`,
    /// `neutral` or a run state's). A name in `colors` keeps its own token.
    pub statuses: Option<Vec<(String, String)>>,
    /// A threshold scale: the steps after the first drawn as dashed lines across, each with its
    /// figure at its end; a bullet's bands, and a gauge's band and the step its figure takes its
    /// color from.
    pub steps: Vec<ChartStep>,
    /// Dashed lines down at categories of `x`, each labeled at its top.
    pub marks: Vec<ChartMark>,
    /// Dashed lines across at values, each with its label and figure at its end; the value axis
    /// reaches each.
    pub targets: Vec<ChartTarget>,
    /// Series drawn as a thin dashed line with no area or points: a reference (a radar's outline
    /// alone).
    pub dashed: Vec<String>,
    /// The series (or a pie's slices, or a scatter's groups) left out, as a legend hides them.
    pub hidden: Vec<String>,
    /// The series emphasized, as a legend's hovered entry: the others are blurred.
    pub hovered: Option<String>,
    /// How each of a linked chart's panels is drawn, by its series' name.
    pub panels: Vec<(String, crate::LinkedPanel)>,
    /// Whether a linked chart's panels share one value scale: by default where `series` splits
    /// one measure into panels.
    pub scales: Option<crate::Scales>,
    /// The part of the axis a linked or candlestick chart opens on; a candlestick draws its
    /// slider only with one.
    pub zoom: Option<crate::Zoom>,
    /// The fields a candlestick chart reads each category's figures from.
    pub ohlc: Option<crate::Ohlc>,
    /// Moving averages a candlestick chart draws over its closes, each over this many categories.
    pub averages: Vec<usize>,
}

/// The shape of a gauge's dial, as the web's `GaugeDial`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GaugeDial {
    /// A thick arc from 215 degrees round to -35, filled to the figure.
    #[default]
    Arc,
    /// A whole ring from the top, filled clockwise.
    Ring,
    /// A half circle across the room's foot.
    Half,
    /// The steps' colors as the arc, a pointer at the figure.
    Bands,
    /// A needle over ticks and round figures.
    Needle,
}

impl ChartSpec {
    pub fn new(rows: impl Into<Rc<[Row]>>) -> Self {
        Self {
            rows: rows.into(),
            ..Default::default()
        }
    }

    pub fn x(mut self, field: impl Into<String>) -> Self {
        self.x = Some(field.into());
        self
    }

    /// A field whose numbers are drawn; called again, a series for each.
    pub fn y(mut self, field: impl Into<String>) -> Self {
        self.y.push(field.into());
        self
    }

    pub fn series(mut self, field: impl Into<String>) -> Self {
        self.series = Some(field.into());
        self
    }

    pub fn value(mut self, field: impl Into<String>) -> Self {
        self.value = Some(field.into());
        self
    }

    pub fn aggregate(mut self, how: Aggregate) -> Self {
        self.aggregate = vec![how];
        self
    }

    /// Each `y` field combined its own way, in order.
    pub fn aggregates(mut self, how: impl IntoIterator<Item = Aggregate>) -> Self {
        self.aggregate = how.into_iter().collect();
        self
    }

    pub fn stack(mut self, stack: Stack) -> Self {
        self.stack = Some(stack);
        self
    }

    /// `name` stacked with the other series of `stack`.
    pub fn stacked_in(mut self, name: impl Into<String>, stack: impl Into<String>) -> Self {
        self.stacks.push((name.into(), stack.into()));
        self
    }

    pub fn tight(mut self, tight: bool) -> Self {
        self.tight = tight;
        self
    }

    pub fn quiet(mut self, quiet: bool) -> Self {
        self.quiet = quiet;
        self
    }

    pub fn baseline(mut self, baseline: bool) -> Self {
        self.baseline = baseline;
        self
    }

    pub fn horizontal(mut self, horizontal: bool) -> Self {
        self.horizontal = Some(horizontal);
        self
    }

    pub fn order(mut self, order: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.order = Some(order.into_iter().map(Into::into).collect());
        self
    }

    pub fn series_order(mut self, order: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.series_order = Some(order.into_iter().map(Into::into).collect());
        self
    }

    /// `name` drawn in the color `token`.
    pub fn color(mut self, name: impl Into<String>, token: impl Into<String>) -> Self {
        self.colors.push((name.into(), token.into()));
        self
    }

    pub fn palette(mut self, tokens: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.palette = Some(tokens.into_iter().map(Into::into).collect());
        self
    }

    pub fn format(mut self, format: impl Fn(f64) -> String + 'static) -> Self {
        self.format = Some(Rc::new(format));
        self
    }

    pub fn unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = unit.into();
        self
    }

    /// `field` called `name` where the chart names it.
    pub fn field_name(mut self, field: impl Into<String>, name: impl Into<String>) -> Self {
        self.field_names.push((field.into(), name.into()));
        self
    }

    pub fn show_scale(mut self, show: bool) -> Self {
        self.show_scale = show;
        self
    }

    /// A heatmap's labels along its category axis, every `every`th, as the web's `labelEvery`.
    pub fn label_every(mut self, every: usize) -> Self {
        self.label_every = Some(every.max(1));
        self
    }

    pub fn fit(mut self, fit: bool) -> Self {
        self.fit = fit;
        self
    }

    /// The least step between the value axis' ticks: 1 for counts, so 0 to 1 ticks at 0 and 1.
    pub fn min_step(mut self, step: f64) -> Self {
        self.min_step = Some(step);
        self
    }

    pub fn total(mut self, word: impl Into<String>) -> Self {
        self.total = Some(word.into());
        self
    }

    pub fn scale(mut self, tokens: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.scale = tokens.into_iter().map(Into::into).collect();
        self
    }

    /// The value axis' start, for a kind that fixes it, such as a bullet's scale.
    pub fn min(mut self, min: f64) -> Self {
        self.min = Some(min);
        self
    }

    /// The value axis' end, for a kind that fixes it.
    pub fn max(mut self, max: f64) -> Self {
        self.max = Some(max);
        self
    }

    pub fn bins(mut self, bins: HistogramBins) -> Self {
        self.bins = Some(bins);
        self
    }

    /// A step chart's area under its line, or a radar's polygons' fill.
    pub fn fill(mut self, fill: Fill) -> Self {
        self.fill = Some(fill);
        self
    }

    pub fn smooth(mut self, smooth: bool) -> Self {
        self.smooth = smooth;
        self
    }

    /// A fan's band; called again, the next one in.
    pub fn band(mut self, band: ChartBand) -> Self {
        self.bands.push(band);
        self
    }

    pub fn points(mut self, field: impl Into<String>) -> Self {
        self.points = Some(field.into());
        self
    }

    pub fn history(mut self, field: impl Into<String>) -> Self {
        self.history = Some(field.into());
        self
    }

    pub fn bridge(mut self, bridge: bool) -> Self {
        self.bridge = Some(bridge);
        self
    }

    /// How a two-axis chart draws `name`.
    pub fn layer(mut self, name: impl Into<String>, layer: ChartLayer) -> Self {
        self.layers.push((name.into(), layer));
        self
    }

    pub fn left_axis(mut self, axis: ChartAxis) -> Self {
        self.left_axis = Some(axis);
        self
    }

    pub fn right_axis(mut self, axis: ChartAxis) -> Self {
        self.right_axis = Some(axis);
        self
    }

    pub fn dial(mut self, dial: GaugeDial) -> Self {
        self.dial = dial;
        self
    }

    pub fn small(mut self, small: bool) -> Self {
        self.small = small;
        self
    }

    pub fn levels(mut self, levels: usize) -> Self {
        self.levels = Some(levels);
        self
    }

    pub fn round(mut self, round: bool) -> Self {
        self.round = round;
        self
    }

    pub fn rim(mut self, category: impl Into<String>, end: f64) -> Self {
        self.rims.push((category.into(), end));
        self
    }

    /// Every series or category named for a run state in its status color, as the web's
    /// `statuses: true`.
    pub fn statuses(mut self, on: bool) -> Self {
        self.statuses = on.then(|| self.statuses.take().unwrap_or_default());
        self
    }

    /// The app's own state `name` drawn in `color` (`good`, `critical`, `warning`, `info`,
    /// `neutral` or a run state), as an entry of the web's `StatusMap`; turns `statuses` on.
    pub fn status(mut self, name: impl Into<String>, color: impl Into<String>) -> Self {
        self.statuses
            .get_or_insert_with(Vec::new)
            .push((name.into(), color.into()));
        self
    }

    /// A threshold scale, its steps from the axis' start up; a bullet's bands or a gauge's band.
    pub fn steps(mut self, steps: impl IntoIterator<Item = ChartStep>) -> Self {
        self.steps = steps.into_iter().collect();
        self
    }

    /// A dashed line down at a category, labeled at its top.
    pub fn mark(mut self, mark: ChartMark) -> Self {
        self.marks.push(mark);
        self
    }

    /// A dashed line across at a value, the value axis reaching it.
    pub fn target(mut self, target: ChartTarget) -> Self {
        self.targets.push(target);
        self
    }

    /// `name` drawn as a reference: thin and dashed, with no area or points.
    pub fn dashed(mut self, name: impl Into<String>) -> Self {
        self.dashed.push(name.into());
        self
    }

    /// These series left out, as a legend hides them.
    pub fn hidden(mut self, names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.hidden = names.into_iter().map(Into::into).collect();
        self
    }

    /// This series emphasized and the others blurred, as a legend's hovered entry.
    pub fn hovered(mut self, name: Option<impl Into<String>>) -> Self {
        self.hovered = name.map(Into::into);
        self
    }

    /// What the chart shows, for a screen reader, as the web's `label`.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    pub fn path(mut self, fields: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.path = fields.into_iter().map(Into::into).collect();
        self
    }

    /// How a linked chart draws the panel of series `name`.
    pub fn panel(mut self, name: impl Into<String>, panel: crate::LinkedPanel) -> Self {
        self.panels.push((name.into(), panel));
        self
    }

    pub fn scales(mut self, scales: crate::Scales) -> Self {
        self.scales = Some(scales);
        self
    }

    pub fn zoom(mut self, zoom: crate::Zoom) -> Self {
        self.zoom = Some(zoom);
        self
    }

    pub fn ohlc(mut self, ohlc: crate::Ohlc) -> Self {
        self.ohlc = Some(ohlc);
        self
    }

    pub fn averages(mut self, spans: impl IntoIterator<Item = usize>) -> Self {
        self.averages = spans.into_iter().collect();
        self
    }

    pub fn words(mut self, words: ChartWords) -> Self {
        self.words = Some(words);
        self
    }

    /// The locale its figures are written in, in place of the app's.
    pub fn locale(mut self, tag: impl Into<String>) -> Self {
        self.locale = Some(tag.into());
        self
    }

    /// The spec as it is drawn: the words from the catalog and the app's locale where the app gave
    /// the spec none.
    pub(crate) fn said(mut self, cx: &App) -> Self {
        self.words.get_or_insert_with(|| ChartWords::read(cx));
        self.locale.get_or_insert_with(|| locale(cx).to_owned());
        self
    }

    /// The locale it is written in, American English before [`Self::said`].
    pub(crate) fn tongue(&self) -> &str {
        self.locale.as_deref().unwrap_or(ENGLISH)
    }

    /// The words it is drawn in, English before [`Self::said`].
    pub(crate) fn wording(&self) -> &ChartWords {
        static ENGLISH: LazyLock<ChartWords> = LazyLock::new(ChartWords::default);
        self.words.as_ref().unwrap_or(&ENGLISH)
    }

    /// Whether `name` is drawn: not hidden by a legend.
    pub fn shown(&self, name: &str) -> bool {
        !self.hidden.iter().any(|one| one == name)
    }

    /// The token a state's status color is drawn in where `statuses` knows `name`: the app's own
    /// states first, then the run states.
    pub(crate) fn status_of(&self, name: &str) -> Option<String> {
        let own = self.statuses.as_ref()?;
        match own.iter().find(|(state, _)| state == name) {
            Some((_, color)) => Some(status_token(color)),
            None => RUN_STATUSES.contains(&name).then(|| status_token(name)),
        }
    }

    /// The stack a series joins: the one named for it, or the one `stack` draws.
    pub(crate) fn stack_of(&self, name: &str) -> Option<&str> {
        self.stacks
            .iter()
            .find(|(one, _)| one == name)
            .map(|(_, stack)| stack.as_str())
            .or(self.stack.map(|_| "all"))
    }

    /// The spec's dashed lines across, as the web's `stepLines`: each step after the first with a
    /// value, its figure written at its end, then each target with its label and figure, the axis
    /// reaching it; in its color token, the muted ink by default.
    pub(crate) fn across(&self, t: &Tokens) -> Vec<Across> {
        let color = |token: &Option<String>| {
            token
                .as_deref()
                .map_or_else(|| t.color("muted-foreground"), |c| token_color(t, c))
        };
        let steps = self.steps.iter().skip(1).filter_map(|step| {
            Some(Across {
                value: step.value?,
                color: color(&step.color),
                text: Some(self.written(step.value)),
                tick: false,
                width: 1.0,
            })
        });
        let targets = self.targets.iter().map(|target| {
            let value = self.written(Some(target.value));
            Across {
                value: target.value,
                color: color(&target.color),
                text: Some(match &target.label {
                    Some(label) => format!("{label} {value}"),
                    None => value,
                }),
                tick: false,
                width: 1.0,
            }
        });
        steps.chain(targets).collect()
    }

    /// The spec's dashed lines down at its marked categories, among `categories`.
    pub(crate) fn downs(&self, t: &Tokens, categories: &[String]) -> Vec<Down> {
        self.marks
            .iter()
            .filter_map(|mark| {
                Some(Down {
                    at: categories.iter().position(|c| *c == mark.x)?,
                    color: mark
                        .color
                        .as_deref()
                        .map_or_else(|| t.color("muted-foreground"), |c| token_color(t, c)),
                    label: mark.label.clone(),
                })
            })
            .collect()
    }

    /// The distinct labels of a field of the rows, those of `order` first.
    pub(crate) fn distinct(&self, field: &str, order: Option<&[String]>) -> Vec<String> {
        ordered(labels(&self.rows, field).names.clone(), order)
    }

    /// The rows as categories and series, as shares where the spec stacks them to 100%.
    pub fn pivot(&self) -> Option<Pivot> {
        let x = self.x.as_deref()?;
        let by = PivotSpec {
            rows: &self.rows,
            x,
            y: &self.y,
            series: self.series.as_deref(),
            aggregate: &self.aggregate,
            order: self.order.as_deref(),
            series_order: self.series_order.as_deref(),
            count: Some(&self.wording().count),
        };
        let data = kept_pivot(&self.rows, &by);
        Some(if self.stack == Some(Stack::Percent) {
            Pivot {
                series: as_shares(&data.series),
                ..data
            }
        } else {
            data
        })
    }

    /// What a field is called: its name in `field_names`, or the field itself.
    pub fn named<'a>(&'a self, field: &'a str) -> &'a str {
        self.field_names
            .iter()
            .find(|(one, _)| one == field)
            .map_or(field, |(_, name)| name.as_str())
    }

    /// The `index`th token of the palette, where it gives one.
    pub(crate) fn palette_token(&self, index: usize) -> Option<&str> {
        let palette = self.palette.as_ref().filter(|p| !p.is_empty())?;
        Some(palette[index % palette.len()].as_str())
    }

    /// A series' or a category's color: the token `colors` names for it, its state's status color
    /// where `statuses` knows it, or the next in the palette or the theme's order, as the web's
    /// `colorOf` over `withStatuses`.
    pub fn color_of(&self, t: &Tokens, name: &str, index: usize) -> Hsla {
        let named = self
            .colors
            .iter()
            .find(|(one, _)| one == name)
            .map(|(_, token)| token.clone())
            .or_else(|| self.status_of(name));
        match named.or_else(|| self.palette_token(index).map(str::to_owned)) {
            Some(token) => token_color(t, &token),
            None => t.color(SERIES_ORDER[index % SERIES_ORDER.len()]),
        }
    }

    /// A figure as a tooltip writes it: by `format`, or grouped with at most two decimals, then the
    /// unit; a dash for none.
    pub fn written(&self, value: Option<f64>) -> String {
        match value {
            None => "\u{2014}".to_owned(),
            Some(value) => format!("{}{}", self.written_bare(value), self.unit),
        }
    }

    pub(crate) fn written_bare(&self, value: f64) -> String {
        match &self.format {
            Some(format) => format(value),
            None => format_number_in(value, self.tongue()),
        }
    }

    /// A share in percent, to one decimal.
    pub(crate) fn share(&self, share: f64) -> String {
        format!("{}%", format_value_in(share, Some(1), self.tongue()))
    }

    /// The least step of a value axis: `axis`' own, else the spec's, as the web's
    /// `axes.left.minStep ?? minStep`.
    pub(crate) fn least_step(&self, axis: Option<&ChartAxis>) -> Option<f64> {
        axis.and_then(|axis| axis.min_step).or(self.min_step)
    }

    /// The least step of a chart of one value axis: `left_axis`' own, else the spec's.
    pub(crate) fn value_step(&self) -> Option<f64> {
        self.least_step(self.left_axis.as_ref())
    }

    /// A value axis' tick: by `format`, its figure short, then `unit`, as the web's `tickWriter`.
    pub(crate) fn tick(&self, value: f64, unit: &str) -> String {
        match &self.format {
            Some(format) => format!("{}{unit}", compact_written(&format(value), value, self.tongue())),
            None => format!("{}{unit}", format_tick_in(value, self.tongue())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Cell;

    fn runs() -> Vec<Row> {
        [
            ("nightly-export", "succeeded", 120.0),
            ("nightly-export", "failed", 40.0),
            ("sync-inventory", "succeeded", 60.0),
            ("rebuild-index", "succeeded", 30.0),
        ]
        .into_iter()
        .map(|(job, state, ms)| {
            Row::of([
                ("job", Cell::from(job)),
                ("state", Cell::from(state)),
                ("duration", Cell::Number(ms)),
            ])
        })
        .collect()
    }

    #[test]
    fn a_spec_pivots_its_rows_and_stacks_to_shares() {
        let spec = ChartSpec::new(runs()).x("job").y("duration").series("state");
        let data = spec.pivot().expect("an x");
        assert_eq!(data.categories, ["nightly-export", "sync-inventory", "rebuild-index"]);
        assert_eq!(data.series[1].values, [Some(40.0), None, None]);
        let shares = spec.clone().stack(Stack::Percent).pivot().expect("an x");
        assert_eq!(shares.series[0].values[0], Some(75.0));
        assert!(ChartSpec::new(runs()).pivot().is_none());
    }

    #[test]
    fn values_are_written_by_the_format_and_the_unit() {
        let spec = ChartSpec::new(Vec::new()).unit(" ms");
        assert_eq!(spec.written(Some(1234.5)), "1,234.5 ms");
        assert_eq!(spec.written(None), "—");
        assert_eq!(spec.tick(1500.0, &spec.unit), "1.5K ms");
        let nb = spec.clone().locale("nb-NO");
        assert_eq!(nb.written(Some(1500.25)), "1\u{a0}500,25 ms");
        assert_eq!(nb.tick(1500.0, &nb.unit), "1,5K ms");
        assert_eq!(nb.share(33.333), "33,3%");
        let spec = spec.format(|v| format!("${}", sokkel_gpui::numbers::locale_number(v)));
        assert_eq!(spec.tick(30_000.0, ""), "$30K");
    }

    #[test]
    fn kinds_go_by_the_webs_names() {
        for kind in [
            ChartKind::Bar,
            ChartKind::Line,
            ChartKind::Area,
            ChartKind::Pie,
            ChartKind::Donut,
            ChartKind::Heatmap,
            ChartKind::Scatter,
            ChartKind::Histogram,
            ChartKind::Boxplot,
            ChartKind::Waterfall,
            ChartKind::Funnel,
            ChartKind::Bullet,
            ChartKind::Step,
            ChartKind::Range,
            ChartKind::Fan,
            ChartKind::Stream,
            ChartKind::Dual,
            ChartKind::Linked,
            ChartKind::Candlestick,
            ChartKind::Radar,
            ChartKind::Rose,
            ChartKind::Gauge,
            ChartKind::Rings,
            ChartKind::Treemap,
            ChartKind::Sunburst,
            ChartKind::Sankey,
            ChartKind::Calendar,
            ChartKind::Parallel,
        ] {
            assert_eq!(ChartKind::from_id(kind.id()), Some(kind));
        }
        assert_eq!(ChartKind::from_id("map"), None);
    }
}
