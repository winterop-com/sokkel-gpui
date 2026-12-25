//! What is the same and what comes first: `=` and `~` over values, elements and whole lists, the
//! lists without their doubles, and the order `<` and `sort()` go by.

use std::collections::HashSet;

use serde_json::Value;

use super::eval::{Engine, Out, list, none};
use super::number::Num;
use super::value::{Item, List, Val, list_json, plain_key};

/// Past so many items without a primitive among them, the engine goes by their texts.
const FEW: usize = 6;

/// `opts.fuzzy` of a text: its case and the kind of its spaces make no difference.
fn loose(text: &str) -> String {
    text.to_uppercase()
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect()
}

fn json_same(engine: &Engine, a: &Value, b: &Value, fuzzy: bool) -> Out<bool> {
    engine.charge(1)?;
    Ok(match (a, b) {
        (Value::Object(a), Value::Object(b)) => {
            if a.len() != b.len() {
                return Ok(false);
            }
            for (key, value) in a {
                let Some(other) = b.get(key) else {
                    return Ok(false);
                };
                if !json_same(engine, value, other, fuzzy)? {
                    return Ok(false);
                }
            }
            true
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return Ok(false);
            }
            for (value, other) in a.iter().zip(b) {
                if !json_same(engine, value, other, fuzzy)? {
                    return Ok(false);
                }
            }
            true
        }
        (Value::Array(list), Value::Object(fields)) | (Value::Object(fields), Value::Array(list)) => {
            list.is_empty() && fields.is_empty()
        }
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN));
            if fuzzy {
                Num::raw(a).equivalent(&Num::raw(b))
            } else {
                Num::raw(a).equals(b)
            }
        }
        (Value::String(a), Value::String(b)) => a == b || fuzzy && loose(a) == loose(b),
        _ => a == b,
    })
}

/// Whether two values are the same; none where they leave it open.
fn values_same(engine: &Engine, a: &Val, b: &Val, fuzzy: bool) -> Out<Option<bool>> {
    Ok(Some(match (a, b) {
        (Val::Str(a), Val::Str(b)) => {
            engine.charge(a.len().min(b.len()) / 64)?;
            a == b || fuzzy && loose(a) == loose(b)
        }
        (Val::Num(a), Val::Num(b)) => {
            if fuzzy {
                a.equivalent(b)
            } else {
                a.equals(b.value)
            }
        }
        (Val::Num(number), Val::Long(long)) | (Val::Long(long), Val::Num(number)) => {
            if fuzzy {
                !number.raw && number.equivalent(&Num::decimal(*long as f64))
            } else {
                number.equals(*long as f64)
            }
        }
        (Val::Quantity(a), Val::Quantity(b)) => {
            if fuzzy {
                a.equivalent(b)
            } else {
                return Ok(a.equals(b));
            }
        }
        (Val::Num(number), Val::Quantity(quantity)) if !number.raw && !fuzzy => {
            return Ok(super::quantity::Quantity::of(number.clone(), "'1'").equals(quantity));
        }
        (Val::Num(number), Val::Quantity(quantity)) | (Val::Quantity(quantity), Val::Num(number)) => {
            !fuzzy && quantity.equals_number(number.value)
        }
        (Val::Quantity(quantity), Val::Long(number)) | (Val::Long(number), Val::Quantity(quantity)) => {
            !fuzzy && quantity.equals_number(*number as f64)
        }
        (Val::Moment(a), Val::Moment(b)) => {
            if fuzzy {
                a.equivalent(b, engine.zone)
            } else {
                return a.equals(b, engine.zone);
            }
        }
        // a decimal cannot tell whether it is a date
        (Val::Num(number), Val::Moment(_)) if !number.raw && !fuzzy => return Ok(None),
        (Val::Json(a), Val::Json(b)) => std::ptr::eq(*a, *b) || json_same(engine, a, b, fuzzy)?,
        (Val::Bool(a), Val::Bool(b)) => a == b,
        (Val::Long(a), Val::Long(b)) => a == b,
        (Val::Null, Val::Null) => true,
        (Val::Type(a), Val::Type(b)) => a.namespace == b.namespace && a.name == b.name && a.targets == b.targets,
        _ => false,
    }))
}

