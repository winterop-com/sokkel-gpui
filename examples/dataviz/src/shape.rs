//! How a chart's figures are read from its dataset, as the web's `shape.ts` reads them: each value
//! read by its column's type, the board's filters applied, dates binned by day, week or month,
//! categories combined, sorted and cut to the limit, and the same figures as a table, a map's
//! regions and one reading with its course and its change on the step before. With the filter
//! fields a dataset offers, a board's filters moved onto one dataset's columns, the view a new
//! chart starts from, the views suggested for the columns picked, and a map's breaks.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use sokkel_gpui::{Filter, FilterField, FilterType, FilterValue, SelectOption, filter_rows};
use sokkel_gpui_charts::data::{Aggregate as Combine, Cell, PivotSpec, Row, aggregate, pivot, quantile};
use tidevann_shared::order::locale_compare;

use crate::js;
use crate::model::{
    Aggregate, Choice, Column, ColumnType, Dataset, DateBin, NumberStyle, Preferences, SortOrder, ViewKind, ViewSpec,
};
use crate::parse::{day_of, number_of};

/// The most names a column's filter lists to tick; more are searched as text.
const MOST_OPTIONS: usize = 60;

/// A cell's text read as its column's type: a number, a day as `YYYY-MM-DD`, text, or none.
pub fn typed(text: &str, kind: ColumnType) -> Cell {
    if js::trim(text).is_empty() {
        return Cell::Null;
    }
    match kind {
        ColumnType::Number => number_of(text).into(),
        ColumnType::Date => day_of(text).map_or(Cell::Null, Cell::Text),
        _ => Cell::Text(text.to_owned()),
    }
}

/// A row's values read by type, each where its column stands.
pub type TypedRow = Vec<Cell>;

/// A dataset with every value read by its type, once for all that is drawn from it.
pub struct Readings {
    pub dataset: Dataset,
    pub rows: Vec<TypedRow>,
    /// What each column is filtered by.
    pub offers: Vec<Offer>,
    pub fields: Rc<Vec<FilterField<TypedRow>>>,
}

impl Readings {
    pub fn of(dataset: &Dataset) -> Self {
        let rows: Vec<TypedRow> = dataset
            .rows
            .iter()
            .map(|row| {
                let cells = dataset.columns.iter().enumerate();
                cells
                    .map(|(at, column)| typed(row.cells.get(at).map_or("", String::as_str), column.kind))
                    .collect()
            })
            .collect();
        let columns = dataset.columns.iter().enumerate();
        let offers: Vec<Offer> = columns
            .map(|(at, column)| Offer::new(column.kind, names_in(&rows, at)))
            .collect();
        let fields = dataset.columns.iter().zip(&offers).enumerate();
        let fields =
            fields.map(|(at, (column, offer))| offer.field(&column.id, &column.name, move |row: &TypedRow| &row[at]));
        Self {
            dataset: dataset.clone(),
            fields: Rc::new(fields.collect()),
            rows,
            offers,
        }
    }

    /// Where the rows stand that pass every filter.
    pub fn passing(&self, filters: &[Filter]) -> Vec<usize> {
        let mut passing = filter_rows(&self.rows, filters, &self.fields).into_iter().peekable();
        let mut passes = |at: &usize| passing.next_if(|row| std::ptr::eq(*row, &self.rows[*at])).is_some();
        (0..self.rows.len()).filter(&mut passes).collect()
    }

