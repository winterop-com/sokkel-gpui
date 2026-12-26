//! The data of a filter on a list, the match of the rows, and the words for a filter (after sokkel-ui's `lib/filters`).

use std::cmp::Ordering;
use std::rc::Rc;

use gpui::{App, SharedString};

use crate::dates::short_day;
use crate::numbers::number;
use crate::{Day, Icon, SelectOption, locale, phrase, word};

/// The type of a field's values. It sets the operators and the editor of the field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterType {
    Text,
    Set,
    Number,
    Date,
}

/// The comparison of a filter. To save an operator, use its [`FilterOperator::key`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FilterOperator {
    Is,
    IsNot,
    Contains,
    OneOf,
    NoneOf,
    Between,
    AtLeast,
    AtMost,
    After,
    Before,
}

impl FilterOperator {
    /// Its name in saved filters and in the catalog: `atMost`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Is => "is",
            Self::IsNot => "isNot",
            Self::Contains => "contains",
            Self::OneOf => "oneOf",
            Self::NoneOf => "noneOf",
            Self::Between => "between",
            Self::AtLeast => "atLeast",
            Self::AtMost => "atMost",
            Self::After => "after",
            Self::Before => "before",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        use FilterOperator::*;
        let all = [
            Is, IsNot, Contains, OneOf, NoneOf, Between, AtLeast, AtMost, After, Before,
        ];
        all.into_iter().find(|operator| operator.key() == key)
    }

    pub(super) fn say(self, cx: &App) -> SharedString {
        word(cx, &format!("filterBar.operators.{}", self.key()))
    }
}

impl FilterType {
    /// The operators of the type. A new filter starts with the first one.
    pub fn operators(self) -> &'static [FilterOperator] {
        use FilterOperator::*;
        match self {
            Self::Text => &[Contains, Is, IsNot],
            Self::Set => &[OneOf, NoneOf],
            Self::Number => &[Between, AtLeast, AtMost],
            Self::Date => &[Between, After, Before],
        }
    }
}

/// One filter: its field, its operator, and its values as text. A number is in plain decimals, and a day is
/// `YYYY-MM-DD`. `Between` has two ends, and an empty one is open.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Filter {
    pub field: SharedString,
    pub operator: FilterOperator,
    pub values: Vec<SharedString>,
}

impl Filter {
    pub fn new(
        field: impl Into<SharedString>,
        operator: FilterOperator,
        values: impl IntoIterator<Item = impl Into<SharedString>>,
    ) -> Self {
        Self {
            field: field.into(),
            operator,
            values: values.into_iter().map(Into::into).collect(),
        }
    }

    /// One of its values, trimmed; empty where it has none.
    pub(super) fn value(&self, at: usize) -> &str {
        self.values.get(at).map_or("", |value| value.trim())
    }

    /// Whether the filter has sufficient data to work: a value, one end of a range, or a chosen value.
    pub fn complete(&self) -> bool {
        match self.operator {
            FilterOperator::OneOf | FilterOperator::NoneOf => self.values.iter().any(|value| !value.is_empty()),
            FilterOperator::Between => !self.value(0).is_empty() || !self.value(1).is_empty(),
            _ => !self.value(0).is_empty(),
        }
    }

    /// The filter with another operator. It keeps the values that are still correct for the operator.
    pub fn with_operator(&self, operator: FilterOperator) -> Self {
        let range = |one: FilterOperator| one == FilterOperator::Between;
        let values = match (range(self.operator), range(operator)) {
            (false, true) => vec![self.values.first().cloned().unwrap_or_default(), "".into()],
            (true, false) => {
                let kept = self.values.iter().find(|value| !value.trim().is_empty());
                kept.cloned().into_iter().collect()
            }
            _ => self.values.clone(),
        };
        Self {
            field: self.field.clone(),
            operator,
            values,
        }
    }
}

/// The value of a field in a row, for the match.
#[derive(Clone, Debug, PartialEq)]
pub enum FilterValue {
    Text(SharedString),
    Number(f64),
    Day(Day),
    Set(Vec<SharedString>),
    None,
}

fn folded(text: &str) -> String {
    text.trim().to_lowercase()
}

