//! The content of a chart, from rows: its kind and its [`ChartSpec`].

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

/// The fill of the areas below the series of a line chart. It is none, a fade from each line to the
/// axis (from 40% of its color to 4%), or an even fill (15%).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fill {
    #[default]
    None,
    Gradient,
    Solid,
}

/// The kinds of chart, with their names in sokkel-ui.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChartKind {
    /// Bars for each category. The bars of the series are side by side or stacked, and they are
    /// horizontal with `horizontal`.
    Bar,
    /// A line for each series across the categories.
    Line,
    /// A line for each series with a fill below it, stacked with `stack`.
    Area,
    /// A full circle of slices, one for each category.
    Pie,
    /// A ring of slices, one for each category. The total is in its center when `total` gives it a
    /// name.
    Donut,
    /// A grid of cells, with `x` across and `series` down. Each cell has a shade for its figure.
    Heatmap,
    /// A point for each row, `x` against `y`. `series` sets its color, and `value` sets its size.
    Scatter,
    /// The distribution of one number. `x` is cut into bins with round edges, and each bar is the
    /// number of rows in the bin.
    Histogram,
    /// The distribution of `y` in each category: the box of the quartiles, the median, the whiskers
    /// and the outliers.
    Boxplot,
    /// A running total: the change of each category from the end of the previous one, then the
    /// total.
    Waterfall,
    /// Stages that become narrower with their figure, each with its share of the first.
    Funnel,
    /// A figure against its target and the bands of `steps`, with one bar for each category.
    Bullet,
    /// A line that keeps each figure until the next category, and then steps to the next figure.
    Step,
    /// A band from low to high for each category, with a line through its middle.
    Range,
    /// The nested bands and the median of a forecast, against the actual values.
    Fan,
    /// A band for each series that flows along `x`, stacked around a middle line.
    Stream,
    /// Bars and lines for the same categories, with a value axis on each side.
    Dual,
    /// Stacked panels with one shared `x` axis, one for each `y` field or label of `series`. The
    /// pointer and the zoom are the same in all of them.
    Linked,
    /// A candle for each category of `x`, from the fields of `ohlc`, with moving averages and a
    /// panel of volume.
    Candlestick,
    /// A polygon for each series, with a spoke for each category.
    Radar,
    /// A wedge for each category in a circle. The length of a wedge is its figure, and the series
    /// are stacked outward.
    Rose,
    /// One figure on a dial. `dial` sets the shape, and the step of the figure sets the color.
    Gauge,
    /// A ring for each figure, with the outermost first. Each fills to its share of the scale.
    Rings,
    /// Nested boxes, one level for each field of `path`. The size of a box is its figure.
    Treemap,
    /// Nested rings from the center out, one for each field of `path`. The size of a slice is its
    /// share.
    Sunburst,
    /// The rows as flows from stage to stage along `path`. The width of a band is its weight.
    Sankey,
    /// The days of the months that contain the rows, each with a shade for its figure.
    Calendar,
    /// A vertical axis for each `y` field, and a line for each row through its values.
    Parallel,
}

impl ChartKind {
    /// The kind by its name on the web: `bar`, `line`, `area`, `pie`, `donut`, `heatmap`,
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

/// How bars and areas stack: on top of each other, or as shares of the total of each category.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stack {
    Stacked,
    Percent,
}

/// The words of a chart itself, in addition to the names from its rows. They come from `chart.*` in
/// the catalog.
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
    /// The short names of the months.
    pub months: [String; 12],
    /// The weekdays as one letter each, with Monday first.
    pub weekdays: [String; 7],
}

impl Default for ChartWords {
    fn default() -> Self {
        Self::of(|id| sokkel_gpui::words::english_word(id))
    }
}

impl ChartWords {
    /// The words from the catalog of the app.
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

/// How a histogram cuts its numbers into bins, as `bins` on the web.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HistogramBins {
    /// Approximately this number of bins, with round edges.
    Count(usize),
    /// Bins with this width. When `start` and `count` are given, there are `count` bins from
    /// `start`. A grid of charts gives both to each chart, so that all have the same bins.
    Width {
        width: f64,
        start: Option<f64>,
        count: Option<usize>,
    },
}

/// One band of a fan, from its `low` field to its `high` field, as `ChartBand` on the web.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartBand {
    pub low: String,
    pub high: String,
    /// The name of the band in the legend and the tooltip. The default is the numbers in the
    /// fields, `10-90` for `q10` and `q90`.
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

/// The mark of one series in a two-axis chart: bars or a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerMark {
    Bar,
    Line,
}

/// The side of a value axis in a two-axis chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisSide {
    Left,
    Right,
}

