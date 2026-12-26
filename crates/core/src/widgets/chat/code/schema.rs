//! Reads a JSON Schema (2020-12), after sokkel-ui's `code/schema.ts`. It follows the references, gives a type in a few
//! words, and finds the schemas that apply to a place in a document. A schema comes from outside. It can refer to
//! itself or double at each step, so every walk through it has a limit.

use std::borrow::Cow;
use std::cell::Cell;

use serde_json::{Map, Value};

/// A schema's key, if the schema is an object.
pub(crate) fn get<'a>(schema: &'a Value, key: &str) -> Option<&'a Value> {
    schema.as_object()?.get(key)
}

/// The value at a path, or `None` where the path runs out.
pub(crate) fn value_at<'v>(value: &'v Value, path: &[String]) -> Option<&'v Value> {
    path.iter().try_fold(value, |at, part| match at {
        Value::Object(map) => map.get(part),
        Value::Array(list) => list.get(part.parse::<usize>().ok()?),
        _ => None,
    })
}

/// Two values as a schema compares them: numbers by their worth, so 2 and 2.0 are the same.
pub(crate) fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(a, b)| same(a, b)),
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

/// Whether a value is of a type; `None` for a type JSON Schema does not have.
pub(crate) fn has_type(value: &Value, kind: &str) -> Option<bool> {
    Some(match kind {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        "number" => value.is_number(),
        "integer" => value.as_f64().is_some_and(|n| n.fract() == 0.0),
        _ => return None,
    })
}

/// The schemas that stand in a schema, not those among its values, such as a `default`.
pub(crate) fn subschemas(map: &Map<String, Value>) -> Vec<&Value> {
    let one = [
        "additionalItems",
        "additionalProperties",
        "contains",
        "else",
        "if",
        "items",
        "not",
        "propertyNames",
        "then",
        "unevaluatedProperties",
    ];
    let lists = ["allOf", "anyOf", "items", "oneOf", "prefixItems"];
    let named = [
        "$defs",
        "definitions",
        "dependentSchemas",
        "patternProperties",
        "properties",
    ];
    let listed = lists.iter().filter_map(|key| map.get(*key)?.as_array()).flatten();
    let named = named
        .iter()
        .filter_map(|key| map.get(*key)?.as_object())
        .flat_map(Map::values);
    one.iter()
        .filter_map(|key| map.get(*key))
        .filter(|one| one.is_object())
        .chain(listed)
        .chain(named)
        .collect()
}

fn percent_decode(text: &str) -> Option<String> {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn anchored<'a>(node: &'a Value, name: &str) -> Option<&'a Value> {
    match node {
        Value::Object(map) => {
            if map.get("$anchor").and_then(Value::as_str) == Some(name)
                || map.get("$dynamicAnchor").and_then(Value::as_str) == Some(name)
            {
                return Some(node);
            }
            map.values().find_map(|v| anchored(v, name))
        }
        Value::Array(list) => list.iter().find_map(|v| anchored(v, name)),
        _ => None,
    }
}

/// An address read from the place of another: whole, or a file beside it.
fn joined(base: &str, address: &str) -> String {
    match base.rfind('/') {
        Some(end) if !address.contains("://") && !address.starts_with("urn:") => format!("{}{address}", &base[..=end]),
        _ => address.to_owned(),
    }
}

/// The schema of an address among those a schema holds, each with its own `$id`.
fn embedded<'a>(node: &'a Value, base: &str, address: &str) -> Option<&'a Value> {
    match node {
        Value::Object(map) => {
            let id = map.get("$id").and_then(Value::as_str).map(|id| joined(base, id));
            if id.as_deref().map(|id| id.trim_end_matches('#')) == Some(address) {
                return Some(node);
            }
            let base = id.as_deref().unwrap_or(base);
            map.values().find_map(|one| embedded(one, base, address))
        }
        Value::Array(list) => list.iter().find_map(|one| embedded(one, base, address)),
        _ => None,
    }
}

