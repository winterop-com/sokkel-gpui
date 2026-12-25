//! The functions of an expression: what each takes, and what the ones over lists, types, values
//! and dates give.

use std::rc::Rc;

use super::eval::{Engine, Out, Scope, list, none};
use super::math;
use super::moment::{Kind, Moment};
use super::parse::Arg;
use super::quantity::{Quantity, calendar_seconds};
use super::same::{Seen, distinct, is_subset, only_one, order, shared, sort_order};
use super::text;
use super::value::{Item, List, Node, TypeInfo, Val, list_json};

/// What an argument is held to before its function runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// Evaluated by the function, for each item.
    Lazy,
    /// Evaluated by the function, `$this` left as it is.
    Current,
    Type,
    Any,
    Text,
    Whole,
    Number,
    Flag,
}

/// An argument ready for its function.
pub enum Param<'a, 'x> {
    Lazy(&'x Arg),
    Type(TypeInfo),
    List(List<'a>),
    Value(Val<'a>),
}

pub struct Params<'a, 'x>(pub Vec<Param<'a, 'x>>);

impl<'a, 'x> Params<'a, 'x> {
    pub fn value(&self, at: usize) -> Option<&Val<'a>> {
        match self.0.get(at) {
            Some(Param::Value(value)) => Some(value),
            _ => None,
        }
    }

    /// An argument that is a text, an empty one for nothing.
    pub fn text(&self, at: usize) -> Option<&str> {
        match self.value(at)? {
            Val::Str(text) => Some(text),
            _ => Some(""),
        }
    }

    fn lazy(&self, at: usize) -> Option<&'x Arg> {
        match self.0.get(at) {
            Some(Param::Lazy(arg)) => Some(arg),
            _ => None,
        }
    }

    fn list(&self, at: usize) -> List<'a> {
        match self.0.get(at) {
            Some(Param::List(items)) => items.clone(),
            _ => none(),
        }
    }
}

type Run = for<'a> fn(&Engine<'a, '_>, &mut Scope<'a>, &str, &List<'a>, &Params<'a, '_>) -> Out<List<'a>>;

pub struct Function {
    names: &'static [&'static str],
    /// The arguments it takes, each way there is; none for one that refuses any.
    pub params: &'static [&'static [Shape]],
    /// What it takes any number of.
    rest: Option<Shape>,
    pub run: Run,
}

impl Function {
    pub fn takes(&self, count: usize) -> bool {
        self.params.iter().any(|params| params.len() == count) || self.rest.is_some() && count > 0
    }

    pub fn param(&self, count: usize, at: usize) -> Shape {
        let own = self.params.iter().find(|params| params.len() == count);
        own.and_then(|params| params.get(at))
            .copied()
            .or(self.rest)
            .unwrap_or(Shape::Any)
    }
}

const fn plain(names: &'static [&'static str], params: &'static [&'static [Shape]], run: Run) -> Function {
    Function {
        names,
        params,
        rest: None,
        run,
    }
}

use Shape::{Any, Current, Flag, Lazy, Number, Text, Type, Whole};

