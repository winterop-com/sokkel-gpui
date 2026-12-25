//! An amount and its unit, a calendar's word or a UCUM code in its quotes, with the engine's
//! arithmetic and its rules for what compares with what: a year is no number of seconds.

use super::number::Num;
use super::units::Unit;

#[derive(Clone, Debug)]
pub struct Quantity {
    pub value: Num,
    /// `years`, or `'mm[Hg]'`.
    pub unit: String,
    /// The calendar's word for the unit of a quantity read from a resource.
    pub calendar: Option<&'static str>,
}

const WORDS: [(&str, &str, f64); 8] = [
    ("year", "a", 31_536_000.0),
    ("month", "mo", 2_592_000.0),
    ("week", "wk", 604_800.0),
    ("day", "d", 86_400.0),
    ("hour", "h", 3600.0),
    ("minute", "min", 60.0),
    ("second", "s", 1.0),
    ("millisecond", "ms", 0.001),
];

fn word(unit: &str) -> Option<&'static (&'static str, &'static str, f64)> {
    WORDS
        .iter()
        .find(|word| word.0 == unit || unit.strip_suffix('s') == Some(word.0))
}

/// The seconds in a calendar's word, a year of 365 days and a month of 30.
pub fn calendar_seconds(unit: &str) -> Option<f64> {
    word(unit).map(|word| word.2)
}

/// The months in a year or a month.
pub fn months_of(unit: &str) -> Option<f64> {
    match word(unit)?.0 {
        "year" => Some(12.0),
        "month" => Some(1.0),
        _ => None,
    }
}

/// The word for a duration a date takes: any of the calendar's, or a UCUM code up to a week.
pub fn duration_word(unit: &str) -> Option<&'static str> {
    if let Some(word) = word(unit) {
        return Some(word.0);
    }
    let code = unit.strip_prefix('\'')?.strip_suffix('\'')?;
    WORDS[2..].iter().find(|word| word.1 == code).map(|word| word.0)
}

/// The calendar's word for a UCUM code.
pub fn calendar_word(code: &str) -> Option<&'static str> {
    WORDS.iter().find(|word| word.1 == code).map(|word| word.0)
}

fn unquoted(unit: &str) -> &str {
    let unit = unit.strip_prefix('\'').unwrap_or(unit);
    unit.strip_suffix('\'').unwrap_or(unit)
}

/// A unit's UCUM code.
fn code(unit: &str) -> &str {
    word(unit).map_or(unquoted(unit), |word| word.1)
}

fn above_weeks(unit: &str) -> bool {
    months_of(unit).is_some() || matches!(unit, "mo" | "a" | "'mo'" | "'a'")
}

/// So much of a unit in another, both by their codes.
fn converted(from: &str, value: f64, to: &str) -> Option<f64> {
    Unit::read(from)?.convert(value, &Unit::read(to)?)
}

/// How two quantities whose units are a calendar's word and a UCUM code meet.
enum Mix {
    /// They may be converted.
    Fine,
    /// The two units are the same word.
    Same,
    /// Compared as these two instead.
    As(Box<(Quantity, Quantity)>),
    /// One is a year or a month, and the other seconds.
    Never,
}

impl Quantity {
    pub fn new(value: f64, unit: impl Into<String>) -> Self {
        Self::of(Num::decimal(value), unit)
    }

    pub fn of(value: Num, unit: impl Into<String>) -> Self {
        Self {
            value: Num { raw: false, ..value },
            unit: unit.into(),
            calendar: None,
        }
    }

    fn with(&self, value: f64) -> Self {
        Self::new(value, self.unit.clone())
    }

    /// The same quantity of another amount, still the resource's.
    fn keeping(&self, value: f64) -> Self {
        Self {
            calendar: self.calendar,
            ..self.with(value)
        }
    }

    pub fn map(&self, by: impl FnOnce(f64) -> f64) -> Self {
        self.with(by(self.value.value))
    }

    pub fn negate(&self) -> Self {
        self.keeping(-self.value.value)
    }

    fn mix(&self, other: &Self) -> Mix {
        let words = (calendar_seconds(&self.unit), calendar_seconds(&other.unit));
        if words.0.is_some() == words.1.is_some() || !(above_weeks(&self.unit) || above_weeks(&other.unit)) {
            return Mix::Fine;
        }
        let same = |one: &Self, unit: &str| {
            one.calendar
                .is_some_and(|calendar| duration_word(unit) == Some(calendar))
        };
        if same(self, &other.unit) || same(other, &self.unit) {
            return Mix::Same;
        }
        let by_word = |one: &Self| one.calendar.map(|calendar| Self::of(one.value.clone(), calendar));
        if let Some(own) = by_word(self) {
            return Mix::As(Box::new((own, other.clone())));
        }
        match by_word(other) {
            Some(others) => Mix::As(Box::new((self.clone(), others))),
            None => Mix::Never,
        }
    }