/// A number or a day of a row beside one of a filter's; `None` where either cannot be read.
fn compared(value: &FilterValue, with: &str, kind: FilterType) -> Option<Ordering> {
    if kind == FilterType::Date {
        let own = match value {
            FilterValue::Day(day) => *day,
            FilterValue::Text(text) => Day::parse(text.get(..10)?)?,
            _ => return None,
        };
        return Some(own.cmp(&Day::parse(with)?));
    }
    let own = match value {
        FilterValue::Number(number) => *number,
        FilterValue::Text(text) => text.trim().parse().ok()?,
        _ => return None,
    };
    own.partial_cmp(&with.parse().ok()?)
}

/// Whether the value of a row passes one filter. The match depends on the type:
///
/// - For text, case has no effect.
/// - A set matches any of the chosen values.
/// - A number or a day matches a range with its two ends included. `After` and `Before` do not include the day itself.
///
/// Every value passes a filter that is not complete.
pub fn matches_filter(value: &FilterValue, filter: &Filter, kind: FilterType) -> bool {
    use FilterOperator::*;
    if !filter.complete() {
        return true;
    }
    if matches!(kind, FilterType::Text | FilterType::Set) {
        let texts: Vec<String> = match value {
            FilterValue::Text(text) => vec![folded(text)],
            FilterValue::Day(day) => vec![day.to_string()],
            FilterValue::Number(number) => vec![number.to_string()],
            FilterValue::Set(values) => values.iter().map(|value| folded(value)).collect(),
            FilterValue::None => Vec::new(),
        };
        let given = filter.values.iter().filter(|value| !value.is_empty());
        let wanted: Vec<String> = given.map(|value| folded(value)).collect();
        let first = wanted.first().cloned().unwrap_or_default();
        return match filter.operator {
            Is => texts.contains(&first),
            IsNot => !texts.contains(&first),
            Contains => texts.iter().any(|text| text.contains(&first)),
            OneOf => texts.iter().any(|text| wanted.contains(text)),
            NoneOf => !texts.iter().any(|text| wanted.contains(text)),
            _ => true,
        };
    }
    // a value that no range can read fails them all
    let readable = match (kind, value) {
        (FilterType::Number, FilterValue::Number(number)) => number.is_finite(),
        (FilterType::Number, FilterValue::Text(text)) => text.trim().parse::<f64>().is_ok(),
        (FilterType::Date, FilterValue::Day(_)) => true,
        (FilterType::Date, FilterValue::Text(text)) => text.get(..10).and_then(Day::parse).is_some(),
        _ => false,
    };
    let passes = |at: usize, keep: fn(Ordering) -> bool| {
        // an end that cannot be read yet is an open one
        compared(value, filter.value(at), kind).is_none_or(keep)
    };
    readable
        && match filter.operator {
            Between => passes(0, Ordering::is_ge) && passes(1, Ordering::is_le),
            AtLeast => passes(0, Ordering::is_ge),
            AtMost => passes(0, Ordering::is_le),
            After => passes(0, Ordering::is_gt),
            Before => passes(0, Ordering::is_lt),
            Is => passes(0, Ordering::is_eq),
            IsNot => passes(0, Ordering::is_ne),
            _ => true,
        }
}

type Said = Rc<dyn Fn(&str) -> SharedString>;

/// One field for the filters of a list: its name, its type, and the function that gets its value from a row.
pub struct FilterField<R> {
    pub(super) id: SharedString,
    pub(super) label: SharedString,
    pub(super) kind: FilterType,
    pub(super) options: Vec<SelectOption>,
    operators: Vec<FilterOperator>,
    pub(super) icon: Option<Icon>,
    pub(super) unit: Option<SharedString>,
    format: Option<Said>,
    value: Rc<dyn Fn(&R) -> FilterValue>,
}

impl<R> FilterField<R> {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        kind: FilterType,
        value: impl Fn(&R) -> FilterValue + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind,
            options: Vec::new(),
            operators: Vec::new(),
            icon: None,
            unit: None,
            format: None,
            value: Rc::new(value),
        }
    }

    /// The values of a set.
    pub fn options(mut self, options: impl IntoIterator<Item = impl Into<SelectOption>>) -> Self {
        self.options = options.into_iter().map(Into::into).collect();
        self
    }

    /// The operators in place of those of the type. A new filter starts with the first one.
    pub fn operators(mut self, operators: impl IntoIterator<Item = FilterOperator>) -> Self {
        self.operators = operators.into_iter().collect();
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The unit of a number, on the chip and at the end of its field: `s`, `rows`.
    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    /// The text on the chip for one of the values.
    pub fn format(mut self, format: impl Fn(&str) -> SharedString + 'static) -> Self {
        self.format = Some(Rc::new(format));
        self
    }

    pub(super) fn offered(&self) -> &[FilterOperator] {
        if self.operators.is_empty() {
            self.kind.operators()
        } else {
            &self.operators
        }
    }
}