static FUNCTIONS: [Function; 31] = [
    plain(&["where", "all", "select", "repeat"], &[&[Lazy]], over_items),
    plain(&["exists"], &[&[], &[Lazy]], over_items),
    plain(&["aggregate"], &[&[Lazy], &[Lazy, Any]], over_items),
    plain(&["iif"], &[&[Lazy, Lazy], &[Lazy, Lazy, Lazy]], over_items),
    plain(&["trace", "defineVariable"], &[&[Text], &[Text, Lazy]], over_items),
    Function {
        names: &["coalesce"],
        params: &[&[Current]],
        rest: Some(Current),
        run: over_items,
    },
    Function {
        names: &["sort"],
        params: &[&[]],
        rest: Some(Current),
        run: sorted,
    },
    plain(
        &[
            "empty",
            "not",
            "allTrue",
            "anyTrue",
            "allFalse",
            "anyFalse",
            "isDistinct",
            "distinct",
            "count",
            "single",
            "first",
            "last",
            "tail",
            "children",
            "descendants",
            "hasValue",
            "getValue",
        ],
        &[],
        of_list,
    ),
    plain(&["sum", "min", "max", "avg"], &[], totals),
    plain(
        &[
            "subsetOf",
            "supersetOf",
            "combine",
            "union",
            "intersect",
            "exclude",
            "comparable",
        ],
        &[&[Any]],
        two_lists,
    ),
    plain(&["take", "skip"], &[&[Whole]], of_list),
    plain(&["extension"], &[&[Text]], of_list),
    plain(&["pathname"], &[&[], &[Flag]], of_list),
    plain(&["type"], &[&[]], typed),
    plain(&["ofType", "is", "as"], &[&[Type]], typed),
    plain(
        &[
            "toInteger",
            "toLong",
            "toDecimal",
            "toString",
            "toDate",
            "toDateTime",
            "toTime",
            "toBoolean",
            "convertsToInteger",
            "convertsToLong",
            "convertsToDecimal",
            "convertsToString",
            "convertsToDate",
            "convertsToDateTime",
            "convertsToTime",
            "convertsToBoolean",
            "convertsToQuantity",
        ],
        &[],
        convert,
    ),
    plain(&["toQuantity"], &[&[], &[Text]], convert),
    plain(&["now", "today", "timeOfDay"], &[], dates),
    plain(
        &[
            "yearOf",
            "monthOf",
            "dayOf",
            "hourOf",
            "minuteOf",
            "secondOf",
            "millisecondOf",
            "timezoneOffsetOf",
            "dateOf",
            "timeOf",
        ],
        &[],
        dates,
    ),
    plain(&["upper", "lower", "length", "toChars", "trim"], &[], text::run),
    plain(
        &[
            "indexOf",
            "lastIndexOf",
            "startsWith",
            "endsWith",
            "contains",
            "split",
            "encode",
            "decode",
            "escape",
            "unescape",
        ],
        &[&[Text]],
        text::run,
    ),
    plain(&["join"], &[&[], &[Text]], text::run),
    plain(&["substring"], &[&[Whole], &[Whole, Whole]], text::run),
    plain(&["matches", "matchesFull"], &[&[Text], &[Text, Text]], text::run),
    plain(&["replace", "replaceMatches"], &[&[Text, Text]], text::run),
    plain(
        &["abs", "ceiling", "exp", "floor", "ln", "sqrt", "truncate"],
        &[],
        math::run,
    ),
    plain(&["log", "power"], &[&[Number]], math::run),
    plain(&["round"], &[&[], &[Whole]], math::run),
    plain(&["lowBoundary", "highBoundary"], &[&[], &[Whole]], math::run),
    plain(&["resolve"], &[], remote),
    plain(&["memberOf"], &[&[Any]], remote),
];

pub fn shape(name: &str) -> Option<&'static Function> {
    FUNCTIONS.iter().find(|function| function.names.contains(&name))
}

/// The functions that ask a server, which the web's app does not let an expression do.
fn remote<'a>(_: &Engine<'a, '_>, _: &mut Scope<'a>, name: &str, _: &List<'a>, _: &Params<'a, '_>) -> Out<List<'a>> {
    Err(format!(
        "The asynchronous function \"{name}\" is not allowed. To enable asynchronous functions, use the async=true \
         or async=\"always\" option."
    ))
}

fn is_true(items: &[Item]) -> bool {
    matches!(items, [item] if matches!(item.data(), Val::Bool(true)))
}

fn flag<'a>(flag: bool) -> Out<List<'a>> {
    Ok(list(Val::Bool(flag)))
}