/// The schema a reference names inside the document: `#`, a JSON Pointer such as `#/$defs/step`, an
/// anchor such as `#meta`, or one of these after the `$id` of a schema in it.
pub(crate) fn resolve_ref<'a>(root: &'a Value, reference: &str) -> Option<&'a Value> {
    let (address, rest) = reference.split_once('#').unwrap_or((reference, ""));
    let mut node = root;
    if !address.is_empty() {
        let own = get(root, "$id").and_then(Value::as_str).unwrap_or_default();
        node = embedded(root, "", &joined(own, address))?;
    }
    if rest.is_empty() {
        return Some(node);
    }
    if !rest.starts_with('/') {
        return anchored(node, &percent_decode(rest)?);
    }
    for raw in rest[1..].split('/') {
        let part = percent_decode(raw)?.replace("~1", "/").replace("~0", "~");
        node = match node {
            Value::Object(map) => map.get(&part)?,
            Value::Array(list) => list.get(part.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    (node.is_object() || node.is_boolean()).then_some(node)
}

pub(crate) fn reference(schema: &Value) -> Option<&str> {
    get(schema, "$ref")
        .or_else(|| get(schema, "$dynamicRef"))
        .and_then(Value::as_str)
}

/// A schema and those its `$ref`s lead to, each one's keys over the next one's.
pub(crate) struct Followed<'a>(Vec<&'a Value>);

impl<'a> Followed<'a> {
    fn new(schema: &'a Value, root: &'a Value) -> Self {
        let mut all = vec![schema];
        while all.len() <= 16
            && let Some(target) = reference(all[all.len() - 1]).and_then(|name| resolve_ref(root, name))
            && !all.iter().any(|one| std::ptr::eq(*one, target))
        {
            all.push(target);
        }
        Self(all)
    }

    pub fn get(&self, key: &str) -> Option<&'a Value> {
        self.0.iter().find_map(|one| get(one, key))
    }

    /// The same places in the schema, so the same schema.
    fn same(&self, other: &Self) -> bool {
        self.0.len() == other.0.len() && self.0.iter().zip(&other.0).all(|(a, b)| std::ptr::eq(*a, *b))
    }

    pub fn takes(&self, kind: &str) -> bool {
        match self.get("type") {
            Some(Value::Array(all)) => all.iter().any(|one| one == kind),
            one => one.is_some_and(|one| one == kind),
        }
    }

    /// As one schema.
    pub fn whole(&self) -> Cow<'a, Value> {
        let own = |(key, _): &(&String, &Value)| *key != "$ref" && *key != "$dynamicRef";
        let (last, over) = self.0.split_last().expect("it holds the schema itself");
        let mut over = over
            .iter()
            .rev()
            .flat_map(|one| one.as_object().into_iter().flatten().filter(own))
            .peekable();
        if over.peek().is_none() {
            return Cow::Borrowed(last);
        }
        let mut merged = last.as_object().cloned().unwrap_or_default();
        merged.extend(over.map(|(key, value)| (key.clone(), value.clone())));
        Cow::Owned(Value::Object(merged))
    }
}

/// The most parts of `allOf` merged into one schema, and how deep they stand in each other.
const PARTS: usize = 200;
const PART_DEPTH: usize = 16;

/// A schema with its `$ref` followed and its `allOf` merged, as sokkel-ui's `resolve` reads one
/// for a key's type and its required keys.
pub(crate) fn resolve<'a>(schema: &'a Value, root: &'a Value) -> Cow<'a, Value> {
    merge_parts(schema, root, 0, &Cell::new(PARTS))
}

fn merge_parts<'a>(schema: &'a Value, root: &'a Value, depth: usize, left: &Cell<usize>) -> Cow<'a, Value> {
    let current = Followed::new(schema, root).whole();
    let Some(parts) = get(&current, "allOf").and_then(Value::as_array) else {
        return current;
    };
    let mut merged = current.as_object().cloned().unwrap_or_default();
    merged.remove("allOf");
    for part in parts {
        if depth == PART_DEPTH || left.get() == 0 {
            break;
        }
        left.set(left.get() - 1);
        let part = merge_parts(part, root, depth + 1, left);
        let Some(part) = part.as_object() else { continue };
        for (key, value) in part {
            match (key.as_str(), merged.get_mut(key), value) {
                ("properties", Some(Value::Object(all)), Value::Object(more)) => {
                    all.extend(more.iter().map(|(name, one)| (name.clone(), one.clone())));
                }
                ("required", Some(Value::Array(all)), Value::Array(more)) => all.extend(more.iter().cloned()),
                (_, Some(_), _) => {}
                (_, None, _) => {
                    merged.insert(key.clone(), value.clone());
                }
            }
        }
    }
    Cow::Owned(Value::Object(merged))
}