    /// Whether these are the values the dataset has now, whatever became of its name.
    pub fn read(&self, dataset: &Dataset) -> bool {
        Rc::ptr_eq(&self.dataset.rows, &dataset.rows) && self.dataset.columns == dataset.columns
    }
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The key a day falls under in a bin: the day, the Monday starting its week, or its month.
pub fn bin_key(day: &str, bin: DateBin) -> String {
    match bin {
        DateBin::Month => day.chars().take(7).collect(),
        DateBin::Day => day.to_owned(),
        DateBin::Week => {
            let days = js::day_number(day).unwrap_or(0);
            js::iso_day(days - (js::weekday(days) + 6) % 7)
        }
    }
}

/// How a bin is written along an axis: `Mar`, or `Mar 3` for a day or the week starting on it,
/// with the year where the data spans several.
pub fn bin_label(key: &str, bin: DateBin, with_year: bool) -> String {
    let parts: Vec<&str> = key.split('-').collect();
    let year = parts.first().copied().unwrap_or("undefined");
    let month = parts.get(1).copied();
    let name = month
        .map(js::number_of_text)
        .filter(|number| number.fract() == 0.0 && (1.0..=12.0).contains(number))
        .map_or_else(
            || month.unwrap_or("undefined").to_owned(),
            |number| MONTHS[number as usize - 1].to_owned(),
        );
    if bin == DateBin::Month {
        return if with_year { format!("{name} {year}") } else { name };
    }
    let day = js::number_to_string(parts.get(2).map_or(f64::NAN, |day| js::number_of_text(day)));
    if with_year {
        format!("{name} {day}, {year}")
    } else {
        format!("{name} {day}")
    }
}

/// The writer of figures the settings make: grouped, compact or plain, with their decimals.
pub fn formatter(prefs: &Preferences) -> impl Fn(f64) -> String + Copy + use<> {
    let (numbers, places) = (prefs.numbers, prefs.decimals.places());
    let compact = numbers == NumberStyle::Compact;
    let most = places.unwrap_or(if compact { 1 } else { 2 });
    move |value| js::intl_number(value, places.unwrap_or(0), most, numbers != NumberStyle::Plain, compact)
}

/// How the measure is named: `Sum of Rainfall`, or `Rows` where rows are counted.
pub fn measure_name(dataset: &Dataset, spec: &ViewSpec) -> String {
    let y = dataset.column(spec.y.as_deref());
    if spec.view == ViewKind::Scatter {
        return y.map_or_else(|| "Rows".to_owned(), |y| y.name.clone());
    }
    match y {
        Some(y) if spec.aggregate != Aggregate::Count => format!("{} of {}", spec.aggregate.label(), y.name),
        _ => "Rows".to_owned(),
    }
}

/// What each view needs to be drawn, said when it is missing.
fn problem_of(dataset: &Dataset, spec: &ViewSpec) -> Option<&'static str> {
    let x = dataset.column(spec.x.as_deref());
    let y = dataset.column(spec.y.as_deref());
    let kind = |column: Option<&Column>| column.map(|one| one.kind);
    match spec.view {
        ViewKind::Scatter => (kind(x) != Some(ColumnType::Number) || kind(y) != Some(ColumnType::Number))
            .then_some("A scatter plots one number against another: pick a number column for each axis."),
        ViewKind::Map => (kind(x) != Some(ColumnType::Region))
            .then_some("A map colors regions: pick a column of region names, typed Region, for Region."),
        ViewKind::Stat => None,
        ViewKind::Heatmap => (x.is_none() || dataset.column(spec.series.as_deref()).is_none())
            .then_some("A heatmap needs a column along it and one down it."),
        _ => x.is_none().then_some("Pick the column the chart runs along."),
    }
}

/// The figures as a table: its column names and its rows, for the table view and a CSV.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub names: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

/// One reading of the measure over every row, with its course over the dates.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stat {
    /// A number, or none; text where the measure's column holds text, as the web's arithmetic
    /// gives it there.
    pub value: Cell,
    pub sparkline: Option<Vec<f64>>,
    pub delta: Option<String>,
}

/// What a view draws, read from its dataset: the chart's rows and fields, the same figures as a
/// table, and a single reading.
#[derive(Clone, Debug)]
pub struct Shaped {
    /// The rows for a chart, keyed by column names, dates binned.
    pub rows: Rc<[Row]>,
    pub x: Option<String>,
    pub y: Option<String>,
    pub series: Option<String>,
    pub value: Option<String>,
    /// The categories in the order picked, after the limit.
    pub order: Option<Vec<String>>,
    pub aggregate: Aggregate,
    pub table: Table,
    /// Each region's figure, for the map.
    pub regions: Vec<(String, Option<f64>)>,
    pub stat: Stat,
    /// How many rows were read, after the filters.
    pub read: usize,
    /// Why the view cannot be drawn from these columns.
    pub problem: Option<&'static str>,
    pub empty: bool,
}