/// Whether two items are the same, what stands beside an element's value included.
fn items_same(engine: &Engine, a: &Item, b: &Item, fuzzy: bool) -> Out<Option<bool>> {
    engine.charge(1)?;
    let same = values_same(engine, &a.converted()?, &b.converted()?, fuzzy)?;
    let (Item::Node(a), Item::Node(b)) = (a, b) else {
        return Ok(same);
    };
    if fuzzy || same != Some(true) {
        return Ok(same);
    }
    let nothing = Value::Null;
    let beside = json_same(engine, a.under.unwrap_or(&nothing), b.under.unwrap_or(&nothing), false)?;
    if !beside {
        return Ok(Some(false));
    }
    // quantities are compared by their amounts, and then by what else an element has
    if let (Val::Json(a), Val::Json(b)) = (&a.data, &b.data) {
        for name in ["id", "extension"] {
            let (a, b) = (a.get(name), b.get(name));
            let same = match (a, b) {
                (Some(a), Some(b)) => json_same(engine, a, b, false)?,
                (a, b) => a.is_none() && b.is_none(),
            };
            if !same {
                return Ok(Some(false));
            }
        }
    }
    Ok(Some(true))
}

/// Whether two lists are the same, item by item; none only where each is one item that leaves it
/// open.
pub fn equal_lists(engine: &Engine, a: &[Item], b: &[Item], fuzzy: bool) -> Out<Option<bool>> {
    if a.len() != b.len() {
        return Ok(Some(false));
    }
    if let ([a], [b]) = (a, b) {
        return items_same(engine, a, b, fuzzy);
    }
    for (a, b) in a.iter().zip(b).rev() {
        if items_same(engine, a, b, fuzzy)? != Some(true) {
            return Ok(Some(false));
        }
    }
    Ok(Some(true))
}