/// The functions whose arguments are evaluated for each item, or only when they are needed.
fn over_items<'a>(
    engine: &Engine<'a, '_>,
    scope: &mut Scope<'a>,
    name: &str,
    input: &List<'a>,
    params: &Params<'a, '_>,
) -> Out<List<'a>> {
    let first = params.lazy(0);
    match (name, first) {
        ("exists", None) => flag(!input.is_empty()),
        ("where" | "exists", Some(criteria)) => {
            let mut out = Vec::new();
            for (at, item) in input.iter().enumerate() {
                scope.index = Some(at);
                if engine.each(scope, item, criteria)?.first().is_some_and(Item::is_truthy) {
                    out.push(item.clone());
                }
            }
            if name == "exists" {
                flag(!out.is_empty())
            } else {
                Ok(Rc::new(out))
            }
        }
        ("all", Some(criteria)) => {
            for (at, item) in input.iter().enumerate() {
                scope.index = Some(at);
                if !is_true(&engine.each(scope, item, criteria)?) {
                    return flag(false);
                }
            }
            flag(true)
        }
        ("select", Some(projection)) => {
            let mut out = Vec::new();
            for (at, item) in input.iter().enumerate() {
                scope.index = Some(at);
                out.extend(engine.each(scope, item, projection)?.iter().cloned());
                engine.charge(1)?;
            }
            engine.charge(out.len())?;
            Ok(Rc::new(out))
        }
        ("repeat", Some(projection)) => {
            let mut seen = Seen::default();
            let mut next = input.to_vec();
            loop {
                let mut found = Vec::new();
                for item in &next {
                    found.extend(engine.each(scope, item, projection)?.iter().cloned());
                }
                engine.charge(found.len())?;
                if found.is_empty() {
                    return Ok(Rc::new(seen.items));
                }
                next = seen.add(engine, &found)?;
            }
        }
        ("aggregate", Some(aggregator)) => {
            scope.total = (params.0.len() > 1).then(|| params.list(1));
            for (at, item) in input.iter().enumerate() {
                scope.index = Some(at);
                scope.total = Some(engine.each(scope, item, aggregator)?);
            }
            Ok(scope.total.clone().unwrap_or_else(none))
        }
        ("iif", Some(criterion)) => {
            let at = if is_true(&engine.within(scope, input, criterion)?) {
                1
            } else {
                2
            };
            params
                .lazy(at)
                .map_or_else(|| Ok(none()), |result| engine.within(scope, input, result))
        }
        ("coalesce", _) => {
            for at in 0..params.0.len() {
                if let Some(arg) = params.lazy(at) {
                    let found = engine.beside(scope, input, arg)?;
                    if !found.is_empty() {
                        return Ok(found);
                    }
                }
            }
            Ok(none())
        }
        _ => {
            // `trace` logs to a console on the web, and there is none here
            let value = match params.lazy(1) {
                Some(arg) => engine.within(scope, input, arg)?,
                None => input.clone(),
            };
            if name == "defineVariable" {
                engine.define(scope, params.text(0).unwrap_or_default(), value)?;
            }
            Ok(input.clone())
        }
    }
}

/// An item with the keys it is sorted by, each evaluated once it is asked for.
struct Keyed<'a> {
    item: Item<'a>,
    key: Option<Item<'a>>,
}

fn sorted<'a>(
    engine: &Engine<'a, '_>,
    scope: &mut Scope<'a>,
    _: &str,
    input: &List<'a>,
    params: &Params<'a, '_>,
) -> Out<List<'a>> {
    if params.0.is_empty() {
        let keyed = input.iter().map(|item| Keyed {
            item: item.clone(),
            key: Some(item.clone()),
        });
        let sorted = merge_sorted(engine, keyed.collect(), false)?;
        return Ok(Rc::new(sorted.into_iter().map(|one| one.item).collect()));
    }
    let args: Vec<&Arg> = (0..params.0.len()).filter_map(|at| params.lazy(at)).collect();
    // groups with the same keys so far, each sorted by the next key
    let mut groups = vec![input.to_vec()];
    for arg in args {
        let mut next = Vec::new();
        for group in groups {
            if group.len() < 2 {
                next.push(group);
                continue;
            }
            let mut keyed = Vec::with_capacity(group.len());
            for item in group {
                let key = sort_key(engine, scope, &item, arg)
                    .map_err(|error| format!("Sort expression evaluation error: {error}"))?;
                keyed.push(Keyed { item, key });
            }
            let sorted = merge_sorted(engine, keyed, arg.descending)?;
            let mut last: Option<Keyed> = None;
            for one in sorted {
                let same = match &last {
                    Some(last) => sort_order(engine, last.key.as_ref(), one.key.as_ref())? == 0.0,
                    None => false,
                };
                match next.last_mut().filter(|_| same) {
                    Some(group) => group.push(one.item.clone()),
                    None => next.push(vec![one.item.clone()]),
                }
                last = Some(one);
            }
        }
        groups = next;
    }
    Ok(Rc::new(groups.concat()))
}