fn blank(problem: Option<&'static str>) -> Shaped {
    Shaped {
        rows: Rc::new([]),
        x: None,
        y: None,
        series: None,
        value: None,
        order: None,
        aggregate: Aggregate::Sum,
        table: Table::default(),
        regions: Vec::new(),
        stat: Stat::default(),
        read: 0,
        problem,
        empty: true,
    }
}

/// A category's own order: dates and numbers ascending, names alphabetically.
pub fn naturally(a: &str, b: &str) -> Ordering {
    locale_compare(a, b, true)
}

/// A comparison as a sort reads a comparator's number: below zero, above it, or alike (NaN too).
fn sign_of(diff: f64) -> Ordering {
    diff.partial_cmp(&0.0).unwrap_or(Ordering::Equal)
}

/// The figures a view draws from its dataset, after the filters, with dates binned, categories
/// sorted and cut to the limit.
pub fn shape(read: &Readings, spec: &ViewSpec, filters: &[Filter]) -> Shaped {
    let dataset = &read.dataset;
    if let Some(problem) = problem_of(dataset, spec) {
        return blank(Some(problem));
    }
    let rows = filter_rows(&read.rows, filters, &read.fields);
    if spec.view == ViewKind::Scatter {
        return points(dataset, spec, &rows);
    }
    let x = dataset.at(spec.x.as_deref());
    let y = dataset
        .at(spec.y.as_deref())
        .filter(|_| spec.aggregate != Aggregate::Count);
    let how = if y.is_none() { Aggregate::Count } else { spec.aggregate };
    let measure = measure_name(dataset, spec);
    let stat = reading_over(dataset, spec, &rows, x, y, how);
    if spec.view == ViewKind::Stat {
        return Shaped {
            table: Table {
                names: vec![measure],
                rows: vec![vec![stat.value.clone()]],
            },
            stat,
            read: rows.len(),
            empty: rows.is_empty(),
            ..blank(None)
        };
    }

    let Some(x) = x else { return blank(None) };
    let series = dataset
        .at(spec.series.as_deref())
        .filter(|_| !matches!(spec.view, ViewKind::Pie | ViewKind::Map));
    let name = |at: usize| dataset.columns[at].name.as_str();
    let (chart_rows, keys) = labeled(dataset, spec, &rows, x, y, series);
    let combine = how.combine();
    let figures: Vec<String> = y.map(|y| name(y).to_owned()).into_iter().collect();
    let totals = pivot(&PivotSpec {
        y: &figures,
        aggregate: &[combine],
        ..PivotSpec::new(&chart_rows, name(x))
    });
    let totals: HashMap<&str, Option<f64>> = totals
        .categories
        .iter()
        .enumerate()
        .map(|(at, name)| {
            (
                name.as_str(),
                totals.series.first().and_then(|series| series.values[at]),
            )
        })
        .collect();
    let mut kept = distinct_labels(&chart_rows, name(x));
    if spec.sort == SortOrder::Natural {
        kept.sort_by(|a, b| {
            let key = |label: &String| keys.get(label).unwrap_or(label).clone();
            naturally(&key(a), &key(b))
        });
    } else {
        let figure = |name: &String| {
            totals
                .get(name.as_str())
                .copied()
                .flatten()
                .unwrap_or(f64::NEG_INFINITY)
        };
        kept.sort_by(|a, b| {
            let order = sign_of(figure(a) - figure(b));
            if spec.sort == SortOrder::Desc {
                order.reverse()
            } else {
                order
            }
        });
    }
    let all = kept.len();
    if spec.limit > 0 {
        kept.truncate(spec.limit as usize);
    }
    let regions = kept
        .iter()
        .map(|name| (name.clone(), totals.get(name.as_str()).copied().flatten()))
        .collect();
    drop(totals);
    let shown: Rc<[Row]> = if kept.len() == all {
        chart_rows.into()
    } else {
        let names: HashSet<&str> = kept.iter().map(String::as_str).collect();
        let kept = |row: &Row| {
            row.get(name(x))
                .and_then(Cell::as_text)
                .is_some_and(|label| names.contains(label))
        };
        chart_rows.into_iter().filter(kept).collect()
    };
    let split = pivot(&PivotSpec {
        y: &figures,
        series: series.map(name),
        aggregate: &[combine],
        order: Some(&kept),
        ..PivotSpec::new(&shown, name(x))
    });
    let mut names = vec![name(x).to_owned()];
    if series.is_none() {
        names.push(measure);
    } else {
        names.extend(split.series.iter().map(|entry| entry.name.clone()));
    }
    let line = |(at, label): (usize, &String)| {
        let figures = split.series.iter().map(|entry| entry.values[at].into());
        [Cell::text(label.clone())].into_iter().chain(figures).collect()
    };
    Shaped {
        x: Some(name(x).to_owned()),
        y: y.map(|y| name(y).to_owned()),
        series: series.map(|series| name(series).to_owned()),
        value: None,
        order: Some(kept),
        aggregate: how,
        table: Table {
            names,
            rows: split.categories.iter().enumerate().map(line).collect(),
        },
        regions,
        stat,
        read: rows.len(),
        problem: None,
        empty: shown.is_empty(),
        rows: shown,
    }
}

