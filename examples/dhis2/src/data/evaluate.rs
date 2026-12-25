//! Works an expression's tree out, after the web's `evaluate`: what each function gives and how a
//! missing value counts. One evaluation takes a bounded time however the expression is written.

use sokkel_gpui::regex::Regex;

use super::expression::{BinaryOp, ItemKind, NodeId, NodeKind, Tree, UnaryOp};
use crate::js::{civil_from_days, date_utc, iso_day, number_of_text, number_to_string, round};

/// The most bytes a text made by an expression may take.
const LONGEST_TEXT: usize = 50_000;
/// The most bytes of a pattern and of a text matched by it.
const LONGEST_MATCH: usize = 1_000;
/// The most patterns one evaluation compiles.
const MOST_PATTERNS: usize = 50;

/// A value an expression gives or reads.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Number(f64),
    Text(String),
    Bool(bool),
}

impl Value {
    /// Whether this is nothing or the empty text, as a missing value is.
    pub fn is_missing(&self) -> bool {
        matches!(self, Self::Null) || matches!(self, Self::Text(text) if text.is_empty())
    }

    /// The value as a number: false, nothing and a text that is no number as 0.
    pub fn number(&self) -> f64 {
        match self {
            Self::Number(number) => *number,
            Self::Bool(flag) => f64::from(u8::from(*flag)),
            Self::Null => 0.0,
            Self::Text(text) => Some(number_of_text(text)).filter(|read| !read.is_nan()).unwrap_or(0.0),
        }
    }

    pub fn truthy(&self) -> bool {
        match self {
            Self::Bool(flag) => *flag,
            Self::Number(number) => *number != 0.0,
            Self::Text(text) => !text.is_empty() && text != "false",
            Self::Null => false,
        }
    }

    /// The value as `String(value)` writes it, nothing as the empty text.
    pub fn text(&self) -> String {
        match self {
            Self::Null => String::new(),
            Self::Number(number) => number_to_string(*number),
            Self::Text(text) => text.clone(),
            Self::Bool(flag) => flag.to_string(),
        }
    }
}

impl From<Option<f64>> for Value {
    fn from(number: Option<f64>) -> Self {
        number.map_or(Self::Null, Self::Number)
    }
}

/// The functions the example evaluates, with the fewest and the most arguments each takes.
pub const EVALUATED: &[(&str, usize, Option<usize>)] = &[
    ("if", 3, Some(3)),
    ("isNull", 1, Some(1)),
    ("isNotNull", 1, Some(1)),
    ("firstNonNull", 1, None),
    ("greatest", 1, None),
    ("least", 1, None),
    ("log", 1, Some(2)),
    ("log10", 1, Some(1)),
    ("removeZeros", 1, Some(1)),
    (".periodOffset", 1, Some(1)),
    ("d2:hasValue", 1, Some(1)),
    ("d2:daysBetween", 2, Some(2)),
    ("d2:weeksBetween", 2, Some(2)),
    ("d2:monthsBetween", 2, Some(2)),
    ("d2:yearsBetween", 2, Some(2)),
    ("d2:addDays", 2, Some(2)),
    ("d2:ceil", 1, Some(1)),
    ("d2:floor", 1, Some(1)),
    ("d2:round", 1, Some(2)),
    ("d2:concatenate", 1, None),
    ("d2:length", 1, Some(1)),
    ("d2:left", 2, Some(2)),
    ("d2:right", 2, Some(2)),
    ("d2:substring", 3, Some(3)),
    ("d2:modulus", 2, Some(2)),
    ("d2:zing", 1, Some(1)),
    ("d2:oizp", 1, Some(1)),
    ("d2:validatePattern", 2, Some(2)),
];

/// How many arguments a function the example evaluates takes; none for one it does not.
pub fn evaluated(name: &str) -> Option<(usize, Option<usize>)> {
    let found = EVALUATED.iter().find(|(one, _, _)| *one == name)?;
    Some((found.1, found.2))
}

const DAY: f64 = 86_400_000.0;

