//! What the simulated server keeps and works out, after the web's `data/backend.ts`: the indicators
//! and the validation rules the demo starts with, and an expression run for an organization unit
//! and a month.

use serde::{Deserialize, Serialize};

use super::evaluate::{Value, evaluate};
use super::expression::{ItemKind, Tree};
use super::metadata::{age_combo, constant, constants, data_set, days_in, de, shift_period, uid};
use super::program::ProgramRule;
use super::values::{data_value, reports};
use crate::js::trim;
use tidevann_shared::backend::Row;

/// The server the workbench talks to, by its name and address.
pub const SERVER: (&str, &str) = ("tidevann-metadata", "https://metadata.example.org");
/// The one signed in.
pub const ME: &str = "ada";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum IndicatorType {
    #[serde(rename = "percent")]
    Percent,
    #[serde(rename = "perThousand")]
    PerThousand,
    #[serde(rename = "number")]
    Number,
}

pub const INDICATOR_TYPES: [IndicatorType; 3] = [
    IndicatorType::Percent,
    IndicatorType::PerThousand,
    IndicatorType::Number,
];

impl IndicatorType {
    pub fn key(self) -> &'static str {
        match self {
            IndicatorType::Percent => "percent",
            IndicatorType::PerThousand => "perThousand",
            IndicatorType::Number => "number",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            IndicatorType::Percent => "Percent",
            IndicatorType::PerThousand => "Per thousand",
            IndicatorType::Number => "Number",
        }
    }

    pub fn factor(self) -> f64 {
        match self {
            IndicatorType::Percent => 100.0,
            IndicatorType::PerThousand => 1000.0,
            IndicatorType::Number => 1.0,
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            IndicatorType::Percent => "%",
            IndicatorType::PerThousand => "\u{2030}",
            IndicatorType::Number => "",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Indicator {
    pub id: String,
    pub code: String,
    pub name: String,
    pub description: String,
    #[serde(rename = "type")]
    pub kind: IndicatorType,
    pub numerator: String,
    pub denominator: String,
}

fn indicator(
    code: &str,
    name: &str,
    kind: IndicatorType,
    numerator: String,
    denominator: String,
    description: &str,
) -> Indicator {
    Indicator {
        id: uid(&format!("ind:{code}")),
        code: code.to_owned(),
        name: name.to_owned(),
        description: description.to_owned(),
        kind,
        numerator,
        denominator,
    }
}

/// The indicators the demo starts with.
pub fn indicator_seed() -> Vec<Indicator> {
    let de = de();
    let under5 = &age_combo().combos[0].id;
    let target = &constants()[0].id;
    vec![
        indicator(
            "IND_VACC_COVERAGE",
            "Vaccination coverage",
            IndicatorType::Percent,
            format!("#{{{}}}", de.vaccinated.id),
            format!("#{{{}}}", de.due.id),
            "Children given their last dose, of those it fell due for.",
        ),
        indicator(
            "IND_VACC_TARGET",
            "Coverage against target",
            IndicatorType::Percent,
            format!(
                "/* coverage in percent */\n#{{{}}} / #{{{}}} * 100",
                de.vaccinated.id, de.due.id
            ),
            format!("C{{{target}}}"),
            "Vaccination coverage as a share of the target the constant holds.",
        ),
        indicator(
            "IND_UNDER5_SHARE",
            "Under-five share of visits",
            IndicatorType::Percent,
            format!("#{{{}.{under5}}}", de.visits.id),
            format!("#{{{}}}", de.visits.id),
            "Outpatient visits by children under five, of all visits.",
        ),
        indicator(
            "IND_REFERRAL_RATE",
            "Referrals per 1,000 visits",
            IndicatorType::PerThousand,
            format!("#{{{}}}", de.referrals.id),
            format!("#{{{}.*}}", de.visits.id),
            "People sent on to another site, per thousand visits.",
        ),
        indicator(
            "IND_VISITS_PER_DAY",
            "Visits per day",
            IndicatorType::Number,
            format!("#{{{}}}", de.visits.id),
            "[days]".to_owned(),
            "Outpatient visits over the days in the month.",
        ),
        indicator(
            "IND_WATER_PASS",
            "Water samples passing",
            IndicatorType::Percent,
            format!("#{{{}}} - #{{{}}}", de.samples_taken.id, de.samples_failed.id),
            format!("greatest(#{{{}}}, 1)", de.samples_taken.id),
            "Samples that passed the test, of those taken.",
        ),
        indicator(
            "IND_STOCK_CHANGE",
            "Stock change on last month",
            IndicatorType::Number,
            format!("#{{{0}}}\n  - #{{{0}}}.periodOffset(-1)", de.stock_on_hand.id),
            "1".to_owned(),
            "Kits on hand at the end of the month, against the end of the month before.",
        ),
        indicator(
            "IND_REPORTING",
            "Reporting rate",
            IndicatorType::Number,
            format!("R{{{}.REPORTING_RATE}}", data_set().id),
            "1".to_owned(),
            "Sites that sent the monthly report, in percent of those that should.",
        ),
        indicator(
            "IND_REFERRALS_NONZERO",
            "Referrals, months with any",
            IndicatorType::Number,
            format!("removeZeros(#{{{}}})", de.referrals.id),
            "1".to_owned(),
            "Referrals out, leaving out months with none so they count as missing.",
        ),
    ]
}

/// What an item stands for in a unit and a month, `offset` months away.
pub fn value_of(kind: ItemKind, raw: &str, unit: &str, period: &str, offset: f64) -> Value {
    let at = if offset == 0.0 {
        period.to_owned()
    } else {
        shift_period(period, offset)
    };
    let body = trim(raw);
    let mut parts = body.split('.');
    let first = parts.next().unwrap_or_default();
    let second = parts.next();
    match kind {
        ItemKind::Hash => {
            let combo = second.filter(|one| *one != "*");
            data_value(first, combo, unit, &at).into()
        }
        ItemKind::C => constant(body).map(|one| one.value).into(),
        ItemKind::Days => Value::Number(days_in(&at)),
        ItemKind::R => {
            let (actual, expected) = reports(unit, &at);
            if expected == 0 {
                return Value::Null;
            }
            Value::Number(match second {
                Some("ACTUAL_REPORTS") => actual as f64,
                Some("EXPECTED_REPORTS") => expected as f64,
                _ => (actual as f64 / expected as f64) * 100.0,
            })
        }
        _ => Value::Null,
    }
}

/// An aggregate expression's value for a unit and a month, and the items it read and found missing.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Aggregate {
    pub value: Option<f64>,
    pub items: usize,
    pub missing: usize,
}

/// An aggregate expression's value for a unit and a month: none when every item it reads is missing.
pub fn aggregate(tree: &Tree, unit: &str, period: &str) -> Aggregate {
    let scope = |kind: ItemKind, body: &str, offset: f64| value_of(kind, body, unit, period, offset);
    let result = evaluate(tree, &scope);
    let value = match result.value {
        Value::Number(number) => Some(number),
        Value::Bool(flag) => Some(f64::from(u8::from(flag))),
        _ => None,
    };
    Aggregate {
        value: if result.items > 0 && result.missing == result.items {
            None
        } else {
            value
        },
        items: result.items,
        missing: result.missing,
    }
}

/// An indicator's parts and value for a unit and a month.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct IndicatorValue {
    pub numerator: Option<f64>,
    pub denominator: Option<f64>,
    pub value: Option<f64>,
}