/// The labels of a chart's rows along `x`, in the order the rows first give them.
fn distinct_labels(rows: &[Row], x: &str) -> Vec<String> {
    sokkel_gpui_charts::data::distinct(rows, x, None)
}

/// A point for each row that has both its numbers.
fn points(dataset: &Dataset, spec: &ViewSpec, rows: &[&TypedRow]) -> Shaped {
    let at = |id: &Option<String>| dataset.at(id.as_deref());
    let (Some(x), Some(y)) = (at(&spec.x), at(&spec.y)) else {
        return blank(None);
    };
    let (color, size) = (at(&spec.color), at(&spec.size));
    let name = |at: usize| dataset.columns[at].name.clone();
    let chart_rows: Rc<[Row]> = rows
        .iter()
        .filter(|row| !row[x].is_null() && !row[y].is_null())
        .map(|row| {
            let color = color.map(|at| {
                let value = if row[at].is_null() {
                    Cell::text("")
                } else {
                    row[at].clone()
                };
                (name(at), value)
            });
            let size = size.map(|at| (name(at), row[at].clone()));
            let axes = [(name(x), row[x].clone()), (name(y), row[y].clone())];
            Row::of(axes.into_iter().chain(color).chain(size))
        })
        .collect();
    let names: Vec<String> = [Some(x), Some(y), color, size]
        .into_iter()
        .flatten()
        .map(name)
        .collect();
    let line = |row: &Row| {
        let cells = names.iter().map(|name| row.get(name).cloned().unwrap_or(Cell::Null));
        cells.collect()
    };
    Shaped {
        x: Some(name(x)),
        y: Some(name(y)),
        series: color.map(name),
        value: size.map(name),
        table: Table {
            rows: chart_rows.iter().map(line).collect(),
            names: names.clone(),
        },
        read: rows.len(),
        empty: chart_rows.is_empty(),
        rows: chart_rows,
        ..blank(None)
    }
}