/// The day written at the start of a text as `YYYY-MM-DD`, in days since 1970 as `Date.UTC` counts
/// them: a month or a day past its end running over, a year below 100 one of the 1900s.
fn date(value: &Value) -> Option<i64> {
    let text = value.text();
    let head = text.get(..10)?;
    let shaped = |(at, byte): (usize, u8)| match at {
        4 | 7 => byte == b'-',
        _ => byte.is_ascii_digit(),
    };
    if !head.bytes().enumerate().all(shaped) {
        return None;
    }
    let part = |from: usize, to: usize| head[from..to].parse::<i64>().ok();
    let year = part(0, 4)?;
    let year = if year < 100 { year + 1900 } else { year };
    Some(date_utc(year, part(5, 7)? - 1, part(8, 10)?))
}

/// The whole months from one day to another, a month part way through not counted either way.
fn months_between(from: i64, to: i64) -> f64 {
    let (from_year, from_month, from_day) = civil_from_days(from);
    let (to_year, to_month, to_day) = civil_from_days(to);
    let months = (to_year - from_year) * 12 + to_month - from_month;
    let cut = match months {
        1.. if to_day < from_day => months - 1,
        ..=-1 if to_day > from_day => months + 1,
        _ => months,
    };
    cut as f64
}

/// `x ** y` as JavaScript gives it: NaN for a NaN power and for one or minus one to an infinite one.
fn power(x: f64, y: f64) -> f64 {
    if y.is_nan() || (x.abs() == 1.0 && y.is_infinite()) {
        f64::NAN
    } else {
        x.powf(y)
    }
}

/// The greater of two numbers as `Math.max` gives it: NaN when either is.
fn greater(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}

/// A text's UTF-16 units from `start` to `end`, as `slice` cuts them: a negative place counted from
/// the end.
fn slice(text: &str, start: f64, end: Option<f64>) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    let len = units.len() as f64;
    let place = |at: f64| {
        let at = if at.is_nan() { 0.0 } else { at.trunc() };
        if at < 0.0 { (len + at).max(0.0) } else { at.min(len) }
    };
    let (from, to) = (place(start) as usize, end.map_or(len, place) as usize);
    String::from_utf16_lossy(units.get(from..to).unwrap_or_default())
}

/// What an evaluation gives: its value, how many data items it read and how many of those had none.
#[derive(Clone, Debug, PartialEq)]
pub struct Evaluated {
    pub value: Value,
    pub items: usize,
    pub missing: usize,
}

/// What an item stands for, the period moved by a number of months where it is written with
/// `.periodOffset`.
pub type Scope<'a> = &'a dyn Fn(ItemKind, &str, f64) -> Value;

struct Run<'a> {
    tree: &'a Tree,
    scope: Scope<'a>,
    /// Set by what the web's evaluator throws at, and by a text or a pattern past its most.
    broke: bool,
    items: usize,
    missing: usize,
    offset: f64,
    patterns: usize,
}