/// The rows that pass every filter, in their order. A filter on a field that is not in `fields` has no effect.
pub fn filter_rows<'r, R>(rows: &'r [R], filters: &[Filter], fields: &[FilterField<R>]) -> Vec<&'r R> {
    let rules: Vec<(&Filter, &FilterField<R>)> = filters
        .iter()
        .filter(|filter| filter.complete())
        .filter_map(|filter| Some((filter, fields.iter().find(|field| field.id == filter.field)?)))
        .collect();
    let passes = |row: &&R| {
        let mut rules = rules.iter();
        rules.all(|(filter, field)| matches_filter(&(field.value)(row), filter, field.kind))
    };
    rows.iter().filter(passes).collect()
}

/// Whether two lists of filters have the same effect: the same complete filters, in any order.
pub fn same_filters(a: &[Filter], b: &[Filter]) -> bool {
    let keys = |filters: &[Filter]| {
        let mut keys: Vec<_> = filters
            .iter()
            .filter(|filter| filter.complete())
            .map(|filter| {
                let mut values: Vec<String> = filter.values.iter().map(|value| value.trim().to_owned()).collect();
                if matches!(filter.operator, FilterOperator::OneOf | FilterOperator::NoneOf) {
                    values.retain(|value| !value.is_empty());
                    values.sort();
                }
                (filter.field.clone(), filter.operator.key(), values)
            })
            .collect();
        keys.sort();
        keys
    };
    keys(a) == keys(b)
}

/// The labels of the chosen options, the first and how many more past two; `None` with nothing
/// chosen.
pub(super) fn said_options(labels: &[SharedString], more: &str, cx: &App) -> Option<SharedString> {
    match labels {
        [] => None,
        [one] => Some(one.clone()),
        [one, two] => Some(format!("{one}, {two}").into()),
        [first, rest @ ..] => {
            let more = phrase(cx, more, &[("count", rest.len().into())]);
            Some(format!("{first} {more}").into())
        }
    }
}

fn said_number(value: &str, unit: Option<&SharedString>, cx: &App) -> SharedString {
    let said = value.trim().parse::<f64>().ok().filter(|number| number.is_finite());
    let said = said.map_or_else(|| value.to_owned(), |said| number(said, cx));
    match unit {
        Some(unit) => format!("{said} {unit}").into(),
        None => said.into(),
    }
}