/// The measure over every row, and its course over the dates where a date column leads.
fn reading_over(
    dataset: &Dataset,
    spec: &ViewSpec,
    rows: &[&TypedRow],
    x: Option<usize>,
    y: Option<usize>,
    how: Aggregate,
) -> Stat {
    let value = match y {
        None => Cell::Number(rows.len() as f64),
        Some(y) => reading_of(rows.iter().map(|row| &row[y]).filter(|value| !value.is_null()), how),
    };
    let Some(date) = x.filter(|x| dataset.columns[*x].kind == ColumnType::Date) else {
        return Stat {
            value,
            ..Stat::default()
        };
    };
    let mut buckets: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for row in rows {
        let Some(day) = row[date].as_text() else { continue };
        let value = y.map_or(1.0, |y| row[y].as_number().unwrap_or(f64::NAN));
        buckets.entry(bin_key(day, spec.bin)).or_default().push(value);
    }
    let combine = if y.is_none() { Combine::Sum } else { how.combine() };
    let line: Vec<f64> = buckets
        .into_values()
        .map(|mut bucket| {
            bucket.retain(|value| value.is_finite());
            aggregate(&bucket, combine).unwrap_or(0.0)
        })
        .collect();
    let delta = match line.as_slice() {
        [.., before, last] if *before != 0.0 => {
            let change = (last - before) / before.abs() * 100.0;
            let places = usize::from(change != 0.0 && change.abs() < 10.0);
            Some(format!(
                "{}{}% on the {} before",
                if change >= 0.0 { '+' } else { '\u{2212}' },
                js::fixed(change.abs(), places),
                spec.bin.id()
            ))
        }
        _ => None,
    };
    Stat {
        value,
        sparkline: Some(line),
        delta,
    }
}

/// The rows a chart of categories draws, each under its label along the chart, and the key of each
/// label that is sorted by another: a date's bin.
fn labeled(
    dataset: &Dataset,
    spec: &ViewSpec,
    rows: &[&TypedRow],
    x: usize,
    y: Option<usize>,
    series: Option<usize>,
) -> (Vec<Row>, HashMap<String, String>) {
    let dated = dataset.columns[x].kind == ColumnType::Date;
    let name = |at: usize| dataset.columns[at].name.as_str();
    let years: HashSet<&str> = rows
        .iter()
        .map(|row| row[x].as_text().filter(|_| dated).map_or("", |day| &day[..4]))
        .collect();
    // most rows share their day with others, so each day's label is made once
    let mut labels: HashMap<&str, String> = HashMap::new();
    let mut keys: HashMap<String, String> = HashMap::new();
    let mut out = Vec::with_capacity(rows.len());
    for row in rows.iter().filter(|row| !row[x].is_null()) {
        let label = match row[x].as_text().filter(|_| dated) {
            None => row[x].written(),
            Some(day) => labels
                .entry(day)
                .or_insert_with(|| {
                    let key = bin_key(day, spec.bin);
                    let label = bin_label(&key, spec.bin, years.len() > 1);
                    keys.insert(label.clone(), key);
                    label
                })
                .clone(),
        };
        let mut fields = Row::default();
        fields.set(name(x), Cell::Text(label));
        if let Some(y) = y {
            fields.set(name(y), row[y].clone());
        }
        if let Some(series) = series {
            let value = match &row[series] {
                Cell::Null => "(none)".to_owned(),
                value => value.written(),
            };
            fields.set(name(series), Cell::Text(value));
        }
        out.push(fields);
    }
    (out, keys)
}

/// A value as JavaScript's arithmetic reads it: text as the number it writes, NaN where none.
fn to_number(value: &Cell) -> f64 {
    match value {
        Cell::Number(value) => *value,
        Cell::Text(text) => js::number_of_text(text),
        Cell::Null => 0.0,
    }
}

/// Whether `a < b` as JavaScript compares them: texts by their UTF-16 units, the rest as numbers.
fn js_less(a: &Cell, b: &Cell) -> bool {
    match (a, b) {
        (Cell::Text(a), Cell::Text(b)) => a.encode_utf16().lt(b.encode_utf16()),
        _ => to_number(a) < to_number(b),
    }
}