impl Run<'_> {
    /// Nothing, and nothing for the whole expression.
    fn stop(&mut self) -> Value {
        self.broke = true;
        Value::Null
    }

    fn item(&mut self, kind: ItemKind, body: &str) -> Value {
        let value = (self.scope)(kind, body, self.offset);
        if matches!(kind, ItemKind::Hash | ItemKind::R | ItemKind::A) {
            self.items += 1;
            self.missing += usize::from(value.is_missing());
        }
        value
    }

    /// The value of an argument that may not be there.
    fn arg(&mut self, id: Option<&NodeId>) -> Value {
        match id {
            Some(id) => self.run(*id),
            None => self.stop(),
        }
    }

    fn run(&mut self, id: NodeId) -> Value {
        if self.broke {
            return Value::Null;
        }
        let tree = self.tree;
        match &tree.node(id).kind {
            NodeKind::Number(value) => Value::Number(*value),
            NodeKind::Text(value) => Value::Text(value.clone()),
            NodeKind::Boolean(value) => Value::Bool(*value),
            NodeKind::Item { kind, body } => self.item(*kind, body),
            NodeKind::Name(_) => Value::Null,
            NodeKind::Unary { op, arg } => match (op, self.run(*arg)) {
                (UnaryOp::Not, value) => Value::Bool(!value.truthy()),
                (_, Value::Null) => Value::Null,
                (UnaryOp::Minus, value) => Value::Number(-value.number()),
                (UnaryOp::Plus, value) => Value::Number(value.number()),
            },
            NodeKind::Binary { .. } => self.chain(id),
            NodeKind::After { name, target, args, .. } => {
                if name != ".periodOffset" {
                    return self.run(*target);
                }
                let by = self.arg(args.first()).number();
                self.offset += by;
                let value = self.run(*target);
                self.offset -= by;
                value
            }
            NodeKind::Call { name, args, .. } => self.call(name, args),
        }
    }

    /// A chain of operators from its first value on: one may be thousands long.
    fn chain(&mut self, id: NodeId) -> Value {
        let mut waiting = Vec::new();
        let mut at = id;
        while let NodeKind::Binary { op, left, right } = &self.tree.node(at).kind {
            waiting.push((*op, *right));
            at = *left;
        }
        let mut value = self.run(at);
        while let Some((op, right)) = waiting.pop() {
            value = match op {
                BinaryOp::And => Value::Bool(value.truthy() && self.run(right).truthy()),
                BinaryOp::Or => Value::Bool(value.truthy() || self.run(right).truthy()),
                _ => {
                    let right = self.run(right);
                    binary(op, &value, &right)
                }
            };
        }
        value
    }

    fn call(&mut self, name: &str, ids: &[NodeId]) -> Value {
        if name == "if" {
            let holds = self.arg(ids.first()).truthy();
            return self.arg(ids.get(if holds { 1 } else { 2 }));
        }
        if name == "d2:hasValue" {
            let value = match ids.first().map(|id| &self.tree.node(*id).kind) {
                Some(NodeKind::Text(body)) => (self.scope)(ItemKind::Hash, body, self.offset),
                _ => self.arg(ids.first()),
            };
            return Value::Bool(!value.is_missing());
        }
        let args: Vec<Value> = ids.iter().map(|id| self.run(*id)).collect();
        let arg = |at: usize| args.get(at).unwrap_or(&Value::Null);
        let (first, second) = (arg(0), arg(1));
        let present = || args.iter().filter(|one| **one != Value::Null).map(Value::number);
        match name {
            "isNull" => Value::Bool(*first == Value::Null),
            "isNotNull" => Value::Bool(*first != Value::Null),
            "firstNonNull" => args
                .iter()
                .find(|one| **one != Value::Null)
                .cloned()
                .unwrap_or(Value::Null),
            "greatest" => present().reduce(greater).into(),
            "least" => present().reduce(|a, b| -greater(-a, -b)).into(),
            "log" | "log10" if *first == Value::Null => Value::Null,
            "log10" => Value::Number(first.number().log10()),
            "log" if *second == Value::Null => Value::Number(first.number().ln()),
            "log" => Value::Number(first.number().ln() / second.number().ln()),
            "removeZeros" if *first == Value::Null || first.number() == 0.0 => Value::Null,
            "removeZeros" => first.clone(),
            "d2:daysBetween" | "d2:weeksBetween" | "d2:monthsBetween" | "d2:yearsBetween" => {
                let (Some(from), Some(to)) = (date(first), date(second)) else {
                    return Value::Null;
                };
                Value::Number(match name {
                    "d2:daysBetween" => (to - from) as f64,
                    "d2:weeksBetween" => ((to - from) / 7) as f64,
                    "d2:monthsBetween" => months_between(from, to),
                    _ => (months_between(from, to) / 12.0).trunc(),
                })
            }
            "d2:addDays" => {
                let Some(from) = date(first) else {
                    return Value::Null;
                };
                let at = from as f64 * DAY + second.number() * DAY;
                // past the calendar's end is an Invalid Date, which the web cannot write
                if !at.is_finite() || at.abs() > 8.64e15 {
                    return self.stop();
                }
                Value::Text(iso_day((at.trunc() / DAY).floor() as i64))
            }
            "d2:ceil" => Value::Number(first.number().ceil()),
            "d2:floor" => Value::Number(first.number().floor()),
            "d2:round" => {
                let scale = power(10.0, second.number());
                Value::Number(round(first.number() * scale) / scale)
            }
            "d2:concatenate" => {
                let mut whole = String::new();
                for one in &args {
                    whole.push_str(&one.text());
                    if whole.len() > LONGEST_TEXT {
                        return self.stop();
                    }
                }
                Value::Text(whole)
            }
            "d2:length" => Value::Number(first.text().encode_utf16().count() as f64),
            "d2:left" => Value::Text(slice(&first.text(), 0.0, Some(second.number()))),
            "d2:right" if second.number() <= 0.0 => Value::Text(String::new()),
            "d2:right" => Value::Text(slice(&first.text(), -second.number(), None)),
            "d2:substring" => Value::Text(slice(&first.text(), second.number(), Some(arg(2).number()))),
            "d2:modulus" if second.number() == 0.0 => Value::Null,
            "d2:modulus" => Value::Number(first.number() % second.number()),
            "d2:zing" => Value::Number(greater(0.0, first.number())),
            "d2:oizp" => Value::Number(f64::from(u8::from(first.number() >= 0.0))),
            "d2:validatePattern" => {
                let (text, pattern) = (first.text(), second.text());
                self.patterns += 1;
                if self.patterns > MOST_PATTERNS || text.len().max(pattern.len()) > LONGEST_MATCH {
                    return self.stop();
                }
                let whole = Regex::new(&format!("^(?:{pattern})$"), false);
                Value::Bool(whole.and_then(|whole| whole.is_match(&text)).unwrap_or(false))
            }
            _ => Value::Null,
        }
    }
}

