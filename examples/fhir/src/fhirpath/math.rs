//! Arithmetic, logic and the functions over numbers, with JavaScript's readings of what is no
//! number: `1 + '5'` is 6, as in the web's engine.

use super::eval::{Engine, Out, Scope, list, none, not_single};
use super::functions::{Params, Shape};
use super::moment::Moment;
use super::number::Num;
use super::quantity::Quantity;
use super::value::{Item, List, TypeInfo, Val, list_json};
use crate::json::stringify;

pub fn too_large() -> String {
    "The number is too large.".to_owned()
}

/// The one value of a list as an argument or an operand takes it; nothing for an empty list.
pub fn single<'a>(items: &[Item<'a>], shape: Shape) -> Out<Val<'a>> {
    let name = match shape {
        Shape::Text => "String",
        Shape::Whole => "Integer",
        Shape::Number => "Number",
        _ => "Boolean",
    };
    let value = match items {
        [] => return Ok(Val::Null),
        [item] => item.data(),
        _ => return Err(not_single(items, &format!("singleton of type {name}"))),
    };
    let found = match (shape, value) {
        (_, Val::Null) => return Ok(Val::Null),
        (Shape::Flag, Val::Bool(_)) => Some(value.clone()),
        (Shape::Flag, _) => Some(Val::Bool(true)),
        (Shape::Text, Val::Str(_)) => Some(value.clone()),
        (Shape::Whole | Shape::Number, Val::Quantity(quantity)) => quantity.to_number().map(Val::Num),
        (Shape::Whole | Shape::Number, Val::Num(_)) => Some(value.clone()),
        (Shape::Number, Val::Long(_)) => Some(value.clone()),
        _ => None,
    };
    found
        .filter(|value| !matches!((shape, value), (Shape::Whole, Val::Num(number)) if !number.is_integer()))
        .ok_or_else(|| format!("Expected {}, but got: {}", name.to_lowercase(), list_json(items)))
}

/// An operator between two values already held to what it takes.
pub fn singles<'a>(op: &str, a: &Val<'a>, b: &Val<'a>) -> Out<List<'a>> {
    let flag = |value: &Val| match value {
        Val::Bool(flag) => Some(*flag),
        _ => None,
    };
    let (p, q) = (flag(a), flag(b));
    let known = match op {
        "&" => {
            let text = |value: &Val| match value {
                Val::Null => String::new(),
                value => value.to_string(),
            };
            return Ok(list(Val::text(joined(&[&text(a), &text(b)])?)));
        }
        "div" | "mod" => return divided(op, a, b),
        "and" => match (p, q) {
            (Some(false), _) | (_, Some(false)) => Some(false),
            (Some(true), Some(true)) => Some(true),
            _ => None,
        },
        "or" => match (p, q) {
            (Some(true), _) | (_, Some(true)) => Some(true),
            (Some(false), Some(false)) => Some(false),
            _ => None,
        },
        "xor" => p.zip(q).map(|(p, q)| p != q),
        _ => match (p, q) {
            (Some(false), _) | (_, Some(true)) => Some(true),
            (Some(true), Some(false)) => Some(false),
            _ => None,
        },
    };
    Ok(known.map_or_else(none, |known| list(Val::Bool(known))))
}

/// Texts one after another, up to the most a text may be.
pub fn joined(parts: &[&str]) -> Out<String> {
    if parts.iter().map(|part| part.len()).sum::<usize>() > super::eval::MAX_TEXT {
        return Err("The expression makes a text that is too long.".to_owned());
    }
    Ok(parts.concat())
}