    /// Whether two are as much; none where the units leave it open.
    pub fn equals(&self, other: &Self) -> Option<bool> {
        match self.mix(other) {
            Mix::Same => return Some(self.value.equals(other.value.value)),
            Mix::As(pair) => return pair.0.equals(&pair.1),
            Mix::Never => return None,
            Mix::Fine => {}
        }
        if self.unit == other.unit {
            return Some(self.value.equals(other.value.value));
        }
        if let (Some(own), Some(others)) = (months_of(&self.unit), months_of(&other.unit)) {
            return Some(Num::decimal(self.value.value * own).equals(other.value.value * others));
        }
        let (own, own_code) = self.in_seconds();
        let (others, others_code) = other.in_seconds();
        Some(converted(others_code, others, own_code).is_some_and(|others| Num::decimal(own).equals(others)))
    }

    /// Whether it is as much as a plain number.
    pub fn equals_number(&self, number: f64) -> bool {
        if self.unit == "'1'" {
            return self.value.equals(number);
        }
        let (own, code) = self.in_seconds();
        converted("1", number, code).is_some_and(|number| Num::decimal(own).equals(number))
    }

    /// The amount and its UCUM code, a calendar's word in seconds.
    fn in_seconds(&self) -> (f64, &str) {
        match calendar_seconds(&self.unit) {
            Some(seconds) => (self.value.value * seconds, "s"),
            None => (self.value.value, unquoted(&self.unit)),
        }
    }

    pub fn equivalent(&self, other: &Self) -> bool {
        if self.unit == other.unit {
            return self.value.equivalent(&other.value);
        }
        let (own, others) = (code(&self.unit), code(&other.unit));
        let Some(there) = converted(others, other.value.value, own) else {
            return false;
        };
        if Num::decimal(there).compare(other.value.value) >= 0.0 {
            return self.value.equivalent(&Num::decimal(there));
        }
        converted(own, self.value.value, others).is_some_and(|here| Num::decimal(here).equivalent(&other.value))
    }

    /// Below, at or above nothing as this is less than, as much as or more than another; none
    /// where they do not compare.
    pub fn compare(&self, other: &Self) -> Option<f64> {
        let (own, others) = (self.value.value, other.value.value);
        if self.unit == other.unit {
            return Some(own - others);
        }
        match self.mix(other) {
            Mix::Same => return Some(own - others),
            Mix::As(pair) => return pair.0.compare(&pair.1),
            Mix::Never => return None,
            Mix::Fine => {}
        }
        if let (Some(a), Some(b)) = (calendar_seconds(&self.unit), calendar_seconds(&other.unit)) {
            let (a, b) = months_of(&self.unit).zip(months_of(&other.unit)).unwrap_or((a, b));
            return Some(Num::decimal(own * a).compare(others * b));
        }
        converted(code(&other.unit), others, code(&self.unit)).map(|others| self.value.compare(others))
    }

    pub fn compare_number(&self, number: f64) -> Option<f64> {
        if self.unit == "'1'" {
            return Some(self.value.compare(number));
        }
        converted("1", number, code(&self.unit)).map(|number| self.value.compare(number))
    }

    pub fn comparable(&self, other: &Self) -> bool {
        self.unit == other.unit
            || match self.mix(other) {
                Mix::Same => true,
                Mix::As(pair) => pair.0.comparable(&pair.1),
                Mix::Never => false,
                Mix::Fine => {
                    calendar_seconds(&self.unit)
                        .and(calendar_seconds(&other.unit))
                        .is_some()
                        || converted(code(&other.unit), 1.0, code(&self.unit)).is_some()
                }
            }
    }

    pub fn is_plain(&self) -> bool {
        Unit::read(unquoted(&self.unit)).is_some_and(|unit| unit.is_plain())
    }

    /// This and `sign` times another, in the finer unit of the two.
    pub fn plus(&self, other: &Self, sign: f64) -> Option<Self> {
        let (own, others) = (self.value.value, other.value.value * sign);
        let (a, b) = (calendar_seconds(&self.unit), calendar_seconds(&other.unit));
        let words = months_of(&self.unit).zip(months_of(&other.unit)).or(a.zip(b));
        if let Some((a, b)) = words {
            return Some(if a > b {
                other.with(own * a / b + others)
            } else {
                self.with(own + others * b / a)
            });
        }
        match self.mix(other) {
            Mix::Same => {
                let word = if a.is_some() { &self.unit } else { &other.unit };
                return Some(Self::new(own + others, word.clone()));
            }
            Mix::As(pair) => return pair.0.plus(&pair.1, sign),
            Mix::Never => return None,
            Mix::Fine => {}
        }
        let (own_unit, others_unit) = (Unit::read(code(&self.unit))?, Unit::read(code(&other.unit))?);
        if own_unit.is_special() || others_unit.is_special() {
            return None;
        }
        let sum = own + others_unit.convert(others, &own_unit)?;
        let named = |one: &Self, value: f64| {
            let unit = if calendar_seconds(&one.unit).is_some() {
                one.unit.clone()
            } else {
                format!("'{}'", unquoted(&one.unit))
            };
            Self::new(value, unit)
        };
        Some(if others_unit.magnitude < own_unit.magnitude {
            named(other, sum * own_unit.magnitude / others_unit.magnitude)
        } else {
            named(self, sum)
        })
    }