/// An indicator's parts and value for a unit and a month: the numerator over the denominator, times
/// its type's factor.
pub fn indicator_value(
    numerator: &Tree,
    denominator: &Tree,
    kind: IndicatorType,
    unit: &str,
    period: &str,
) -> IndicatorValue {
    let top = aggregate(numerator, unit, period).value;
    let bottom = aggregate(denominator, unit, period).value;
    let value = match (top, bottom) {
        (Some(top), Some(bottom)) if bottom != 0.0 => Some((top / bottom) * kind.factor()),
        _ => None,
    };
    IndicatorValue {
        numerator: top,
        denominator: bottom,
        value,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operator {
    EqualTo,
    NotEqualTo,
    GreaterThan,
    GreaterThanOrEqualTo,
    LessThan,
    LessThanOrEqualTo,
    CompulsoryPair,
    ExclusivePair,
}

pub const OPERATORS: [Operator; 8] = [
    Operator::EqualTo,
    Operator::NotEqualTo,
    Operator::GreaterThan,
    Operator::GreaterThanOrEqualTo,
    Operator::LessThan,
    Operator::LessThanOrEqualTo,
    Operator::CompulsoryPair,
    Operator::ExclusivePair,
];

impl Operator {
    pub fn key(self) -> &'static str {
        match self {
            Operator::EqualTo => "equal_to",
            Operator::NotEqualTo => "not_equal_to",
            Operator::GreaterThan => "greater_than",
            Operator::GreaterThanOrEqualTo => "greater_than_or_equal_to",
            Operator::LessThan => "less_than",
            Operator::LessThanOrEqualTo => "less_than_or_equal_to",
            Operator::CompulsoryPair => "compulsory_pair",
            Operator::ExclusivePair => "exclusive_pair",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Operator::EqualTo => "Equal to",
            Operator::NotEqualTo => "Not equal to",
            Operator::GreaterThan => "Greater than",
            Operator::GreaterThanOrEqualTo => "Greater than or equal to",
            Operator::LessThan => "Less than",
            Operator::LessThanOrEqualTo => "Less than or equal to",
            Operator::CompulsoryPair => "Compulsory pair",
            Operator::ExclusivePair => "Exclusive pair",
        }
    }

    pub fn sign(self) -> &'static str {
        match self {
            Operator::EqualTo => "==",
            Operator::NotEqualTo => "!=",
            Operator::GreaterThan => ">",
            Operator::GreaterThanOrEqualTo => ">=",
            Operator::LessThan => "<",
            Operator::LessThanOrEqualTo => "<=",
            Operator::CompulsoryPair => "both or neither",
            Operator::ExclusivePair => "not both",
        }
    }

    fn pair(self) -> bool {
        matches!(self, Operator::CompulsoryPair | Operator::ExclusivePair)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MissingValueStrategy {
    SkipIfAnyValueMissing,
    SkipIfAllValuesMissing,
    NeverSkip,
}

pub const STRATEGIES: [MissingValueStrategy; 3] = [
    MissingValueStrategy::SkipIfAnyValueMissing,
    MissingValueStrategy::SkipIfAllValuesMissing,
    MissingValueStrategy::NeverSkip,
];

impl MissingValueStrategy {
    pub fn key(self) -> &'static str {
        match self {
            MissingValueStrategy::SkipIfAnyValueMissing => "SKIP_IF_ANY_VALUE_MISSING",
            MissingValueStrategy::SkipIfAllValuesMissing => "SKIP_IF_ALL_VALUES_MISSING",
            MissingValueStrategy::NeverSkip => "NEVER_SKIP",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MissingValueStrategy::SkipIfAnyValueMissing => "Skip if any value is missing",
            MissingValueStrategy::SkipIfAllValuesMissing => "Skip if all values are missing",
            MissingValueStrategy::NeverSkip => "Never skip",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            MissingValueStrategy::SkipIfAnyValueMissing => "The side counts only when every item it reads has a value.",
            MissingValueStrategy::SkipIfAllValuesMissing => {
                "A missing item counts as zero, unless every one is missing."
            }
            MissingValueStrategy::NeverSkip => "A missing item counts as zero, and so does a side with none.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Importance {
    High,
    Medium,
    Low,
}

impl Importance {
    pub fn key(self) -> &'static str {
        match self {
            Importance::High => "high",
            Importance::Medium => "medium",
            Importance::Low => "low",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationRule {
    pub id: String,
    pub code: String,
    pub name: String,
    pub instruction: String,
    pub importance: Importance,
    pub left: String,
    pub operator: Operator,
    pub right: String,
    pub left_strategy: MissingValueStrategy,
    pub right_strategy: MissingValueStrategy,
}

fn rule(
    code: &str,
    name: &str,
    importance: Importance,
    left: String,
    operator: Operator,
    right: String,
    instruction: &str,
) -> ValidationRule {
    ValidationRule {
        id: uid(&format!("vr:{code}")),
        code: code.to_owned(),
        name: name.to_owned(),
        instruction: instruction.to_owned(),
        importance,
        left,
        operator,
        right,
        left_strategy: MissingValueStrategy::SkipIfAnyValueMissing,
        right_strategy: MissingValueStrategy::SkipIfAnyValueMissing,
    }
}

/// The validation rules the demo starts with.
pub fn rules_seed() -> Vec<ValidationRule> {
    let de = de();
    vec![
        rule(
            "VR_VACCINATED_DUE",
            "Vaccinated within due",
            Importance::High,
            format!("#{{{}}}", de.vaccinated.id),
            Operator::LessThanOrEqualTo,
            format!("#{{{}}}", de.due.id),
            "No more children can be vaccinated than were due.",
        ),
        rule(
            "VR_SAMPLES",
            "Failed samples within taken",
            Importance::Medium,
            format!("#{{{}}}", de.samples_failed.id),
            Operator::LessThanOrEqualTo,
            format!("#{{{}}}", de.samples_taken.id),
            "A sample can only fail if it was taken.",
        ),
        rule(
            "VR_STOCK",
            "Stock used within stock held",
            Importance::High,
            format!("#{{{}}}", de.stock_used.id),
            Operator::LessThanOrEqualTo,
            format!(
                "#{{{}}}.periodOffset(-1)\n  + #{{{}}}",
                de.stock_on_hand.id, de.stock_received.id
            ),
            "Kits used cannot be more than those left last month and those received.",
        ),
        rule(
            "VR_REFERRALS",
            "Referrals within visits",
            Importance::Low,
            format!("#{{{}}}", de.referrals.id),
            Operator::LessThanOrEqualTo,
            format!("#{{{}}} * 0.1", de.visits.id),
            "More than one visit in ten referred on is worth a second look.",
        ),
    ]
}

/// A side's value under its missing value strategy, none when the strategy skips it.
fn side(tree: &Tree, strategy: MissingValueStrategy, unit: &str, period: &str) -> Option<f64> {
    let result = aggregate(tree, unit, period);
    let skipped = match strategy {
        MissingValueStrategy::SkipIfAnyValueMissing => result.missing > 0,
        MissingValueStrategy::SkipIfAllValuesMissing => result.items > 0 && result.missing == result.items,
        MissingValueStrategy::NeverSkip => return Some(result.value.unwrap_or(0.0)),
    };
    result.value.filter(|_| !skipped)
}

/// Whether a rule holds for two sides.
fn holds(operator: Operator, left: Option<f64>, right: Option<f64>) -> bool {
    match operator {
        Operator::CompulsoryPair => return left.is_none() == right.is_none(),
        Operator::ExclusivePair => return left.is_none() || right.is_none(),
        _ => {}
    }
    let a = left.unwrap_or(0.0);
    let b = right.unwrap_or(0.0);
    match operator {
        Operator::EqualTo => (a - b).abs() < 1e-9,
        Operator::NotEqualTo => (a - b).abs() >= 1e-9,
        Operator::GreaterThan => a > b,
        Operator::GreaterThanOrEqualTo => a >= b,
        Operator::LessThan => a < b,
        _ => a <= b,
    }
}

/// A site and month a rule does not hold for, with its two sides.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Violation {
    pub unit: String,
    pub period: String,
    pub left: Option<f64>,
    pub right: Option<f64>,
}

/// A rule's run: the pairs it does not hold for, and how many it was tried on and skipped.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RuleOutcome {
    pub violations: Vec<Violation>,
    pub tried: usize,
    pub skipped: usize,
}

/// A rule run for each unit and month given.
pub fn run_rule(rule: &ValidationRule, left: &Tree, right: &Tree, units: &[&str], periods: &[String]) -> RuleOutcome {
    let mut out = RuleOutcome {
        violations: Vec::new(),
        tried: 0,
        skipped: 0,
    };
    for unit in units {
        for period in periods {
            let a = side(left, rule.left_strategy, unit, period);
            let b = side(right, rule.right_strategy, unit, period);
            if !rule.operator.pair() && (a.is_none() || b.is_none()) {
                out.skipped += 1;
                continue;
            }
            out.tried += 1;
            if !holds(rule.operator, a, b) {
                out.violations.push(Violation {
                    unit: (*unit).to_owned(),
                    period: period.clone(),
                    left: a,
                    right: b,
                });
            }
        }
    }
    out
}

impl Row for Indicator {
    fn id(&self) -> &str {
        &self.id
    }
}

impl Row for ValidationRule {
    fn id(&self) -> &str {
        &self.id
    }
}

impl Row for ProgramRule {
    fn id(&self) -> &str {
        &self.id
    }
}