fn sort_key<'a>(engine: &Engine<'a, '_>, scope: &Scope<'a>, item: &Item<'a>, arg: &Arg) -> Out<Option<Item<'a>>> {
    let own = Scope {
        index: None,
        ..scope.clone()
    };
    let key = engine.each(&own, item, arg)?;
    if key.len() > 1 {
        return Err(format!("expected a singleton value, but got {}", list_json(&key)));
    }
    Ok(key.first().cloned())
}

/// Sorted by their keys, equal ones as they stood, by merging runs twice as long each time.
fn merge_sorted<'a>(engine: &Engine<'a, '_>, items: Vec<Keyed<'a>>, descending: bool) -> Out<Vec<Keyed<'a>>> {
    let mut runs: Vec<Vec<Keyed>> = items.into_iter().map(|item| vec![item]).collect();
    while runs.len() > 1 {
        let mut next = Vec::with_capacity(runs.len().div_ceil(2));
        let mut pairs = runs.into_iter();
        while let Some(left) = pairs.next() {
            let Some(right) = pairs.next() else {
                next.push(left);
                break;
            };
            let mut out = Vec::with_capacity(left.len() + right.len());
            let (mut left, mut right) = (left.into_iter().peekable(), right.into_iter().peekable());
            while let (Some(a), Some(b)) = (left.peek(), right.peek()) {
                let order = sort_order(engine, a.key.as_ref(), b.key.as_ref())?;
                let after = if descending { order < 0.0 } else { order > 0.0 };
                out.extend(if after { right.next() } else { left.next() });
            }
            out.extend(left);
            out.extend(right);
            next.push(out);
        }
        runs = next;
    }
    Ok(runs.pop().unwrap_or_default())
}

/// Whether every flag of a list, or any of them, is `wanted`; stopped by the first that tells.
fn flags<'a>(name: &str, input: &[Item<'a>]) -> Out<List<'a>> {
    let (all, wanted) = match name {
        "allTrue" => (true, true),
        "anyTrue" => (false, true),
        "allFalse" => (true, false),
        _ => (false, false),
    };
    for item in input {
        let Val::Bool(value) = item.data() else {
            let found = match item {
                Item::Node(_) => "object",
                Item::Val(value) => value.type_of(),
            };
            return Err(format!("{name}: Found type '{found}' but was expecting boolean"));
        };
        if (*value == wanted) != all {
            return flag(!all);
        }
    }
    flag(all)
}