/// How a complete filter is said on its chip: its operator, unless its value says that too, and
/// its value.
pub(super) fn said_filter<R>(
    filter: &Filter,
    field: &FilterField<R>,
    cx: &App,
) -> (Option<SharedString>, SharedString) {
    use FilterOperator::*;
    let one = |value: &str| match (&field.format, field.kind) {
        (Some(format), _) => format(value),
        (_, FilterType::Date) => {
            Day::parse(value).map_or_else(|| value.to_owned().into(), |day| short_day(day, locale(cx)).into())
        }
        (_, FilterType::Number) => said_number(value, field.unit.as_ref(), cx),
        _ => value.to_owned().into(),
    };
    match filter.operator {
        OneOf | NoneOf => {
            let labels: Vec<SharedString> = if field.options.is_empty() {
                filter
                    .values
                    .iter()
                    .filter(|value| !value.is_empty())
                    .cloned()
                    .collect()
            } else {
                let options = field.options.iter();
                let chosen = options.filter(|option| filter.values.contains(&option.value));
                chosen.map(|option| option.label.clone()).collect()
            };
            let operator = match (filter.operator, labels.len()) {
                (OneOf, 1) => Is,
                (NoneOf, 1) => IsNot,
                (operator, _) => operator,
            };
            let said = said_options(&labels, "filterBar.more", cx).unwrap_or_default();
            (Some(operator.say(cx)), said)
        }
        Between => {
            let date = field.kind == FilterType::Date;
            match (filter.value(0), filter.value(1)) {
                (from, "") if date => (Some(word(cx, "filterBar.since")), one(from)),
                (from, "") => (Some(AtLeast.say(cx)), one(from)),
                ("", to) if date => (Some(word(cx, "filterBar.until")), one(to)),
                ("", to) => (Some(AtMost.say(cx)), one(to)),
                (from, to) => {
                    // a range of numbers says its unit once, at its end
                    let start = match field.kind {
                        FilterType::Number if field.format.is_none() => said_number(from, None, cx),
                        _ => one(from),
                    };
                    let ends = [("from", start.into()), ("to", one(to).into())];
                    (None, phrase(cx, "filterBar.range", &ends))
                }
            }
        }
        operator => (Some(operator.say(cx)), one(filter.value(0))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &'static str) -> FilterValue {
        FilterValue::Text(text.into())
    }

    fn passes(value: FilterValue, operator: FilterOperator, values: &[&'static str], kind: FilterType) -> bool {
        matches_filter(&value, &Filter::new("f", operator, values.iter().copied()), kind)
    }

    #[test]
    fn a_filter_is_kept_by_its_operators_key() {
        let after = Filter::new("started", FilterOperator::NoneOf, ["queued", "running"]);
        let kept = serde_json::to_value(&after).expect("a filter is written");
        let written = serde_json::json!({
            "field": "started", "operator": after.operator.key(), "values": ["queued", "running"],
        });
        assert_eq!(kept, written);
        assert_eq!(serde_json::from_value::<Filter>(kept).ok(), Some(after));
    }

    #[test]
    fn text_and_sets_match_without_case() {
        use FilterOperator::*;
        assert!(passes(text("Failed"), OneOf, &["failed"], FilterType::Set));
        assert!(!passes(text("paid"), OneOf, &["failed"], FilterType::Set));
        assert!(passes(text("Nightly export"), Contains, &["NIGHT"], FilterType::Text));
        assert!(!passes(text("ada"), IsNot, &["Ada"], FilterType::Text));
        let several = FilterValue::Set(vec!["harbor".into(), "juniper".into()]);
        assert!(!passes(several, NoneOf, &["juniper"], FilterType::Set));
    }

    #[test]
    fn a_range_counts_its_ends_and_a_bound_on_days_does_not() {
        use FilterOperator::*;
        assert!(passes(
            FilterValue::Number(1500.0),
            AtLeast,
            &["1500"],
            FilterType::Number
        ));
        assert!(!passes(FilterValue::Number(9.0), AtLeast, &["10"], FilterType::Number));
        let first = FilterValue::Day(Day::from_ymd(2026, 11, 1));
        assert!(passes(first.clone(), Between, &["2026-11-01", ""], FilterType::Date));
        assert!(!passes(first.clone(), After, &["2026-11-01"], FilterType::Date));
        assert!(passes(first, Before, &["2026-11-02"], FilterType::Date));
        assert!(
            !passes(FilterValue::None, AtMost, &["10"], FilterType::Number),
            "nothing to compare"
        );
        assert!(
            passes(FilterValue::Number(1.0), AtLeast, &["1e"], FilterType::Number),
            "still typed"
        );
        assert!(
            passes(FilterValue::Number(1.0), AtLeast, &[], FilterType::Number),
            "says nothing yet"
        );
    }

    #[test]
    fn another_operator_keeps_what_fits() {
        use FilterOperator::*;
        let least = Filter::new("rows", AtLeast, ["60"]);
        let range = least.with_operator(Between);
        assert_eq!(range.values, ["60", ""]);
        let open = Filter::new("rows", Between, ["", "90"]);
        assert_eq!(open.with_operator(AtMost).values, ["90"]);
        assert_eq!(
            Filter::new("s", OneOf, ["a", "b"]).with_operator(NoneOf).values,
            ["a", "b"]
        );
    }

    #[test]
    fn filters_are_the_same_in_any_order() {
        use FilterOperator::*;
        let open = Filter::new("rows", AtLeast, Vec::<SharedString>::new());
        let (a, b) = (Filter::new("s", OneOf, ["x", "y"]), Filter::new("s", OneOf, ["y", "x"]));
        assert!(same_filters(std::slice::from_ref(&a), &[b, open]));
        assert!(!same_filters(&[a], &[]));
    }

    #[test]
    fn an_operator_is_kept_by_its_name() {
        for kind in [FilterType::Text, FilterType::Set, FilterType::Number, FilterType::Date] {
            for operator in kind.operators() {
                assert_eq!(FilterOperator::from_key(operator.key()), Some(*operator));
            }
        }
    }
}