/// The measure's values combined as the web's `aggregate` combines what it is given: numbers as
/// numbers, and texts (a measure whose column holds text) as JavaScript's `+`, `/` and `<` treat
/// them, joined, divided as the number they write, or compared as text.
fn reading_of<'a>(values: impl Iterator<Item = &'a Cell>, how: Aggregate) -> Cell {
    let values: Vec<&Cell> = values.collect();
    if values.iter().all(|value| matches!(value, Cell::Number(_))) {
        let numbers: Vec<f64> = values.iter().filter_map(|value| value.as_number()).collect();
        return aggregate(&numbers, how.combine()).into();
    }
    if values.is_empty() {
        return Cell::Null;
    }
    let sum = || {
        let numbers = values.iter().map_while(|value| value.as_number());
        let (count, sum) = numbers.fold((0, 0.0), |(count, sum), value| (count + 1, sum + value));
        let rest = values[count..].iter().map(|value| value.written());
        Cell::Text([js::number_to_string(sum)].into_iter().chain(rest).collect())
    };
    match how {
        Aggregate::Count => Cell::Number(values.len() as f64),
        Aggregate::Sum => sum(),
        Aggregate::Avg => Cell::Number(to_number(&sum()) / values.len() as f64),
        Aggregate::Min | Aggregate::Max => {
            let (mut low, mut high) = (&Cell::Number(f64::INFINITY), &Cell::Number(f64::NEG_INFINITY));
            for value in values {
                if js_less(value, low) {
                    low = value;
                }
                if js_less(high, value) {
                    high = value;
                }
            }
            if js_less(high, low) {
                Cell::Null
            } else if how == Aggregate::Min {
                low.clone()
            } else {
                high.clone()
            }
        }
    }
}

/// The names given, once each and in their natural order; none where there are too many to tick.
pub fn names_to_tick<'a>(names: impl Iterator<Item = &'a str>) -> Option<Vec<String>> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut kept: Vec<String> = Vec::new();
    for name in names {
        if seen.insert(name) {
            if kept.len() == MOST_OPTIONS {
                return None;
            }
            kept.push(name.to_owned());
        }
    }
    kept.sort_by(|a, b| naturally(a, b));
    Some(kept)
}

/// The names a column holds, in the rows' order, with repeats.
pub fn names_in(rows: &[TypedRow], at: usize) -> impl Iterator<Item = &str> {
    rows.iter().filter_map(move |row| row[at].as_text())
}

/// How a column is filtered: numbers and dates by range, a short list of names as a set to tick, a
/// long one as text.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub kind: FilterType,
    pub names: Vec<String>,
}

impl Offer {
    pub fn new<'a>(kind: ColumnType, names: impl Iterator<Item = &'a str>) -> Self {
        let (kind, names) = match kind {
            ColumnType::Number => (FilterType::Number, None),
            ColumnType::Date => (FilterType::Date, None),
            _ => match names_to_tick(names) {
                Some(names) => (FilterType::Set, Some(names)),
                None => (FilterType::Text, None),
            },
        };
        Self {
            kind,
            names: names.unwrap_or_default(),
        }
    }

    pub fn field<R: 'static>(&self, id: &str, label: &str, cell: impl Fn(&R) -> &Cell + 'static) -> FilterField<R> {
        let kind = self.kind;
        let value = move |row: &R| match (kind, cell(row)) {
            (FilterType::Number, Cell::Number(value)) => FilterValue::Number(*value),
            (FilterType::Date, Cell::Text(day)) => FilterValue::Text(day.clone().into()),
            (FilterType::Text, Cell::Text(text)) => FilterValue::Text(text.clone().into()),
            (FilterType::Text, _) => FilterValue::Text("".into()),
            (FilterType::Set, Cell::Text(text)) => FilterValue::Set(vec![text.clone().into()]),
            (FilterType::Set, _) => FilterValue::Set(Vec::new()),
            _ => FilterValue::None,
        };
        let options = self.names.iter();
        FilterField::new(id.to_owned(), label.to_owned(), kind, value)
            .options(options.map(|name| SelectOption::new(name.clone(), name.clone())))
    }
}