/// How a two-axis chart draws one series, as `ChartLayer` on the web. By default, the first series
/// is bars on the left axis, and the others are lines on the right axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChartLayer {
    pub mark: Option<LayerMark>,
    pub axis: Option<AxisSide>,
}

/// One value axis of a two-axis chart, as `ChartAxis` on the web. It has a name above it and a
/// range. It also has a unit, a format and a minimum step, which replace those of the spec.
#[derive(Clone, Default)]
pub struct ChartAxis {
    pub name: Option<String>,
    pub unit: Option<String>,
    pub format: Option<Format>,
    /// The minimum step between its ticks, in place of `min_step` of the spec.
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

    /// The minimum step between its ticks, in place of that of the spec: 1 for counts.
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

/// The content of a chart, from rows. It is the part of `ChartSpec` on the web that these kinds
/// use.
///
/// Each kind uses its own fields. Most kinds put the labels of `x` along an axis, combine `y` by
/// `aggregate`, and divide the rows into series by `series`.
#[derive(Clone, Default)]
pub struct ChartSpec {
    /// The description of the chart for a screen reader. The chart is one image node with this
    /// name, as `label` on the web names its `role="img"`.
    pub label: String,
    pub rows: Rc<[Row]>,
    /// The field along the category axis, or the first number of a scatter.
    pub x: Option<String>,
    /// The fields whose numbers are drawn, with one series for each. Without a field, the rows are
    /// counted.
    pub y: Vec<String>,
    /// The field that divides the rows into series.
    pub series: Option<String>,
    /// A third field: the size of a point in a scatter.
    pub value: Option<String>,
    /// How to combine the values in one place: one way for all, or one for each `y` field. The
    /// default is the sum.
    pub aggregate: Vec<Aggregate>,
    pub stack: Option<Stack>,
    /// The stack of a series, by the name of the series, separate from the stack of `stack`.
    pub stacks: Vec<(String, String)>,
    /// Whether the bars almost touch, as in a history of runs.
    pub tight: bool,
    /// Whether the chart has no value axis and no lines across, with the categories in the code
    /// font.
    pub quiet: bool,
    /// Whether a bar of zero is a line of one pixel.
    pub baseline: bool,
    /// Whether the bars are horizontal, with the categories down the side. A bullet is horizontal
    /// unless this is `Some(false)`.
    pub horizontal: Option<bool>,
    /// The first categories, in this order.
    pub order: Option<Vec<String>>,
    /// The first series, in this order.
    pub series_order: Option<Vec<String>>,
    /// A color token for a series or a category, by its name. `name/45` also sets the opacity.
    pub colors: Vec<(String, String)>,
    /// The color tokens for the series and categories without a color in `colors`, in turn. The
    /// default is the order of the theme ([`SERIES_ORDER`]). The first is also the scale of a
    /// heatmap.
    pub palette: Option<Vec<String>>,
    /// The format of a figure in tooltips, and in short form on the ticks of the value axis.
    pub format: Option<Format>,
    /// The unit after each figure, also on the value axis.
    pub unit: String,
    /// The name of a field in the chart: on the axes and in the tooltip of a scatter, and in the
    /// tooltip of a heatmap.
    pub field_names: Vec<(String, String)>,
    /// Whether the color scale of a heatmap shows beside the grid.
    pub show_scale: bool,
    /// Shows every `n`th label along the category axis of a heatmap, as `labelEvery` on the web.
    /// The default is as many labels as fit.
    pub label_every: Option<usize>,
    /// Whether the axes of a scatter, or the value axis of a line, fit the values and do not start
    /// at zero.
    pub fit: bool,
    /// The minimum step between the ticks and grid lines of the value axis (the y axis of a
    /// scatter). It is `minStep` on the web, and `minInterval` of ECharts.
    ///
    /// It is 1 for counts, so that full figures from 0 to 1 have ticks at 0 and 1, and never at 0.2
    /// and 0.4. The axes of a two-axis chart have their own in `left_axis` and `right_axis`, and
    /// use this one when they have none. Without it, the axis uses round steps of any size.
    pub min_step: Option<f64>,
    /// Shows the total of a ring in its center, with this word below it.
    pub total: Option<String>,
    /// The color tokens of the scale of a heatmap. One token is a shade from the card color to that
    /// token, and several tokens are steps. The default is the first color of the palette.
    pub scale: Vec<String>,
    /// The ends of the scale of a heatmap. The default is the smallest and the largest figure.
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// The shape of the dial of a gauge.
    pub dial: GaugeDial,
    /// Whether the figure of a gauge has the small figure size.
    pub small: bool,
    /// The number of rings of a radar. The default is 4.
    pub levels: Option<usize>,
    /// Whether the rings of a radar are circles and not polygons.
    pub round: bool,
    /// The spokes of a radar, by category, that have an end other than `max`.
    pub rims: Vec<(String, f64)>,
    /// The fields for the levels of a treemap or a sunburst, or for the stages of a sankey. The
    /// outermost level or the first stage is first.
    pub path: Vec<String>,
    /// The app's own words for the names from the chart itself. The default is the words of the
    /// catalog. To change one: `ChartWords { total: "Sum".into(), ..ChartWords::read(cx) }`.
    pub words: Option<ChartWords>,
    /// The locale of the figures without a `format`, `nb-NO`. The default is that of the app.
    pub locale: Option<String>,
    /// How a histogram cuts its numbers. The default is approximately one bin more than the base-2
    /// logarithm of their count, from 5 to 30.
    pub bins: Option<HistogramBins>,
    /// The fill below the line of a step chart (the default is none) or an area chart (the default
    /// is even). It is also the fill of the polygons of a radar, where none shows only their
    /// outlines.
    pub fill: Option<Fill>,
    /// Whether the lines of a range, a fan or a two-axis chart are smooth, and not straight between
    /// points. In a parallel chart, the lines are curves between its axes.
    pub smooth: bool,
    /// The bands of a fan, with the outermost first.
    pub bands: Vec<ChartBand>,
    /// The field drawn as dots against a fan: the actual values.
    pub points: Option<String>,
    /// The field drawn as a solid line on the rows before the forecast of a fan starts.
    pub history: Option<String>,
    /// Whether the median of a fan starts at the last `history` figure before the forecast. The
    /// default is true.
    pub bridge: Option<bool>,
    /// How a two-axis chart draws each series or `y` field, by its name.
    pub layers: Vec<(String, ChartLayer)>,
    /// The value axes of a two-axis chart. Each has a name, a unit, a format and a range.
    pub left_axis: Option<ChartAxis>,
    pub right_axis: Option<ChartAxis>,
    /// Draws the series and categories with the name of a state in its status color, as `statuses`
    /// on the web. `Some` includes the known run states ([`RUN_STATUSES`]) and the app's own states
    /// in the list.
    ///
    /// Each state in the list has its color (`good`, `critical`, `warning`, `info`, `neutral` or
    /// that of a run state). A name in `colors` keeps its own token.
    pub statuses: Option<Vec<(String, String)>>,
    /// A threshold scale. The steps after the first are dashed lines across, each with its figure
    /// at its end. For a bullet they are its bands. For a gauge they are its band, and the step of
    /// the figure sets its color.
    pub steps: Vec<ChartStep>,
    /// Dashed lines down at categories of `x`, each with its label at its top.
    pub marks: Vec<ChartMark>,
    /// Dashed lines across at values, each with its label and figure at its end. The value axis
    /// includes all of them.
    pub targets: Vec<ChartTarget>,
    /// Series drawn as a reference: a thin dashed line without an area or points (in a radar, only
    /// an outline).
    pub dashed: Vec<String>,
    /// The hidden series (or slices of a pie, or groups of a scatter), as set by a legend.
    pub hidden: Vec<String>,
    /// The emphasized series, as the entry of a legend with the pointer. The others are blurred.
    pub hovered: Option<String>,
    /// The look of each panel of a linked chart, by the name of its series.
    pub panels: Vec<(String, crate::LinkedPanel)>,
    /// Whether the panels of a linked chart share one value scale. By default, they do when
    /// `series` divides one measure into panels.
    pub scales: Option<crate::Scales>,
    /// The part of the axis that a linked or candlestick chart shows at the start. A candlestick
    /// chart has a slider only with a zoom.
    pub zoom: Option<crate::Zoom>,
    /// The fields with the figures of each category in a candlestick chart.
    pub ohlc: Option<crate::Ohlc>,
    /// The moving averages of the closes in a candlestick chart. Each number is the number of
    /// categories in the average.
    pub averages: Vec<usize>,
}

/// The shape of the dial of a gauge, as `GaugeDial` on the web.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GaugeDial {
    /// A thick arc from 215 degrees to -35, filled up to the figure.
    #[default]
    Arc,
    /// A full ring that fills clockwise from the top.
    Ring,
    /// A half circle across the bottom of the room.
    Half,
    /// An arc in the colors of the steps, with a pointer at the figure.
    Bands,
    /// A needle above ticks and round figures.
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