/// The functions of a list that need nothing evaluated.
fn of_list<'a>(
    engine: &Engine<'a, '_>,
    _: &mut Scope<'a>,
    name: &str,
    input: &List<'a>,
    params: &Params<'a, '_>,
) -> Out<List<'a>> {
    let some = |item: Option<&Item<'a>>| Ok(item.map_or_else(none, |item| Rc::new(vec![item.clone()])));
    match name {
        "empty" => flag(input.is_empty()),
        "not" => Ok(match math::single(input, Flag)? {
            Val::Bool(value) => list(Val::Bool(!value)),
            _ => none(),
        }),
        "allTrue" | "anyTrue" | "allFalse" | "anyFalse" => flags(name, input),
        "isDistinct" => flag(distinct(engine, input.to_vec())?.len() == input.len()),
        "distinct" => Ok(Rc::new(distinct(engine, input.to_vec())?)),
        "count" => Ok(list(Val::raw(input.len() as f64))),
        "single" if input.len() > 1 => Err("Expected single".to_owned()),
        "single" | "first" => some(input.first()),
        "last" => some(input.last()),
        "tail" => Ok(Rc::new(input.iter().skip(1).cloned().collect())),
        "take" | "skip" => {
            let count = match params.value(0) {
                Some(Val::Num(number)) if number.value > 0.0 => number.value as usize,
                _ => 0,
            };
            let take = name == "take";
            let (skip, take) = if take { (0, count) } else { (count, input.len()) };
            Ok(Rc::new(input.iter().skip(skip).take(take).cloned().collect()))
        }
        "children" => children(engine, input),
        "descendants" => {
            let mut out = Vec::new();
            let mut next = children(engine, input)?;
            while !next.is_empty() {
                out.extend(next.iter().cloned());
                next = children(engine, &next)?;
            }
            Ok(Rc::new(out))
        }
        "hasValue" => flag(matches!(input.as_slice(), [item] if !item.data().is_null() && item.is_primitive())),
        "getValue" => Ok(match input.as_slice() {
            [item] if !item.data().is_null() && item.is_primitive() => list(item.data().clone()),
            _ => none(),
        }),
        "extension" => Ok(extensions(input, params.text(0).unwrap_or_default())),
        _ => {
            let short = matches!(params.value(0), Some(Val::Bool(true)));
            let names = input.iter().filter_map(|item| match item {
                Item::Node(node) => place(engine, node, short).map(|name| Val::text(name).into()),
                Item::Val(_) => None,
            });
            Ok(Rc::new(names.collect()))
        }
    }
}

fn children<'a>(engine: &Engine<'a, '_>, input: &[Item<'a>]) -> Out<List<'a>> {
    let mut out = Vec::new();
    for item in input {
        let Item::Node(node) = item else { continue };
        if let Val::Json(value) = &node.data {
            let fields = value.as_object();
            for name in fields.into_iter().flat_map(serde_json::Map::keys) {
                match name.strip_prefix('_') {
                    Some(bare) if fields.is_some_and(|fields| !fields.contains_key(bare)) => node.child(bare, &mut out),
                    None if name != "resourceType" => node.child(name, &mut out),
                    _ => {}
                }
            }
        } else if let Some(under) = node.under.and_then(serde_json::Value::as_object) {
            for name in under.keys() {
                node.child(name, &mut out);
            }
        }
    }
    engine.charge(input.len() + out.len())?;
    Ok(Rc::new(out))
}

fn extensions<'a>(input: &[Item<'a>], url: &str) -> List<'a> {
    let mut out = Vec::new();
    for item in input {
        let of = |value: Option<&'a serde_json::Value>| {
            value
                .and_then(|value| value.get("extension"))
                .and_then(serde_json::Value::as_array)
        };
        let (own, under, parent) = match item {
            Item::Node(node) => (node.data.clone(), node.under, Some(node.clone())),
            Item::Val(value) => (value.clone(), None, None),
        };
        let own = match own {
            Val::Json(value) => Some(value),
            _ => None,
        };
        for (at, extension) in of(own).or_else(|| of(under)).into_iter().flatten().enumerate() {
            if extension.get("url").and_then(serde_json::Value::as_str) == Some(url) {
                out.push(Item::Node(Rc::new(Node {
                    name: Some("extension".to_owned()),
                    index: Some(at),
                    ..Node::new(
                        extension,
                        None,
                        parent.clone(),
                        Some("Extension".to_owned()),
                        Some("Extension"),
                    )
                })));
            }
        }
    }
    Rc::new(out)
}

/// Where an element stands: `Patient.name[0].given[0]`; none for one that is not the resource's.
fn place<'a>(engine: &Engine<'a, '_>, node: &Rc<Node<'a>>, short: bool) -> Option<String> {
    let mut parts = Vec::new();
    let mut at = node;
    loop {
        match at.element_name() {
            Some(name) => parts.push(match at.index {
                Some(index) => format!("{name}[{index}]"),
                None if short => name.to_owned(),
                None => format!("{name}[0]"),
            }),
            None => parts.extend(at.path.clone()),
        }
        match &at.parent {
            Some(parent) => at = parent,
            None => break,
        }
    }
    parts.reverse();
    engine.is_root(at).then(|| parts.join("."))
}