/// A board's filters, which name columns, as filters on one dataset's columns by id; a filter on a
/// column it lacks is left out.
pub fn filters_for(dataset: &Dataset, filters: &[Filter]) -> Vec<Filter> {
    let own = |filter: &Filter| {
        let wanted = filter.field.to_lowercase();
        let column = dataset.columns.iter().find(|one| one.name.to_lowercase() == wanted)?;
        Some(Filter {
            field: column.id.clone().into(),
            ..filter.clone()
        })
    };
    filters.iter().filter_map(own).collect()
}

/// A view's starting point for a dataset: a line over its dates, a map of its regions, bars of its
/// names, or its rows as a table.
pub fn starting_spec(dataset: &Dataset, prefs: &Preferences) -> ViewSpec {
    let of = |kind: ColumnType| dataset.first_of(kind);
    let number = of(ColumnType::Number);
    let base = ViewSpec {
        view: ViewKind::Table,
        aggregate: if number.is_none() {
            Aggregate::Count
        } else {
            prefs.aggregate
        },
        y: number.map(|one| one.id.clone()),
        ..ViewSpec::base()
    };
    if let Some(date) = of(ColumnType::Date) {
        return ViewSpec {
            view: ViewKind::Line,
            x: Some(date.id.clone()),
            ..base
        };
    }
    if let Some(region) = of(ColumnType::Region) {
        return ViewSpec {
            view: ViewKind::Map,
            x: Some(region.id.clone()),
            ..base
        };
    }
    if let Some(text) = of(ColumnType::Text) {
        return ViewSpec {
            view: ViewKind::Bar,
            x: Some(text.id.clone()),
            sort: SortOrder::Desc,
            limit: 10,
            ..base
        };
    }
    ViewSpec {
        x: dataset.columns.first().map(|one| one.id.clone()),
        ..base
    }
}