    /// Adds a field whose numbers are drawn. Each more call adds a series.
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

    /// Combines each `y` field in its own way, in order.
    pub fn aggregates(mut self, how: impl IntoIterator<Item = Aggregate>) -> Self {
        self.aggregate = how.into_iter().collect();
        self
    }

    pub fn stack(mut self, stack: Stack) -> Self {
        self.stack = Some(stack);
        self
    }

    /// Stacks the series `name` with the other series of `stack`.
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

    /// Draws `name` in the color token `token`.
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

    /// Sets the name `name` for `field` in the chart.
    pub fn field_name(mut self, field: impl Into<String>, name: impl Into<String>) -> Self {
        self.field_names.push((field.into(), name.into()));
        self
    }

    pub fn show_scale(mut self, show: bool) -> Self {
        self.show_scale = show;
        self
    }

    /// Shows every `every`th label along the category axis of a heatmap, as `labelEvery` on the
    /// web.
    pub fn label_every(mut self, every: usize) -> Self {
        self.label_every = Some(every.max(1));
        self
    }

    pub fn fit(mut self, fit: bool) -> Self {
        self.fit = fit;
        self
    }

    /// The minimum step between the ticks of the value axis: 1 for counts, so that 0 to 1 has ticks
    /// at 0 and 1.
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

