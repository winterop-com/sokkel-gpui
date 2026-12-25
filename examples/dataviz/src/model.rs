//! What the visualizer keeps, as the web's `model.ts` names it: datasets of typed columns and rows
//! of text, the views a chart is drawn as and the spec it reads its columns by, saved charts,
//! boards of them with their filters, and the preferences.

use std::rc::Rc;

use serde::{Deserialize, Deserializer, Serialize};
use sokkel_gpui::{Filter, numbers::locale_number};
use tidevann_shared::backend::Row;

/// One of a fixed few, by the word it is kept and picked by.
pub trait Choice: Copy + PartialEq + 'static {
    const ALL: &'static [Self];

    fn id(self) -> &'static str;

    fn label(self) -> &'static str;

    fn named(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|one| one.id() == id)
    }
}

/// An enum kept by the ids its choices have on the web.
macro_rules! choice {
    ($(#[$doc:meta])* $name:ident { $($one:ident = $id:literal, $label:literal;)* }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
        pub enum $name {
            $(#[serde(rename = $id)] $one,)*
        }

        impl Choice for $name {
            const ALL: &'static [Self] = &[$(Self::$one),*];

            fn id(self) -> &'static str {
                match self {
                    $(Self::$one => $id,)*
                }
            }

            fn label(self) -> &'static str {
                match self {
                    $(Self::$one => $label,)*
                }
            }
        }
    };
}

pub(crate) use choice;

choice! {
    /// What a column holds, which decides how its values are read, edited, filtered and charted.
    ColumnType {
        Text = "text", "Text";
        Number = "number", "Number";
        Date = "date", "Date";
        Region = "region", "Region";
    }
}

impl ColumnType {
    pub fn description(self) -> &'static str {
        match self {
            Self::Text => "Names and labels, charted as categories",
            Self::Number => "Figures that are added up, averaged and plotted",
            Self::Date => "Days as YYYY-MM-DD, binned by day, week or month",
            Self::Region => "Region names, drawn on the map",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Column {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: ColumnType,
}

impl Column {
    pub fn new(id: impl Into<String>, name: impl Into<String>, kind: ColumnType) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind,
        }
    }
}

/// A row: its id and a text for each of the dataset's columns, empty for none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataRow {
    pub id: String,
    pub cells: Vec<String>,
}

choice! {
    DatasetSource {
        Seed = "seed", "Demo";
        File = "file", "File";
        Paste = "paste", "Pasted";
        Link = "link", "Link";
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dataset {
    pub id: String,
    pub name: String,
    pub description: String,
    pub source: DatasetSource,
    pub columns: Vec<Column>,
    /// Shared, so that a dataset is cheap to hand on and one that did not change is told at once.
    #[serde(with = "shared_rows")]
    pub rows: Rc<Vec<DataRow>>,
    /// When it last changed, in milliseconds since 1970.
    pub updated_at: i64,
}

mod shared_rows {
    use super::{DataRow, Rc};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(rows: &Rc<Vec<DataRow>>, to: S) -> Result<S::Ok, S::Error> {
        rows.as_slice().serialize(to)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Rc<Vec<DataRow>>, D::Error> {
        Vec::deserialize(from).map(Rc::new)
    }
}

impl Dataset {
    /// Where the column a spec's field names stands.
    pub fn at(&self, id: Option<&str>) -> Option<usize> {
        let id = id?;
        self.columns.iter().position(|column| column.id == id)
    }

    pub fn column(&self, id: Option<&str>) -> Option<&Column> {
        self.at(id).map(|at| &self.columns[at])
    }

    pub fn first_of(&self, kind: ColumnType) -> Option<&Column> {
        self.columns.iter().find(|column| column.kind == kind)
    }
}

impl Row for Dataset {
    fn id(&self) -> &str {
        &self.id
    }
}

choice! {
    ViewKind {
        Bar = "bar", "Bar";
        Line = "line", "Line";
        Area = "area", "Area";
        Scatter = "scatter", "Scatter";
        Pie = "pie", "Pie";
        Heatmap = "heatmap", "Heatmap";
        Map = "map", "Map";
        Table = "table", "Table";
        Stat = "stat", "Figure";
    }
}

choice! {
    /// How the figures that fall in one place are combined.
    Aggregate {
        Sum = "sum", "Sum";
        Avg = "avg", "Mean";
        Count = "count", "Count";
        Min = "min", "Min";
        Max = "max", "Max";
    }
}

impl Aggregate {
    pub fn combine(self) -> sokkel_gpui_charts::data::Aggregate {
        use sokkel_gpui_charts::data::Aggregate as Combine;
        match self {
            Self::Sum => Combine::Sum,
            Self::Avg => Combine::Avg,
            Self::Count => Combine::Count,
            Self::Min => Combine::Min,
            Self::Max => Combine::Max,
        }
    }
}

choice! {
    /// How dates along a chart are grouped.
    DateBin {
        Day = "day", "Day";
        Week = "week", "Week";
        Month = "month", "Month";
    }
}

choice! {
    /// The categories in their own order (dates in time, names A to Z), or by their figure.
    SortOrder {
        Natural = "natural", "A to Z";
        Desc = "desc", "Largest";
        Asc = "asc", "Smallest";
    }
}

/// How many categories a chart keeps, as the builder offers it; 0 keeps them all.
pub const LIMITS: [(&str, &str); 4] = [("0", "All"), ("5", "Top 5"), ("10", "Top 10"), ("20", "Top 20")];

/// What a chart reads from its dataset and how it draws it; fields name columns by id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewSpec {
    pub view: ViewKind,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "named")]
    pub x: Option<String>,
    /// The measure; none counts the rows.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "named")]
    pub y: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "named")]
    pub series: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "named")]
    pub size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "named")]
    pub color: Option<String>,
    pub aggregate: Aggregate,
    pub bin: DateBin,
    pub sort: SortOrder,
    /// How many categories it keeps; 0 or less keeps them all.
    #[serde(deserialize_with = "whole")]
    pub limit: i64,
    pub stack: bool,
    pub horizontal: bool,
    /// A palette's id, or `default` for the one in the settings.
    pub palette: String,
}