fn binary(op: BinaryOp, left: &Value, right: &Value) -> Value {
    let nothing = |one: &Value| *one == Value::Null;
    let (a, b) = (left.number(), right.number());
    match op {
        BinaryOp::Equal | BinaryOp::NotEqual => {
            let both = !nothing(left) && !nothing(right);
            let same = match (left, right) {
                (Value::Number(_), _) | (_, Value::Number(_)) => both && a == b,
                (Value::Bool(_), _) | (_, Value::Bool(_)) => both && left.truthy() == right.truthy(),
                _ => left.text() == right.text(),
            };
            Value::Bool(same == (op == BinaryOp::Equal))
        }
        BinaryOp::Less | BinaryOp::More | BinaryOp::AtMost | BinaryOp::AtLeast => {
            if nothing(left) || nothing(right) {
                return Value::Bool(false);
            }
            let order = match (left, right) {
                (Value::Text(left), Value::Text(right)) => Some(left.encode_utf16().cmp(right.encode_utf16())),
                _ => a.partial_cmp(&b),
            };
            Value::Bool(order.is_some_and(|order| match op {
                BinaryOp::Less => order.is_lt(),
                BinaryOp::More => order.is_gt(),
                BinaryOp::AtMost => order.is_le(),
                _ => order.is_ge(),
            }))
        }
        _ if nothing(left) && nothing(right) => Value::Null,
        BinaryOp::Over | BinaryOp::Modulo if b == 0.0 => Value::Null,
        BinaryOp::Plus => Value::Number(a + b),
        BinaryOp::Minus => Value::Number(a - b),
        BinaryOp::Times => Value::Number(a * b),
        BinaryOp::Over => Value::Number(a / b),
        BinaryOp::Modulo => Value::Number(a % b),
        BinaryOp::Power => Value::Number(power(a, b)),
        BinaryOp::And => Value::Bool(left.truthy() && right.truthy()),
        BinaryOp::Or => Value::Bool(left.truthy() || right.truthy()),
    }
}

/// An expression's value in a scope, with how many data items it read and how many had no value:
/// nothing where the web's evaluator throws, for an argument that is not there or a day past the
/// calendar, which no expression without an error does but for the day.
pub fn evaluate(tree: &Tree, scope: Scope) -> Evaluated {
    let mut run = Run {
        tree,
        scope,
        broke: false,
        items: 0,
        missing: 0,
        offset: 0.0,
        patterns: 0,
    };
    let value = run.run(tree.root());
    let finite = !matches!(value, Value::Number(number) if !number.is_finite());
    Evaluated {
        value: if run.broke || !finite { Value::Null } else { value },
        items: run.items,
        missing: run.missing,
    }
}