pub(crate) fn types_of(schema: &Value) -> Vec<String> {
    match get(schema, "type") {
        Some(Value::String(t)) => vec![t.clone()],
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        _ if get(schema, "properties").is_some() => vec!["object".into()],
        _ => Vec::new(),
    }
}

fn pattern_only(schema: &Value) -> bool {
    get(schema, "type").and_then(Value::as_str) == Some("string")
        && get(schema, "pattern").is_some()
        && get(schema, "format").is_none()
        && get(schema, "enum").is_none()
        && get(schema, "const").is_none()
}

/// A schema's type in a few words: `string, email`, `array of step`, `integer or null`.
pub(crate) fn type_label(schema: &Value, root: &Value) -> String {
    let mut labels = Labels {
        root,
        following: Vec::new(),
        left: 200,
    };
    labels.of(schema)
}

/// A type being put in words, down through what it is made of.
struct Labels<'a> {
    root: &'a Value,
    /// The references on the way down here, so a type made of itself is named, not opened again.
    following: Vec<String>,
    left: usize,
}

impl Labels<'_> {
    fn of(&mut self, schema: &Value) -> String {
        let reference = get(schema, "$ref").and_then(Value::as_str).unwrap_or_default();
        let name = reference.rsplit_once('/').map(|(_, name)| name.to_owned());
        let known = !reference.is_empty() && self.following.iter().any(|one| one == reference);
        if known || self.left == 0 || self.following.len() == 8 {
            return name.unwrap_or_else(|| "any".into());
        }
        self.left -= 1;
        self.following.push(reference.to_owned());
        let label = self.opened(schema, name);
        self.following.pop();
        label
    }

    fn opened(&mut self, schema: &Value, name: Option<String>) -> String {
        let resolved = resolve(schema, self.root);
        if get(&resolved, "const").is_some() {
            return "constant".into();
        }
        if get(&resolved, "enum").is_some() {
            return "one of the values".into();
        }
        for (key, word) in [("oneOf", "one"), ("anyOf", "any")] {
            if let Some(list) = get(&resolved, key).and_then(Value::as_array) {
                return self.choice(list, word);
            }
        }
        let types = match get(&resolved, "type") {
            Some(_) => types_of(&resolved),
            None => Vec::new(),
        };
        let nullable = types.iter().any(|t| t == "null");
        let main: Vec<&str> = types.iter().map(String::as_str).filter(|t| *t != "null").collect();
        let label = match main.as_slice() {
            [] if get(&resolved, "properties").is_some() => "object".into(),
            [] => "any".into(),
            ["array"] => match get(&resolved, "items") {
                Some(items) => format!("array of {}", self.of(items)),
                None => "array".into(),
            },
            ["object"] => name.unwrap_or_else(|| "object".into()),
            ["string"] => match get(&resolved, "format").and_then(Value::as_str) {
                Some(format) => format!("string, {format}"),
                None => "string".into(),
            },
            main => main.join(" or "),
        };
        if nullable { format!("{label} or null") } else { label }
    }

    fn choice(&mut self, variants: &[Value], word: &str) -> String {
        let null = |schema: &Value| get(schema, "type").and_then(Value::as_str) == Some("null");
        let resolved: Vec<_> = variants.iter().map(|one| (one, resolve(one, self.root))).collect();
        let nullable = resolved.iter().any(|(_, read)| null(read));
        let real: Vec<_> = resolved.iter().filter(|(_, read)| !null(read)).collect();
        let typed: Vec<_> = real.iter().filter(|(_, read)| !pattern_only(read)).copied().collect();
        let kept = if typed.len() == 1 { typed } else { real };
        let mut labels: Vec<String> = Vec::new();
        for (one, _) in &kept {
            let label = self.of(one);
            if !labels.contains(&label) {
                labels.push(label);
            }
            if labels.len() > 3 {
                break;
            }
        }
        let label = match labels.len() {
            0 => return "null".into(),
            1..=3 => labels.join(" or "),
            _ => format!("{word} of {}", kept.len()),
        };
        if nullable && !label.ends_with(" or null") {
            format!("{label} or null")
        } else {
            label
        }
    }
}