/// A field that is there names a column: a link that says `null` for one is no link of this app's.
fn named<'de, D: Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    String::deserialize(from).map(Some)
}

/// The whole part of a limit, which a link may write as any number.
fn whole<'de, D: Deserializer<'de>>(from: D) -> Result<i64, D::Error> {
    f64::deserialize(from).map(|limit| limit as i64)
}

/// A spec's column fields, as the builder's slots name them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    X,
    Y,
    Series,
    Size,
    Color,
}

impl Field {
    pub const ALL: [Self; 5] = [Self::X, Self::Y, Self::Series, Self::Size, Self::Color];

    pub fn id(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Y => "y",
            Self::Series => "series",
            Self::Size => "size",
            Self::Color => "color",
        }
    }
}

impl ViewSpec {
    /// Bars, summed, by month, in their own order.
    pub fn base() -> Self {
        Self {
            view: ViewKind::Bar,
            x: None,
            y: None,
            series: None,
            size: None,
            color: None,
            aggregate: Aggregate::Sum,
            bin: DateBin::Month,
            sort: SortOrder::Natural,
            limit: 0,
            stack: false,
            horizontal: false,
            palette: "default".to_owned(),
        }
    }

    pub fn field(&self, field: Field) -> Option<&str> {
        match field {
            Field::X => self.x.as_deref(),
            Field::Y => self.y.as_deref(),
            Field::Series => self.series.as_deref(),
            Field::Size => self.size.as_deref(),
            Field::Color => self.color.as_deref(),
        }
    }

    pub fn set_field(&mut self, field: Field, column: Option<String>) {
        let slot = match field {
            Field::X => &mut self.x,
            Field::Y => &mut self.y,
            Field::Series => &mut self.series,
            Field::Size => &mut self.size,
            Field::Color => &mut self.color,
        };
        *slot = column;
    }