/// A view suggested for the columns picked, with what it shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub title: &'static str,
    pub reason: String,
    pub spec: ViewSpec,
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Up to four views that suit the columns picked now, none the view already shown.
pub fn suggest(dataset: &Dataset, spec: &ViewSpec) -> Vec<Suggestion> {
    let x = dataset.column(spec.x.as_deref());
    let y = dataset.column(spec.y.as_deref());
    let series = dataset.column(spec.series.as_deref());
    let of = |kinds: &[ColumnType]| -> Vec<&Column> {
        dataset
            .columns
            .iter()
            .filter(|column| kinds.contains(&column.kind))
            .collect()
    };
    let numbers = of(&[ColumnType::Number]);
    let dates = of(&[ColumnType::Date]);
    let regions = of(&[ColumnType::Region]);
    let texts = of(&[ColumnType::Text, ColumnType::Region]);
    let measure = y.filter(|y| y.kind == ColumnType::Number && spec.aggregate != Aggregate::Count);
    let what = measure.map_or_else(|| "rows".to_owned(), |measure| measure.name.to_lowercase());
    let mut out: Vec<Suggestion> = Vec::new();
    let mut add = |view: ViewKind, title: &'static str, reason: String, patch: &dyn Fn(&mut ViewSpec)| {
        if view == spec.view || out.iter().any(|one| one.spec.view == view) {
            return;
        }
        let mut next = spec.clone();
        patch(&mut next);
        next.view = view;
        out.push(Suggestion {
            title,
            reason,
            spec: next,
        });
    };
    // whether few enough share the whole for slices to be told apart
    let few = || {
        let mut names = HashSet::new();
        let at = dataset.at(spec.x.as_deref());
        dataset.rows.iter().all(|row| {
            names.insert(at.and_then(|at| row.cells.get(at)));
            names.len() <= 8
        })
    };
    let bin = spec.bin.id();
    if x.is_some_and(|x| x.kind == ColumnType::Date) {
        add(
            ViewKind::Line,
            "Line",
            format!("{} over {bin}s", capital(&what)),
            &|_| {},
        );
        let stacked = series.is_some();
        add(
            ViewKind::Area,
            "Area",
            match series {
                None => format!("The {what} filled under its line"),
                Some(series) => format!("{} stacked by {}", capital(&what), series.name.to_lowercase()),
            },
            &|next| next.stack = stacked,
        );
        add(ViewKind::Bar, "Bars", format!("A bar for each {bin}"), &|_| {});
        let other = texts
            .iter()
            .copied()
            .find(|column| Some(&column.id) != series.map(|one| &one.id))
            .or(series);
        if let Some(other) = other {
            let id = other.id.clone();
            add(
                ViewKind::Heatmap,
                "Heatmap",
                format!("{}s against {}", capital(bin), other.name.to_lowercase()),
                &|next| next.series = Some(id.clone()),
            );
        }
    }
    if x.is_some_and(|x| x.kind == ColumnType::Region) {
        add(
            ViewKind::Map,
            "Map",
            format!("{} shaded by region", capital(&what)),
            &|_| {},
        );
    }
    if let Some(x) = x.filter(|x| matches!(x.kind, ColumnType::Text | ColumnType::Region)) {
        add(
            ViewKind::Bar,
            "Bars",
            format!("{} by {}, largest first", capital(&what), x.name.to_lowercase()),
            &|next| next.sort = SortOrder::Desc,
        );
        if series.is_none() && few() {
            add(
                ViewKind::Pie,
                "Pie",
                format!("Each {}’s share", x.name.to_lowercase()),
                &|_| {},
            );
        }
        if let Some(across) = texts.iter().copied().find(|column| column.id != x.id) {
            let id = series.map_or_else(|| across.id.clone(), |series| series.id.clone());
            add(
                ViewKind::Heatmap,
                "Heatmap",
                format!("{} against {}", x.name, across.name.to_lowercase()),
                &|next| next.series = Some(id.clone()),
            );
        }
    }
    if let Some(region) = regions
        .first()
        .filter(|_| x.is_none_or(|x| x.kind != ColumnType::Region))
    {
        let id = region.id.clone();
        add(
            ViewKind::Map,
            "Map",
            format!("{} by {}", capital(&what), region.name.to_lowercase()),
            &|next| next.x = Some(id.clone()),
        );
    }
    if numbers.len() >= 2 {
        let (first, second) = match (x, y) {
            (Some(x), Some(y)) if x.kind == ColumnType::Number && y.kind == ColumnType::Number && x.id != y.id => {
                (x, y)
            }
            _ => (numbers[0], numbers[1]),
        };
        let (first_id, second_id) = (first.id.clone(), second.id.clone());
        let color = texts.first().map(|one| one.id.clone());
        add(
            ViewKind::Scatter,
            "Scatter",
            format!("{} against {}", first.name, second.name.to_lowercase()),
            &|next| {
                next.x = Some(first_id.clone());
                next.y = Some(second_id.clone());
                next.color = color.clone();
            },
        );
    }
    if measure.is_some() || spec.aggregate == Aggregate::Count {
        let along = dates.first().map(|one| one.id.clone()).or_else(|| spec.x.clone());
        add(ViewKind::Stat, "Figure", format!("The {what} as one figure"), &|next| {
            next.x = along.clone()
        });
    }
    add(ViewKind::Table, "Table", "The same figures as rows".to_owned(), &|_| {});
    out.truncate(4);
    out
}

/// A figure rounded to two significant digits, so a scale's breaks read as round numbers: 2,474 is
/// 2,500.
fn roundly(value: f64) -> f64 {
    if value == 0.0 {
        return 0.0;
    }
    let step = 10f64.powi(value.abs().log10().floor() as i32 - 1);
    js::round(value / step) * step
}

/// Quantile breaks for a map's scale: four round steps through the figures, each once.
pub fn breaks_of(values: &[f64]) -> Vec<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    let mut out: Vec<f64> = Vec::new();
    for at in [0.2, 0.4, 0.6, 0.8] {
        if let Some(value) = quantile(&sorted, at) {
            let round = roundly(value);
            if !out.iter().any(|one| *one == round || (one.is_nan() && round.is_nan())) {
                out.push(round);
            }
        }
    }
    out
}