/// Whether a value meets an `if`: const, enum, type, required, properties, allOf, anyOf, not.
fn satisfies(condition: &Value, value: Option<&Value>) -> bool {
    let value_or_null = value.unwrap_or(&Value::Null);
    if let Some(c) = get(condition, "const")
        && !value.is_some_and(|v| same(c, v))
    {
        return false;
    }
    if let Some(Value::Array(options)) = get(condition, "enum")
        && !options.iter().any(|o| value.is_some_and(|v| same(o, v)))
    {
        return false;
    }
    let kinds = match get(condition, "type") {
        Some(Value::String(t)) => vec![t.clone()],
        Some(Value::Array(l)) => l.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        _ => Vec::new(),
    };
    if !kinds.is_empty()
        && !kinds
            .iter()
            .any(|k| value.is_some_and(|v| has_type(v, k) != Some(false)))
    {
        return false;
    }
    if let Some(Value::Array(required)) = get(condition, "required") {
        let Some(record) = value_or_null.as_object() else {
            return false;
        };
        if required
            .iter()
            .filter_map(Value::as_str)
            .any(|k| !record.contains_key(k))
        {
            return false;
        }
    }
    if let (Some(Value::Object(props)), Some(record)) = (get(condition, "properties"), value_or_null.as_object()) {
        for (key, inner) in props {
            if let Some(held) = record.get(key)
                && !satisfies(inner, Some(held))
            {
                return false;
            }
        }
    }
    if let Some(Value::Array(parts)) = get(condition, "allOf")
        && !parts.iter().all(|p| satisfies(p, value))
    {
        return false;
    }
    if let Some(Value::Array(parts)) = get(condition, "anyOf")
        && !parts.iter().any(|p| satisfies(p, value))
    {
        return false;
    }
    if let Some(not) = get(condition, "not")
        && satisfies(not, value)
    {
        return false;
    }
    true
}

/// The most schemas a place is read by.
const SCHEMAS: usize = 100;

/// The schemas a value at the path may follow: one, each branch of a choice, each part of an
/// `allOf`, and a conditional's `then` or `else`, decided against the document when it is given.
pub(crate) fn schemas_at<'a>(schema: &'a Value, path: &[String], document: Option<&Value>) -> Vec<Followed<'a>> {
    let mut current = Vec::new();
    let mut held = document.map(Some);
    expand(schema, held, schema, &mut current, 0);
    for part in path {
        held = held.map(|held| value_at(held?, std::slice::from_ref(part)));
        let mut next = Vec::new();
        for picked in current.iter().filter_map(|each| step(each, part)) {
            expand(picked, held, schema, &mut next, 0);
        }
        current = next;
    }
    current
}

/// Adds a schema and those it brings along at its place, `held` being what a document given has there; one
/// already there is passed over, so a schema that leads back to itself ends.
fn expand<'a>(each: &'a Value, held: Option<Option<&Value>>, root: &'a Value, out: &mut Vec<Followed<'a>>, depth: u32) {
    if depth > 12 || out.len() == SCHEMAS {
        return;
    }
    let followed = Followed::new(each, root);
    if out.iter().any(|one| one.same(&followed)) {
        return;
    }
    let parts = ["anyOf", "oneOf", "allOf"].map(|key| followed.get(key).and_then(Value::as_array));
    let mut next: Vec<&'a Value> = parts.into_iter().flatten().flatten().take(SCHEMAS).collect();
    if let Some(test) = followed.get("if").filter(|test| test.is_object()) {
        let holds = held.map(|held| satisfies(test, held));
        for (key, other) in [("then", Some(false)), ("else", Some(true))] {
            if holds != other {
                next.extend(followed.get(key).filter(|one| one.is_object()));
            }
        }
    }
    out.push(followed);
    for one in next {
        expand(one, held, root, out, depth + 1);
    }
}

/// The schema of an object's key or a list's item.
fn step<'a>(schema: &Followed<'a>, part: &str) -> Option<&'a Value> {
    if let Ok(index) = part.parse::<usize>()
        && (schema.get("items").is_some() || schema.get("prefixItems").is_some())
    {
        let prefix = schema.get("prefixItems").and_then(|p| p.get(index));
        return prefix.or_else(|| schema.get("items"));
    }
    schema
        .get("properties")
        .and_then(|properties| properties.get(part))
        .or_else(|| schema.get("additionalProperties").filter(|one| one.is_object()))
}