    /// Whether one of its fields names this column.
    pub fn reads(&self, column: &str) -> bool {
        Field::ALL.iter().any(|field| self.field(*field) == Some(column))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedChart {
    pub id: String,
    pub name: String,
    pub dataset_id: String,
    pub spec: ViewSpec,
    pub updated_at: i64,
}

impl Row for SavedChart {
    fn id(&self) -> &str {
        &self.id
    }
}

choice! {
    /// How much of a board's width a chart takes.
    Span {
        Third = "third", "Third";
        Half = "half", "Half";
        TwoThirds = "two-thirds", "Two thirds";
        Full = "full", "Full";
    }
}

/// A chart placed on a board, as wide as its span.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardItem {
    pub id: String,
    pub chart_id: String,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Board {
    pub id: String,
    pub name: String,
    pub description: String,
    pub items: Vec<BoardItem>,
    /// Filters over every chart on the board whose dataset has the column, by the column's name.
    pub filters: Vec<Filter>,
    pub updated_at: i64,
}

impl Row for Board {
    fn id(&self) -> &str {
        &self.id
    }
}

choice! {
    NumberStyle {
        Grouped = "grouped", "Grouped";
        Compact = "compact", "Compact";
        Plain = "plain", "Plain";
    }
}

choice! {
    /// Decimals in figures: `Auto` writes up to two.
    Decimals {
        Auto = "auto", "Auto";
        None = "0", "0";
        One = "1", "1";
        Two = "2", "2";
    }
}

impl Decimals {
    pub fn places(self) -> Option<usize> {
        match self {
            Self::Auto => None,
            Self::None => Some(0),
            Self::One => Some(1),
            Self::Two => Some(2),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Preferences {
    /// The palette a chart takes when it names none of its own.
    pub palette: String,
    pub numbers: NumberStyle,
    pub decimals: Decimals,
    /// How a new chart combines its figures at first.
    pub aggregate: Aggregate,
    /// Whether the builder suggests views for the columns picked.
    pub suggestions: bool,
    /// The boards in the order the person dragged them into, by id; none for the order they were
    /// made in.
    pub board_order: Option<Vec<String>>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            palette: "theme".to_owned(),
            numbers: NumberStyle::Grouped,
            decimals: Decimals::Auto,
            aggregate: Aggregate::Sum,
            suggestions: true,
            board_order: None,
        }
    }
}

/// A palette of color tokens; the theme's own order has none.
pub struct Palette {
    pub id: &'static str,
    pub label: &'static str,
    pub tokens: Option<&'static [&'static str]>,
}

pub const PALETTES: [Palette; 4] = [
    Palette {
        id: "theme",
        label: "Theme",
        tokens: None,
    },
    Palette {
        id: "cool",
        label: "Cool",
        tokens: Some(&["kind-teal", "kind-blue", "kind-violet", "kind-jade", "chart-2"]),
    },
    Palette {
        id: "warm",
        label: "Warm",
        tokens: Some(&["kind-pink", "chart-5", "chart-4", "chart-3", "kind-violet"]),
    },
    Palette {
        id: "earth",
        label: "Earth",
        tokens: Some(&["kind-green", "kind-jade", "chart-4", "kind-teal", "chart-3"]),
    },
];

/// The tokens the theme gives series in turn, for a swatch of its palette.
pub const THEME_TOKENS: [&str; 5] = ["chart-2", "chart-3", "chart-4", "kind-teal", "kind-pink"];

/// A palette's tokens: the chart's own, or the settings' where it says `default`; none for the
/// theme's order.
pub fn palette_of(id: &str, prefs: &Preferences) -> Option<&'static [&'static str]> {
    let chosen = if id == "default" { prefs.palette.as_str() } else { id };
    PALETTES.iter().find(|palette| palette.id == chosen)?.tokens
}

/// The boards in the person's order: any made since they last ordered them first, the newest
/// first, then the rest as they placed them.
pub fn order_boards<'a>(boards: &'a [Board], order: Option<&[String]>) -> Vec<&'a Board> {
    let order = order.unwrap_or_default();
    let placed = order
        .iter()
        .filter_map(|id| boards.iter().find(|board| board.id == *id));
    boards
        .iter()
        .filter(|board| !order.contains(&board.id))
        .chain(placed)
        .collect()
}

/// A count with its noun: `1 row`, `12 rows`, the count grouped by thousands.
pub fn counted(count: usize, noun: &str) -> String {
    counted_as(count, noun, &format!("{noun}s"))
}

/// A count with its noun and the noun's own plural: `2 categories`.
pub fn counted_as(count: usize, noun: &str, plural: &str) -> String {
    format!(
        "{} {}",
        locale_number(count as f64),
        if count == 1 { noun } else { plural }
    )
}

/// An id that nothing has yet, counted on from `from`.
pub fn fresh_id(prefix: &str, from: usize, taken: impl Fn(&str) -> bool) -> String {
    let ids = (from..).map(|at| format!("{prefix}-{at}"));
    let mut ids = ids.skip_while(|id| taken(id));
    ids.next().unwrap_or_default()
}