    /// The amount in base units, and those.
    fn base(&self) -> Option<(f64, String)> {
        let unit = Unit::read(unquoted(&self.unit)).filter(|unit| !unit.is_special())?;
        Some((self.value.value * unit.magnitude, unit.base()))
    }

    pub fn times_number(&self, number: f64) -> Option<Self> {
        if calendar_seconds(&self.unit).is_some() {
            return Some(self.with(self.value.value * number));
        }
        self.base()?;
        Some(self.keeping(self.value.value * number))
    }

    pub fn over_number(&self, number: f64) -> Option<Self> {
        if number == 0.0 {
            return None;
        }
        if calendar_seconds(&self.unit).is_some() {
            return Some(self.with(self.value.value / number));
        }
        self.base()?;
        Some(self.keeping(self.value.value / number))
    }

    pub fn times(&self, other: &Self) -> Option<Self> {
        let plain = |one: &Self| one.base().filter(|base| base.1 == "1").map(|base| base.0);
        if calendar_seconds(&self.unit).is_some() {
            return plain(other).map(|factor| self.with(self.value.value * factor));
        }
        if calendar_seconds(&other.unit).is_some() {
            return plain(self).map(|factor| other.with(factor * other.value.value));
        }
        let (own, others) = (self.base()?, other.base()?);
        if own.1 == "1" {
            return Some(other.keeping(own.0 * other.value.value));
        }
        if others.1 == "1" {
            return Some(self.keeping(self.value.value * others.0));
        }
        Self::derived(&format!("({}).({})", own.1, others.1), own.0 * others.0)
    }

    pub fn over(&self, other: &Self) -> Option<Self> {
        if other.value.equals(0.0) || calendar_seconds(&other.unit).is_some() {
            return None;
        }
        let others = other.base()?;
        if calendar_seconds(&self.unit).is_some() {
            return (others.1 == "1").then(|| self.with(self.value.value / others.0));
        }
        let own = self.base()?;
        if others.1 == "1" {
            return Some(self.keeping(self.value.value / others.0));
        }
        Self::derived(&format!("({})/({})", own.1, others.1), own.0 / others.0)
    }

    fn derived(code: &str, value: f64) -> Option<Self> {
        let unit = Unit::read(code)?;
        Some(Self::new(value * unit.magnitude, format!("'{}'", unit.base())))
    }

    /// The number it is, where its unit counts.
    pub fn to_number(&self) -> Option<Num> {
        if self.unit == "'1'" {
            return Some(self.value.clone());
        }
        let unit = Unit::read(unquoted(&self.unit)).filter(Unit::is_plain)?;
        Some(Num::decimal(self.value.value * unit.magnitude))
    }

    /// The same amount in another unit, named as [`Quantity::unit`] is.
    pub fn to_unit(&self, unit: &str) -> Option<Self> {
        if self.unit == unit {
            return Some(self.clone());
        }
        let from = match self.mix(&Self::new(0.0, unit)) {
            Mix::Never => return None,
            Mix::Fine => self.unit.as_str(),
            Mix::Same | Mix::As(_) => self.calendar?,
        };
        let value = self.value.value;
        if let Some((a, b)) = months_of(from).zip(months_of(unit)) {
            return Some(Self::new(value * a / b, unit));
        }
        let (value, from) = match calendar_seconds(from) {
            Some(seconds) => (value * seconds, "s"),
            None => (value, unquoted(from)),
        };
        let value = match calendar_seconds(unit) {
            Some(seconds) => converted(from, value, "s")? / seconds,
            None => converted(from, value, unquoted(unit))?,
        };
        Some(Self::new(value, unit))
    }

    /// Whether its unit is a calendar's word in quotes, which is no UCUM code.
    pub fn is_quoted_word(&self) -> bool {
        self.unit.len() > 2 && self.unit.starts_with('\'') && calendar_seconds(unquoted(&self.unit)).is_some()
    }

    /// What two equal quantities have the same.
    pub fn key(&self) -> String {
        if let Some(months) = months_of(&self.unit) {
            return format!("months {}", months * self.value.value);
        }
        let (value, code) = self.in_seconds();
        match Unit::read(code) {
            Some(unit) => format!("{} {}", unit.base(), unit.magnitude * value),
            None => self.to_string(),
        }
    }
}

impl std::fmt::Display for Quantity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.value, self.unit)
    }
}