fn totals<'a>(
    engine: &Engine<'a, '_>,
    scope: &mut Scope<'a>,
    name: &str,
    input: &List<'a>,
    _: &Params<'a, '_>,
) -> Out<List<'a>> {
    let alone = |item: &Item<'a>| Rc::new(vec![item.clone()]);
    if matches!(name, "min" | "max") {
        if input.iter().any(|item| item.data().is_null()) {
            return Ok(none());
        }
        let Some(first) = input.first() else {
            return Ok(none());
        };
        let mut best = alone(first);
        for item in &input[1..] {
            let one = alone(item);
            engine.charge(1)?;
            if is_true(&order(engine, if name == "min" { "<" } else { ">" }, &one, &best)?) {
                best = one;
            }
        }
        return Ok(best);
    }
    let mut total = input.first().map_or_else(none, alone);
    for (at, item) in input.iter().skip(1).enumerate() {
        scope.index = Some(at);
        engine.charge(1)?;
        let whole = !item.data().is_null() && total.first().is_some_and(|total| !total.data().is_null());
        total = if whole {
            math::arithmetic(engine, "+", &alone(item), &total)?
        } else {
            none()
        };
    }
    if !input.is_empty() {
        scope.total = Some(total.clone());
    }
    if name == "sum" || total.is_empty() {
        return Ok(total);
    }
    math::arithmetic(engine, "/", &total, &list(Val::raw(input.len() as f64)))
}

fn two_lists<'a>(
    engine: &Engine<'a, '_>,
    _: &mut Scope<'a>,
    name: &str,
    input: &List<'a>,
    params: &Params<'a, '_>,
) -> Out<List<'a>> {
    let other = params.list(0);
    let both = || input.iter().chain(other.iter()).cloned().collect::<Vec<_>>();
    engine.charge(other.len())?;
    Ok(match name {
        "subsetOf" => list(Val::Bool(is_subset(engine, input, &other)?)),
        "supersetOf" => list(Val::Bool(is_subset(engine, &other, input)?)),
        "combine" => Rc::new(both()),
        "union" => Rc::new(distinct(engine, both())?),
        "intersect" => {
            let own = distinct(engine, input.to_vec())?;
            Rc::new(shared(engine, &own, &other, true)?)
        }
        "exclude" => Rc::new(shared(engine, input, &other, false)?),
        _ => {
            only_one(input)?;
            only_one(&other)?;
            list(Val::Bool(match (input[0].converted()?, other[0].converted()?) {
                (Val::Num(_), Val::Num(_)) => true,
                (Val::Num(_), Val::Quantity(quantity)) | (Val::Quantity(quantity), Val::Num(_)) => quantity.is_plain(),
                (Val::Quantity(a), Val::Quantity(b)) => a.comparable(&b),
                _ => false,
            }))
        }
    })
}

fn typed<'a>(
    _: &Engine<'a, '_>,
    _: &mut Scope<'a>,
    name: &str,
    input: &List<'a>,
    params: &Params<'a, '_>,
) -> Out<List<'a>> {
    let Some(Param::Type(info)) = params.0.first() else {
        let types = input.iter().map(|item| Val::Type(item.type_info().into()).into());
        return Ok(Rc::new(types.collect()));
    };
    if name != "ofType" {
        return math::typed(name, input, info);
    }
    let kept = input.iter().filter(|item| item.type_info().converts_to(info));
    Ok(Rc::new(kept.cloned().collect()))
}

/// Digits after a sign or none.
fn is_whole(text: &str) -> bool {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
}