fn json_key(value: &Value, out: &mut String) {
    match value {
        Value::Object(fields) => {
            let mut names: Vec<&String> = fields.keys().collect();
            names.sort();
            out.push('{');
            for name in names {
                out.push_str(&crate::json::quote(name));
                out.push(':');
                json_key(&fields[name], out);
                out.push(',');
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for item in items {
                json_key(item, out);
                out.push(',');
            }
            out.push(']');
        }
        Value::Number(number) => out.push_str(&plain_key(number.as_f64().unwrap_or(f64::NAN))),
        Value::String(text) => out.push_str(&crate::json::quote(text)),
        other => out.push_str(&other.to_string()),
    }
}

/// The text the engine goes by where a list is long.
fn key(engine: &Engine, item: &Item) -> Out<String> {
    let mut out = String::new();
    match item.converted()? {
        Val::Json(value) => json_key(value, &mut out),
        Val::Num(number) if number.raw => out = plain_key(number.value),
        Val::Quantity(quantity) => out = format!("_!{}", quantity.key()),
        value @ (Val::Null | Val::Bool(_)) => out = value.to_string(),
        value => out = crate::json::quote(&value.to_string()),
    }
    engine.charge(1 + out.len() / 16)?;
    Ok(out)
}

/// Whether two lists of so many items are compared by their texts.
fn by_key(a: &[Item], b: &[Item]) -> bool {
    a.len() + b.len() > FEW && !a.iter().chain(b).any(Item::is_primitive)
}

pub fn keys(engine: &Engine, items: &[Item]) -> Out<HashSet<String>> {
    items.iter().map(|item| key(engine, item)).collect()
}

pub fn has(engine: &Engine, items: &[Item], item: &Item) -> Out<bool> {
    for one in items {
        if items_same(engine, one, item, false)? == Some(true) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// What a list that grows holds, to leave out what it has already.
#[derive(Default)]
pub struct Seen<'a> {
    pub items: Vec<Item<'a>>,
    keys: HashSet<String>,
    primitive: bool,
}

impl<'a> Seen<'a> {
    /// Adds the items it does not have, and gives those.
    pub fn add(&mut self, engine: &Engine<'a, '_>, items: &[Item<'a>]) -> Out<Vec<Item<'a>>> {
        self.primitive |= items.iter().any(Item::is_primitive);
        let by_key = !self.primitive && items.len() + self.items.len() > FEW;
        let mut new = Vec::new();
        for item in items {
            let is_new = if by_key {
                self.keys.insert(key(engine, item)?)
            } else {
                !has(engine, &self.items, item)?
            };
            if is_new {
                new.push(item.clone());
                self.items.push(item.clone());
            }
        }
        Ok(new)
    }
}

/// A list without its doubles.
pub fn distinct<'a>(engine: &Engine<'a, '_>, items: Vec<Item<'a>>) -> Out<Vec<Item<'a>>> {
    let mut seen = Seen::default();
    seen.add(engine, &items)?;
    Ok(seen.items)
}

/// The items of one list that are in another, or that are not.
pub fn shared<'a>(engine: &Engine<'a, '_>, a: &[Item<'a>], b: &[Item<'a>], wanted: bool) -> Out<Vec<Item<'a>>> {
    let hashed = by_key(a, b).then(|| keys(engine, b)).transpose()?;
    let mut out = Vec::new();
    for item in a {
        let found = match &hashed {
            Some(keys) => keys.contains(&key(engine, item)?),
            None => has(engine, b, item)?,
        };
        if found == wanted {
            out.push(item.clone());
        }
    }
    Ok(out)
}

/// Whether each item of one list is in another, elements by their bare values.
pub fn is_subset<'a>(engine: &Engine<'a, '_>, a: &[Item<'a>], b: &[Item<'a>]) -> Out<bool> {
    if a.len() > b.len() {
        return Ok(false);
    }
    if by_key(a, b) {
        return Ok(shared(engine, a, b, false)?.is_empty());
    }
    let bare = |items: &[Item<'a>]| -> Vec<Item<'a>> { items.iter().map(|item| item.data().clone().into()).collect() };
    shared_bare(engine, &bare(a), &bare(b))
}

fn shared_bare(engine: &Engine, a: &[Item], b: &[Item]) -> Out<bool> {
    for item in a {
        if !has(engine, b, item)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// `in` and `contains`: whether a list has the one item of another.
pub fn contains<'a>(engine: &Engine<'a, '_>, all: &List<'a>, one: &List<'a>, op: &str) -> Out<List<'a>> {
    if one.is_empty() {
        return Ok(none());
    }
    if all.is_empty() {
        return Ok(list(Val::Bool(false)));
    }
    if one.len() > 1 {
        // the engine shows the right side of either
        let shown = if op == "in" { all } else { one };
        return Err(format!(
            "Expected singleton on right side of {op}, got {}",
            list_json(shown)
        ));
    }
    Ok(list(Val::Bool(has(engine, all, &one[0])?)))
}

/// Below, at or above nothing as a value comes before, with or after another; none where they do
/// not compare.
fn compare(engine: &Engine, a: &Val, b: &Val) -> Out<Option<f64>> {
    let sign = |order: Option<std::cmp::Ordering>| order.map(|order| f64::from(order as i8));
    Ok(match (a, b) {
        (Val::Moment(a), Val::Moment(b)) => a.compare(b, engine.zone)?,
        (Val::Moment(moment), _) => return Err(moment.not_comparable().to_owned()),
        // a plain number is held against the date, and a decimal against nothing
        (Val::Num(number), Val::Moment(moment)) if number.raw => return Err(moment.not_comparable().to_owned()),
        (Val::Long(_), Val::Moment(moment)) => return Err(moment.not_comparable().to_owned()),
        (Val::Quantity(a), Val::Quantity(b)) => a.compare(b),
        (Val::Quantity(quantity), Val::Num(number)) => quantity.compare_number(number.value),
        (Val::Num(number), Val::Quantity(quantity)) if !number.raw => {
            super::quantity::Quantity::of(number.clone(), "'1'").compare(quantity)
        }
        (Val::Num(number), Val::Quantity(quantity)) => quantity.compare_number(number.value).map(|order| -order),
        (Val::Num(a), Val::Num(b)) if a.raw && b.raw => sign(a.value.partial_cmp(&b.value)),
        (Val::Num(a), Val::Num(b)) => Some(a.compare(b.value)),
        (Val::Num(number), Val::Long(long)) => Some(number.compare(*long as f64)),
        (Val::Long(long), Val::Num(number)) => Some(-number.compare(*long as f64)),
        (Val::Long(a), Val::Long(b)) => sign(Some(a.cmp(b))),
        (Val::Str(a), Val::Str(b)) => {
            engine.charge(a.len().min(b.len()) / 64)?;
            sign(Some(a.encode_utf16().cmp(b.encode_utf16())))
        }
        (Val::Bool(a), Val::Bool(b)) => sign(Some(a.cmp(b))),
        // JavaScript holds two objects against each other as the same words
        (Val::Json(_), Val::Json(_)) => Some(0.0),
        _ => None,
    })
}

/// Two values that an order can be asked of, or why there is none between them.
fn comparable(a: &Val, b: &Val) -> Out<()> {
    let (left, right) = (a.class(), b.class());
    let numbers = matches!((left, right), ("Number", "FP_Type") | ("FP_Type", "Number"));
    if left == right || numbers || a.is_null() || b.is_null() {
        return Ok(());
    }
    Err(format!(
        "InequalityExpression: Type of \"{a}\" ({left}) did not match type of \"{b}\" ({right})"
    ))
}

pub fn only_one(items: &[Item]) -> Out<()> {
    if items.len() == 1 {
        return Ok(());
    }
    Err(format!(
        "Singleton was expected: Was expecting only one element but got {}",
        list_json(items)
    ))
}

/// `<`, `>`, `<=` and `>=` of two lists of one item.
pub fn order<'a>(engine: &Engine<'a, '_>, op: &str, a: &[Item<'a>], b: &[Item<'a>]) -> Out<List<'a>> {
    only_one(a)?;
    only_one(b)?;
    let (a, b) = (a[0].converted()?, b[0].converted()?);
    comparable(&a, &b)?;
    if a.is_null() || b.is_null() {
        return Ok(none());
    }
    Ok(match compare(engine, &a, &b)? {
        None => none(),
        Some(order) => list(Val::Bool(match op {
            "<" => order < 0.0,
            ">" => order > 0.0,
            "<=" => order <= 0.0,
            _ => order >= 0.0,
        })),
    })
}

/// How `sort()` orders two keys, nothing before anything.
pub fn sort_order(engine: &Engine, a: Option<&Item>, b: Option<&Item>) -> Out<f64> {
    engine.charge(1)?;
    let (a, b) = match (a, b) {
        (None, None) => return Ok(0.0),
        (None, _) => return Ok(-1.0),
        (_, None) => return Ok(1.0),
        (Some(a), Some(b)) => (a.converted()?, b.converted()?),
    };
    comparable(&a, &b)?;
    if a.type_of() == "object" && !a.is_engine() || b.type_of() == "object" && !b.is_engine() {
        return Err("Cannot sort by non-primitive type: Object".to_owned());
    }
    compare(engine, &a, &b)?.ok_or_else(|| "Cannot sort incomparable values".to_owned())
}