/// `div` and `mod`, exact between whole numbers written with `L`.
fn divided<'a>(op: &str, a: &Val<'a>, b: &Val<'a>) -> Out<List<'a>> {
    let whole = |value: &Val| match value {
        Val::Long(number) => Some(*number),
        Val::Num(number) if !number.raw && number.is_integer() => Some(number.value as i128),
        _ => None,
    };
    let number = |value: &Val| match value {
        Val::Long(number) => Some(*number as f64),
        Val::Num(number) => Some(number.value),
        _ => None,
    };
    let (Some(x), Some(y)) = (number(a), number(b)) else {
        return Ok(none());
    };
    if y == 0.0 || matches!(b, Val::Num(b) if !b.raw && b.equals(0.0)) {
        return Ok(none());
    }
    if let (Val::Long(x), Some(y)) = (a, whole(b)) {
        let out = if op == "div" {
            x.checked_div(y)
        } else {
            x.checked_rem(y)
        };
        return Ok(list(Val::Long(out.ok_or_else(too_large)?)));
    }
    Ok(list(Val::decimal(if op == "div" { (x / y).trunc() } else { x % y })))
}

/// `is` and `as`, as operators and as functions.
pub fn typed<'a>(op: &str, items: &List<'a>, info: &TypeInfo) -> Out<List<'a>> {
    match items.as_slice() {
        [] => Ok(none()),
        [item] => {
            let is = item.type_info().is(info);
            Ok(match (op, is) {
                ("is", _) => list(Val::Bool(is)),
                (_, true) => items.clone(),
                _ => none(),
            })
        }
        _ => Err(format!(
            "Expected singleton on left side of '{op}', got {}",
            list_json(items)
        )),
    }
}

/// A value as `getDecimal` makes it a number.
fn decimal(value: &Val) -> Out<Num> {
    match value {
        Val::Num(number) => Ok(Num {
            raw: false,
            ..number.clone()
        }),
        Val::Long(number) => Ok(Num::decimal(*number as f64)),
        Val::Str(text) => Num::read(text).ok_or_else(|| "Cannot convert string to decimal".to_owned()),
        value => Err(format!("Cannot convert {} to decimal", value.type_of())),
    }
}

/// A value as a decimal's other operand.
fn number(value: &Val) -> Out<f64> {
    match value {
        Val::Num(number) => Some(number.value),
        Val::Long(number) => Some(*number as f64),
        Val::Str(text) => Num::read(text).map(|number| number.value),
        _ => None,
    }
    .ok_or_else(|| format!("Cannot convert {value} to a number"))
}

fn no_quantity(value: &Val) -> String {
    format!("Cannot convert {value} to a quantity")
}

fn one(number: &Num) -> Quantity {
    Quantity::of(number.clone(), "'1'")
}

/// A result where there is one.
fn maybe<'a>(quantity: Option<Quantity>) -> List<'a> {
    quantity.map_or_else(none, |quantity| list(Val::Quantity(quantity.into())))
}