/// The `to…` functions, and with `converts` before them whether they give anything.
fn convert<'a>(
    _: &Engine<'a, '_>,
    _: &mut Scope<'a>,
    name: &str,
    input: &List<'a>,
    params: &Params<'a, '_>,
) -> Out<List<'a>> {
    let (kind, asks) = match name.strip_prefix("convertsTo") {
        Some(kind) => (kind, true),
        None => (&name[2..], false),
    };
    let item = match input.as_slice() {
        [item] => item,
        [] => return Ok(none()),
        _ if asks => return Ok(none()),
        _ => return Err(format!("to{kind}: The input collection contains multiple items")),
    };
    let found = match kind {
        "Integer" | "Long" | "Decimal" => to_number(kind, item.data())?,
        "Boolean" => to_flag(item.data()).map(Val::Bool),
        "Quantity" => to_quantity(&item.converted()?, params.text(0)).map(|quantity| Val::Quantity(quantity.into())),
        "String" => match item.converted()? {
            Val::Null => None,
            value => Some(Val::text(value.to_string())),
        },
        _ => to_moment(kind, item.data()),
    };
    if asks {
        return flag(found.is_some());
    }
    Ok(found.map_or_else(none, list))
}

fn to_number<'a>(kind: &str, value: &Val<'a>) -> Out<Option<Val<'a>>> {
    let long = |number: i128| match kind {
        "Long" => Val::Long(number),
        _ => Val::raw(number as f64),
    };
    Ok(match value {
        Val::Bool(flag) => Some(long(i128::from(*flag))),
        Val::Num(_) if kind == "Decimal" => Some(value.clone()),
        Val::Num(number) if !number.is_integer() => None,
        Val::Num(number) if kind == "Long" => Some(Val::Long(number.value as i128)),
        Val::Num(_) => Some(value.clone()),
        Val::Long(number) => Some(match kind {
            "Long" => value.clone(),
            "Integer" => Val::decimal(*number as f64),
            _ => Val::raw(*number as f64),
        }),
        Val::Str(text) if kind == "Decimal" => {
            let (whole, fraction) = text.split_once('.').unwrap_or((text, "0"));
            let digits = !fraction.is_empty() && fraction.bytes().all(|byte| byte.is_ascii_digit());
            (is_whole(whole) && digits).then(|| Val::raw(text.parse().unwrap_or(f64::NAN)))
        }
        Val::Str(text) if is_whole(text) => Some(match kind {
            "Long" => Val::Long(text.parse().map_err(|_| math::too_large())?),
            _ => Val::raw(text.parse().unwrap_or(f64::NAN)),
        }),
        _ => None,
    })
}