    /// The start of the value axis, for a kind with a fixed one, such as the scale of a bullet.
    pub fn min(mut self, min: f64) -> Self {
        self.min = Some(min);
        self
    }

    /// The end of the value axis, for a kind with a fixed one.
    pub fn max(mut self, max: f64) -> Self {
        self.max = Some(max);
        self
    }

    pub fn bins(mut self, bins: HistogramBins) -> Self {
        self.bins = Some(bins);
        self
    }

    /// The fill below the line of a step chart, or of the polygons of a radar.
    pub fn fill(mut self, fill: Fill) -> Self {
        self.fill = Some(fill);
        self
    }

    pub fn smooth(mut self, smooth: bool) -> Self {
        self.smooth = smooth;
        self
    }

    /// Adds a band of a fan. Each more call adds the next band inward.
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

    /// Sets how a two-axis chart draws `name`.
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

    /// Whether every series or category with the name of a run state has its status color, as
    /// `statuses: true` on the web.
    pub fn statuses(mut self, on: bool) -> Self {
        self.statuses = on.then(|| self.statuses.take().unwrap_or_default());
        self
    }

    /// Draws the app's own state `name` in `color` (`good`, `critical`, `warning`, `info`,
    /// `neutral` or a run state), as an entry of `StatusMap` on the web. It also turns on
    /// `statuses`.
    pub fn status(mut self, name: impl Into<String>, color: impl Into<String>) -> Self {
        self.statuses
            .get_or_insert_with(Vec::new)
            .push((name.into(), color.into()));
        self
    }

    /// A threshold scale, with its steps from the start of the axis up. For a bullet they are its
    /// bands, and for a gauge its band.
    pub fn steps(mut self, steps: impl IntoIterator<Item = ChartStep>) -> Self {
        self.steps = steps.into_iter().collect();
        self
    }

    /// Adds a dashed line down at a category, with its label at its top.
    pub fn mark(mut self, mark: ChartMark) -> Self {
        self.marks.push(mark);
        self
    }

    /// Adds a dashed line across at a value. The value axis includes the value.
    pub fn target(mut self, target: ChartTarget) -> Self {
        self.targets.push(target);
        self
    }

    /// Draws `name` as a reference: thin and dashed, without an area or points.
    pub fn dashed(mut self, name: impl Into<String>) -> Self {
        self.dashed.push(name.into());
        self
    }

    /// Hides these series, as a legend does.
    pub fn hidden(mut self, names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.hidden = names.into_iter().map(Into::into).collect();
        self
    }

    /// Emphasizes this series and blurs the others, as the entry of a legend with the pointer.
    pub fn hovered(mut self, name: Option<impl Into<String>>) -> Self {
        self.hovered = name.map(Into::into);
        self
    }

    /// The description of the chart for a screen reader, as `label` on the web.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    pub fn path(mut self, fields: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.path = fields.into_iter().map(Into::into).collect();
        self
    }

    /// Sets how a linked chart draws the panel of the series `name`.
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

    /// The locale of the figures, in place of that of the app.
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

    /// Whether `name` is drawn, because a legend does not hide it.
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

    /// The rows as categories and series. They are shares when the spec stacks them to 100%.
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

    /// The name of a field in `field_names`, or the field itself.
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

    /// The color of a series or a category, as `colorOf` with `withStatuses` on the web. It is the
    /// first of these:
    ///
    /// - the token in `colors`
    /// - the status color of its state, when `statuses` knows it
    /// - the next color in the palette, or in the order of the theme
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

    /// A figure as text for a tooltip, with its unit. It uses `format`, or groups with a maximum of
    /// two decimals. A missing figure is a dash.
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