/// `+`, `-`, `*` and `/` between two lists of one item.
pub fn arithmetic<'a>(engine: &Engine<'a, '_>, op: &str, a: &[Item<'a>], b: &[Item<'a>]) -> Out<List<'a>> {
    let ([left], [right]) = (a, b) else {
        let sign = if op == "+" { "-" } else { op };
        return Err(format!("Cannot {} {sign} {}", list_json(a), list_json(b)));
    };
    let (x, y) = (left.converted()?, right.converted()?);
    if x.is_null() || y.is_null() {
        return Ok(none());
    }
    match op {
        "+" | "-" => sum(engine, op, &x, &y),
        "*" => product(&x, &y),
        _ => quotient(&x, &y),
    }
}

/// Whole numbers written with `L` where both are, or one is and the other is a whole decimal.
fn exact(a: &Val, b: &Val, by: impl Fn(i128, i128) -> Option<i128>) -> Option<Out<i128>> {
    let whole = |value: &Val| match value {
        Val::Long(number) => Some(*number),
        Val::Num(number) if number.is_integer() => Some(number.value as i128),
        _ => None,
    };
    if !matches!(a, Val::Long(_)) && !matches!(b, Val::Long(_)) {
        return None;
    }
    Some(by(whole(a)?, whole(b)?).ok_or_else(too_large))
}

fn sum<'a>(engine: &Engine<'a, '_>, op: &str, x: &Val<'a>, y: &Val<'a>) -> Out<List<'a>> {
    let plus = op == "+";
    if let (Val::Str(a), Val::Str(b), true) = (x, y, plus) {
        engine.charge((a.len() + b.len()) / 16)?;
        return Ok(list(Val::text(joined(&[a, b])?)));
    }
    let moved = |moment: &Moment, by: &Quantity| Ok(list(Val::Moment(moment.plus(by, engine.zone)?.into())));
    match (x, y) {
        (Val::Moment(moment), Val::Quantity(quantity)) if plus => return moved(moment, quantity),
        (Val::Moment(moment), Val::Quantity(quantity)) => return moved(moment, &quantity.negate()),
        (Val::Quantity(quantity), Val::Moment(moment)) if plus => return moved(moment, quantity),
        (Val::Quantity(_), Val::Moment(_)) => {
            return Err("Cannot substract a date/time based value from a quantity".to_owned());
        }
        (Val::Num(number), Val::Moment(_)) if !number.raw => {
            return Err(format!("Cannot convert {y} to a number"));
        }
        (Val::Moment(_), _) => return Err(Moment::no_duration()),
        (_, Val::Moment(_)) if plus => return Err(Moment::no_duration()),
        (_, Val::Moment(moment)) => return Err(format!("Negation for {} is not implemented", moment.class())),
        _ => {}
    }
    let sign = if plus { 1.0 } else { -1.0 };
    match (x, y) {
        (Val::Quantity(a), Val::Quantity(b)) => return Ok(maybe(a.plus(b, sign))),
        (Val::Quantity(a), Val::Num(_) | Val::Long(_)) => return Ok(maybe(a.plus(&one(&decimal(y)?), sign))),
        (Val::Num(_) | Val::Long(_), Val::Quantity(b)) => return Ok(maybe(one(&decimal(x)?).plus(b, sign))),
        (Val::Quantity(_), other) | (other, Val::Quantity(_)) => return Err(no_quantity(other)),
        _ => {}
    }
    let whole = exact(x, y, |a, b| if plus { a.checked_add(b) } else { a.checked_sub(b) });
    if let Some(whole) = whole {
        return Ok(list(Val::Long(whole?)));
    }
    let (a, b) = operands(x, y)?;
    Ok(list(Val::decimal(a + sign * b)))
}

/// Two values as numbers, the engine's decimal reading the other.
fn operands(x: &Val, y: &Val) -> Out<(f64, f64)> {
    if y.is_engine() && !x.is_engine() {
        return Ok((number(x)?, number(y)?));
    }
    Ok((decimal(x)?.value, number(y)?))
}

fn product<'a>(x: &Val<'a>, y: &Val<'a>) -> Out<List<'a>> {
    let refused = |moment: &Moment| Err(format!("Multiplication for {} is not implemented", moment.class()));
    match (x, y) {
        (Val::Moment(moment), _) => return refused(moment),
        (Val::Quantity(a), Val::Quantity(b)) => return Ok(maybe(a.times(b))),
        (Val::Quantity(quantity), Val::Num(_) | Val::Long(_)) => return Ok(maybe(quantity.times_number(number(y)?))),
        (Val::Num(_) | Val::Long(_), Val::Quantity(quantity)) => return Ok(maybe(quantity.times_number(number(x)?))),
        (Val::Quantity(_), _) | (_, Val::Quantity(_)) => return Ok(none()),
        (Val::Num(number), Val::Moment(_)) if !number.raw => {
            return Err(format!("Cannot convert {y} to a number"));
        }
        (_, Val::Moment(moment)) => return refused(moment),
        _ => {}
    }
    if let Some(whole) = exact(x, y, i128::checked_mul) {
        return Ok(list(Val::Long(whole?)));
    }
    let (a, b) = operands(x, y)?;
    Ok(list(Val::decimal(a * b)))
}

fn quotient<'a>(x: &Val<'a>, y: &Val<'a>) -> Out<List<'a>> {
    match (x, y) {
        (Val::Moment(moment), _) => return Err(format!("Division for {} is not implemented", moment.class())),
        (Val::Quantity(a), Val::Quantity(b)) => return Ok(maybe(a.over(b))),
        (Val::Quantity(quantity), Val::Num(_) | Val::Long(_)) => return Ok(maybe(quantity.over_number(number(y)?))),
        (Val::Quantity(_), _) => return Ok(none()),
        (_, Val::Quantity(quantity)) => return Ok(maybe(one(&decimal(x)?).over(quantity))),
        _ => {}
    }
    let (a, b) = (decimal(x)?.value, number(y)?);
    Ok(if b == 0.0 { none() } else { list(Val::decimal(a / b)) })
}

/// The functions over one number, and over a quantity where that makes sense.
pub fn run<'a>(
    _: &Engine<'a, '_>,
    _: &mut Scope<'a>,
    name: &str,
    input: &List<'a>,
    params: &Params<'a, '_>,
) -> Out<List<'a>> {
    if matches!(name, "lowBoundary" | "highBoundary") {
        return boundary(input, params, name == "highBoundary");
    }
    let measures = matches!(name, "abs" | "ceiling" | "floor" | "round" | "truncate");
    let expected = if measures { "a number or a Quantity" } else { "a number" };
    let value = match input.as_slice() {
        [] => return Ok(none()),
        [item] => item.converted()?,
        _ => return Err(not_single(input, expected)),
    };
    let digits = match params.value(0) {
        Some(Val::Null) if matches!(name, "log" | "power") => return Ok(none()),
        Some(Val::Null) => Some(0.0),
        Some(value) => Some(number(value)?),
        None => None,
    };
    let by = |own: &Num| match name {
        "abs" => own.value.abs(),
        "ceiling" => own.value.ceil(),
        "floor" => own.value.floor(),
        "round" => own.rounded(digits),
        "truncate" => own.value.trunc(),
        "exp" => own.value.exp(),
        "ln" => own.value.ln(),
        "log" => own.value.ln() / digits.unwrap_or(f64::NAN).ln(),
        "power" => own.value.powf(digits.unwrap_or(f64::NAN)),
        _ => own.value.sqrt(),
    };
    let refused = || Err(format!("Expected {expected}, but got {}", stringify(&value.json())));
    Ok(match &value {
        Val::Null => none(),
        Val::Num(own) => {
            let out = by(own);
            if out.is_nan() && matches!(name, "power" | "sqrt") {
                return Ok(none());
            }
            let raw = own.raw && matches!(name, "abs" | "ceiling" | "floor");
            list(if raw { Val::raw(out) } else { Val::decimal(out) })
        }
        Val::Long(own) if name == "abs" => list(Val::Long(own.checked_abs().ok_or_else(too_large)?)),
        Val::Long(_) if matches!(name, "ceiling" | "floor") => return refused(),
        Val::Long(own) => list(Val::decimal(by(&Num::decimal(*own as f64)))),
        Val::Quantity(quantity) if measures => {
            let own = quantity.value.clone();
            maybe(Some(quantity.map(|_| by(&own))))
        }
        Val::Moment(moment) if measures => {
            let class = moment.class();
            return Err(match name {
                "abs" | "ceiling" => format!("{name}() for {class} is not implemented"),
                _ => format!("{name}() is not implemented for {class}"),
            });
        }
        _ => return refused(),
    })
}

/// The least or the most a number, a date or a time can be as far as it is written.
fn boundary<'a>(input: &List<'a>, params: &Params<'a, '_>, high: bool) -> Out<List<'a>> {
    const EXPECTED: &str = "a Decimal, Date, DateTime, or Time";
    let value = match input.as_slice() {
        [] => return Ok(none()),
        [item] => item.converted()?,
        _ => return Err(not_single(input, EXPECTED)),
    };
    let digits = match params.value(0) {
        Some(Val::Null) => return Ok(none()),
        Some(value) => Some(number(value)?),
        None => None,
    };
    let bound = match &value {
        Val::Null => None,
        Val::Num(own) => own.bound(digits, high).map(Val::Num),
        Val::Long(own) => Num::decimal(*own as f64).bound(digits, high).map(Val::Num),
        Val::Moment(moment) => moment.bound(digits, high).map(|moment| Val::Moment(moment.into())),
        _ => {
            return Err(format!("Expected {EXPECTED}, but got {}", stringify(&value.json())));
        }
    };
    Ok(bound.map_or_else(none, list))
}