fn to_flag(value: &Val) -> Option<bool> {
    match value {
        Val::Bool(flag) => Some(*flag),
        Val::Num(number) if number.value == 1.0 || !number.raw && number.equals(1.0) => Some(true),
        Val::Num(number) if number.value == 0.0 || !number.raw && number.equals(0.0) => Some(false),
        Val::Long(1) => Some(true),
        Val::Long(0) => Some(false),
        Val::Str(text) => match text.to_lowercase().as_str() {
            "true" | "t" | "yes" | "y" | "1" | "1.0" => Some(true),
            "false" | "f" | "no" | "n" | "0" | "0.0" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn to_moment<'a>(kind: &str, value: &Val<'a>) -> Option<Val<'a>> {
    let own = match kind {
        "Date" => Kind::Date,
        "DateTime" => Kind::DateTime,
        _ => Kind::Time,
    };
    let read = |text: &str| Moment::read(own, text).map(|moment| Val::Moment(moment.into()));
    match value {
        Val::Moment(moment) => match (own, moment.kind) {
            (Kind::Time, Kind::Time) => Some(value.clone()),
            (Kind::Time, _) | (_, Kind::Time) => None,
            (Kind::Date, Kind::DateTime | Kind::Instant) => read(moment.text.split('T').next()?),
            _ => Some(value.clone()),
        },
        Val::Str(text) => read(text),
        _ => None,
    }
}

/// An amount and its unit read from a text: `5 'mg'`, `4 days`, `3`.
fn quantity_of(text: &str) -> Option<Quantity> {
    let number_len = {
        let sign = usize::from(text.starts_with(['+', '-']));
        let digits = |at: usize| text[at..].bytes().take_while(u8::is_ascii_digit).count();
        let whole = sign + digits(sign);
        if whole == sign {
            return None;
        }
        match text[whole..].strip_prefix('.').map(|_| digits(whole + 1)) {
            Some(fraction) if fraction > 0 => whole + 1 + fraction,
            _ => whole,
        }
    };
    let (number, rest) = text.split_at(number_len);
    let unit = rest.trim_start_matches(crate::js::is_space);
    let quoted =
        unit.len() > 2 && unit.starts_with('\'') && unit.ends_with('\'') && !unit[1..unit.len() - 1].contains('\'');
    let word = !unit.is_empty() && unit.bytes().all(|byte| byte.is_ascii_alphabetic());
    let unit = match unit {
        "" => "'1'",
        unit if quoted || word && calendar_seconds(unit).is_some() => unit,
        _ => return None,
    };
    Some(Quantity::new(number.parse().ok()?, unit))
}

fn to_quantity(value: &Val, unit: Option<&str>) -> Option<Quantity> {
    let quantity = match value {
        Val::Num(number) => Quantity::of(number.clone(), "'1'"),
        Val::Quantity(quantity) => quantity.as_ref().clone(),
        Val::Bool(flag) => Quantity::new(f64::from(u8::from(*flag)), "'1'"),
        Val::Str(text) => quantity_of(text)?,
        _ => return None,
    };
    if quantity.is_quoted_word() {
        return None;
    }
    let Some(unit) = unit else {
        return Some(quantity);
    };
    if calendar_seconds(unit).is_some() {
        quantity.to_unit(unit)
    } else {
        quantity.to_unit(&format!("'{unit}'"))
    }
}

fn dates<'a>(
    engine: &Engine<'a, '_>,
    _: &mut Scope<'a>,
    name: &str,
    input: &List<'a>,
    _: &Params<'a, '_>,
) -> Out<List<'a>> {
    let own = match name {
        "now" => Some(Moment::now(engine.now, engine.zone)?),
        "today" => Some(Moment::today(engine.now, engine.zone)?),
        "timeOfDay" => Some(Moment::time_of_day(engine.now, engine.zone)?),
        _ => None,
    };
    if let Some(own) = own {
        return Ok(list(Val::Moment(own.into())));
    }
    let item = match input.as_slice() {
        [] => return Ok(none()),
        [item] => item,
        _ => return Err(format!("{name}: Expected singleton input")),
    };
    let moment = match item.converted()? {
        Val::Moment(moment) => moment.as_ref().clone(),
        Val::Str(text) => {
            let read = [Kind::DateTime, Kind::Date, Kind::Time]
                .into_iter()
                .find_map(|kind| Moment::read(kind, &text));
            let Some(moment) = read else {
                return Ok(none());
            };
            moment
        }
        _ => return Ok(none()),
    };
    // a time starts at the hour, and a date ends with the day
    let part = |at: usize| match moment.kind {
        Kind::Time => at.checked_sub(3).and_then(|at| moment.part(at)),
        Kind::Date if at > 2 => None,
        _ => moment.part(at),
    };
    let number = |at: usize| Ok(part(at).map_or_else(none, |value| list(Val::raw(value))));
    let made = |moment: Option<Moment>| Ok(moment.map_or_else(none, |moment| list(Val::Moment(moment.into()))));
    match name {
        "yearOf" => number(0),
        "monthOf" => number(1),
        "dayOf" => number(2),
        "hourOf" => number(3),
        "minuteOf" => number(4),
        "secondOf" => number(5),
        "millisecondOf" => number(6),
        "dateOf" if moment.is_time() => Ok(none()),
        "dateOf" => made(moment.date()),
        "timeOf" if moment.is_time() => Ok(none()),
        "timeOf" => made(moment.time()),
        _ => Ok(match moment.zone.as_deref() {
            None => none(),
            Some("Z") => list(Val::raw(0.0)),
            Some(zone) => {
                let sign = if zone.starts_with('-') { -1.0 } else { 1.0 };
                let (hours, minutes) = zone[1..].split_once(':').unwrap_or((&zone[1..], "0"));
                let count = |text: &str| text.parse().unwrap_or(0.0);
                list(Val::raw(sign * (count(hours) + count(minutes) / 60.0)))
            }
        }),
    }
}
