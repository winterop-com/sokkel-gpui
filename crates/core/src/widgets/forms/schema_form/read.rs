//! Reads a JSON Schema for a form, after sokkel-ui's `schema/read.ts` and `schema/issues.ts`. It gives the schema of a
//! field and the kind of its control. It also gives the first value of a form, and the place of a value in a document.

use serde_json::{Map, Value};

use crate::widgets::chat::code::check::literal;
use crate::widgets::chat::code::regex::Regex;
use crate::widgets::chat::code::schema::{self, get, resolve, value_at};

/// A schema's string key.
pub(crate) fn text<'a>(schema: &'a Value, key: &str) -> Option<&'a str> {
    get(schema, key).and_then(Value::as_str)
}

/// Whether a schema's key is `true`.
pub(crate) fn flag(schema: &Value, key: &str) -> bool {
    get(schema, key) == Some(&Value::Bool(true))
}

/// The names of the properties an object must have.
pub(crate) fn required(schema: &Value) -> Vec<String> {
    let names = get(schema, "required").and_then(Value::as_array);
    names
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// The value with the one at a path replaced; `None` takes the key out of its object, and leaves
/// a list's item empty (`null`), as an unset item.
pub(crate) fn set_at(value: &mut Value, path: &[String], next: Option<Value>) {
    let Some((head, rest)) = path.split_first() else {
        *value = next.unwrap_or(Value::Null);
        return;
    };
    if let Value::Array(list) = value
        && let Ok(index) = head.parse::<usize>()
    {
        while list.len() <= index {
            list.push(Value::Null);
        }
        if rest.is_empty() {
            list[index] = next.unwrap_or(Value::Null);
        } else {
            set_at(&mut list[index], rest, next);
        }
        return;
    }
    if !value.is_object() {
        *value = Value::Object(Map::new());
    }
    let Value::Object(map) = value else { return };
    if rest.is_empty() {
        match next {
            // taken out where it stood, so the keys after it keep their order
            None => {
                map.shift_remove(head);
            }
            Some(next) => {
                map.insert(head.clone(), next);
            }
        }
    } else {
        let child = map.entry(head.clone()).or_insert(Value::Null);
        set_at(child, rest, next);
    }
}

/// Whether a value counts as given: there, not `null`, and not an empty string.
pub(crate) fn given(value: Option<&Value>) -> bool {
    matches!(value, Some(v) if !v.is_null() && v.as_str() != Some(""))
}

/// A value as a field shows it in words: a string as it is, anything else as JSON.
pub(crate) fn shown(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => literal(other),
    }
}

/// A number as a JSON value: whole numbers as integers, so 3 is written `3`, not `3.0`.
pub(crate) fn number_value(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        Value::from(n as i64)
    } else {
        serde_json::Number::from_f64(n).map_or(Value::Null, Value::Number)
    }
}

/// The schema's types without `null`, and whether `null` is allowed, by `type` or by a branch of
/// `anyOf` or `oneOf` that is `{type: null}`.
pub(crate) fn types(schema: &Value) -> (Vec<String>, bool) {
    let all: Vec<String> = match get(schema, "type") {
        Some(Value::String(t)) => vec![t.clone()],
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        _ => Vec::new(),
    };
    let is_null = |v: &Value| text(v, "type") == Some("null");
    let variants = ["anyOf", "oneOf"]
        .iter()
        .filter_map(|k| get(schema, k).and_then(Value::as_array))
        .flatten()
        .any(is_null);
    let nullable = all.iter().any(|t| t == "null") || variants;
    (all.into_iter().filter(|t| t != "null").collect(), nullable)
}

/// The schema a field is drawn from: its `$ref` followed and `allOf` merged, and
/// `anyOf: [X, {type: null}]`, the shape a nullable field is often written in, read as X.
pub(crate) fn field_schema(schema: &Value, root: &Value) -> Value {
    let resolved = resolve(schema, root).into_owned();
    let Some(variants) = get(&resolved, "anyOf")
        .or_else(|| get(&resolved, "oneOf"))
        .and_then(Value::as_array)
    else {
        return resolved;
    };
    let real: Vec<&Value> = variants.iter().filter(|v| text(v, "type") != Some("null")).collect();
    if real.len() != 1 {
        return resolved;
    }
    let mut merged = resolve(real[0], root).into_owned();
    let Some(merged) = merged.as_object_mut() else {
        return resolved;
    };
    if let Some(own) = resolved.as_object() {
        for (key, value) in own {
            if key != "anyOf" && key != "oneOf" {
                merged.insert(key.clone(), value.clone());
            }
        }
    }
    Value::Object(std::mem::take(merged))
}

/// The references a field's schema is read through: its own, and those of the parts and the one
/// branch it is merged from.
pub(crate) fn references(schema: &Value) -> Vec<String> {
    let parts = ["allOf", "anyOf", "oneOf"]
        .iter()
        .filter_map(|key| get(schema, key).and_then(Value::as_array))
        .flatten();
    let all = std::iter::once(schema).chain(parts);
    all.filter_map(schema::reference).map(str::to_owned).collect()
}

/// A built-in widget a field can be drawn with in place of the form's own control, as the web's
/// `SchemaWidget`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SchemaWidget {
    Vector,
    Color,
    /// An editable `SliderField` from `minimum` to `maximum`.
    Slider,
    Reference,
}

/// How many numbers a vector holds: a list of numbers whose `minItems` and `maxItems` are one
/// length from 2 to 4, as the web's `vectorLength`.
pub(crate) fn vector_length(at: &Value, root: &Value) -> Option<usize> {
    let items = get(at, "items")?;
    let item = types(&field_schema(items, root)).0;
    if item.len() != 1 || !matches!(item[0].as_str(), "number" | "integer") {
        return None;
    }
    let length = get(at, "minItems").and_then(Value::as_u64)?;
    (get(at, "maxItems").and_then(Value::as_u64) == Some(length) && (2..=4).contains(&length))
        .then_some(length as usize)
}

/// The built-in widget a field is drawn with, by its schema, or `None` for the form's own control,
/// as the web's `widgetOf`: `x-widget` names one where the schema fits it (a vector needs that
/// list, a color or a reference a string without an `enum`, a slider a number or an integer with
/// `minimum` and `maximum`); without it, a list of two to four
/// numbers of one length is a vector, and a string of `format: "color"` a color.
pub(crate) fn widget_of(at: &Value, root: &Value) -> Option<SchemaWidget> {
    let main = types(at).0;
    let one = (main.len() == 1).then(|| main[0].as_str());
    let fits = |widget: SchemaWidget| match widget {
        SchemaWidget::Vector => one == Some("array") && vector_length(at, root).is_some(),
        SchemaWidget::Slider => {
            matches!(one, Some("number" | "integer")) && get(at, "minimum").is_some() && get(at, "maximum").is_some()
        }
        _ => one == Some("string") && get(at, "enum").is_none(),
    };
    if let Some(asked) = get(at, "x-widget") {
        let widget = match asked.as_str() {
            Some("vector") => SchemaWidget::Vector,
            Some("color") => SchemaWidget::Color,
            Some("slider") => SchemaWidget::Slider,
            Some("reference") => SchemaWidget::Reference,
            _ => return None,
        };
        return fits(widget).then_some(widget);
    }
    if fits(SchemaWidget::Vector) {
        return Some(SchemaWidget::Vector);
    }
    (text(at, "format") == Some("color") && fits(SchemaWidget::Color)).then_some(SchemaWidget::Color)
}

/// The kinds a reference field takes, from `x-accept` (one kind or a list), or `None` for every
/// kind, as the web's `acceptOf`.
pub(crate) fn accept_of(at: &Value) -> Option<Vec<String>> {
    match get(at, "x-accept")? {
        Value::String(kind) => Some(vec![kind.clone()]),
        Value::Array(kinds) => Some(kinds.iter().filter_map(Value::as_str).map(str::to_owned).collect()),
        _ => None,
    }
}

/// Whether a color field carries its alpha (`#rrggbbaa`): `x-alpha` says so, else a `pattern` that
/// takes eight hex digits.
pub(crate) fn color_alpha(at: &Value) -> bool {
    if let Some(Value::Bool(alpha)) = get(at, "x-alpha") {
        return *alpha;
    }
    let pattern = text(at, "pattern").and_then(|pattern| Regex::new(pattern, false));
    pattern.is_some_and(|pattern| pattern.is_match("#00000000") == Some(true))
}

const SCALARS: [&str; 4] = ["integer", "number", "boolean", "string"];

/// The scalar types a field takes when it takes more than one and nothing else, as `anyOf` of
/// `{type: string}` and `{type: integer}` with no `type` of its own, or `type: [string, integer]`;
/// `None` for any other field. `null` is left out.
pub(crate) fn scalar_union(schema: &Value, root: &Value) -> Option<Vec<String>> {
    let variants = get(schema, "anyOf")
        .or_else(|| get(schema, "oneOf"))
        .and_then(Value::as_array);
    if get(schema, "enum").is_some() || (variants.is_some() && get(schema, "type").is_some()) {
        return None;
    }
    let branches: Vec<Value> = variants.cloned().unwrap_or_else(|| vec![schema.clone()]);
    let mut kinds: Vec<String> = Vec::new();
    for branch in &branches {
        let at = resolve(branch, root);
        // a branch of set values counts as their types: `30` or `"none"`
        let values = get(&at, "const")
            .map(|c| vec![c.clone()])
            .or_else(|| get(&at, "enum").and_then(Value::as_array).cloned());
        let found: Vec<String> = match values {
            Some(values) => values
                .iter()
                .filter(|v| !v.is_null())
                .map(|v| {
                    match v {
                        Value::String(_) => "string",
                        Value::Bool(_) => "boolean",
                        Value::Number(_) => "number",
                        _ => "object",
                    }
                    .to_owned()
                })
                .collect(),
            None => types(&at).0,
        };
        for kind in found {
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
        }
    }
    (kinds.len() > 1 && kinds.iter().all(|k| SCALARS.contains(&k.as_str()))).then_some(kinds)
}

/// Whether text reads as a decimal number: digits with a point and an exponent, a sign before.
fn decimal(text: &str) -> bool {
    let body = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (mantissa, exponent) = match body.find(['e', 'E']) {
        Some(at) => (&body[..at], Some(&body[at + 1..])),
        None => (body, None),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    let mantissa_ok = digits(whole) && digits(fraction) && !(whole.is_empty() && fraction.is_empty());
    let exponent_ok = exponent.is_none_or(|e| {
        let e = e.strip_prefix(['+', '-']).unwrap_or(e);
        !e.is_empty() && digits(e)
    });
    mantissa_ok && exponent_ok
}

/// Text typed for a field that takes several scalar types, read as the narrowest it parses as: an
/// integer, then a number, then true or false, else the text itself; `None` for nothing typed.
pub(crate) fn read_scalar(text: &str, allowed: &[String]) -> Option<Value> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let takes = |kind: &str| allowed.iter().any(|a| a == kind);
    let body = trimmed.strip_prefix(['+', '-']).unwrap_or(trimmed);
    if takes("integer") && !body.is_empty() && body.bytes().all(|b| b.is_ascii_digit()) {
        return trimmed.parse::<f64>().ok().map(number_value);
    }
    if takes("number") && decimal(trimmed) {
        return trimmed.parse::<f64>().ok().map(number_value);
    }
    if takes("boolean") && (trimmed == "true" || trimmed == "false") {
        return Some(Value::Bool(trimmed == "true"));
    }
    Some(Value::String(text.to_owned()))
}

/// The first value of a form, with every nested object in place. It also has the schema defaults that a field cannot
/// show itself: the default of an object or a list, and of a required field.
///
/// An optional field with a plain default has no value, and shows the default as the value that applies. A required
/// boolean without a default, and a boolean item of a list, start as false, as their switch shows. An object that
/// contains itself is left out at the place where it would start again.
pub fn initial_value(schema: &Value) -> Value {
    initial(schema, schema, true).unwrap_or(Value::Null)
}

pub(crate) fn initial(schema: &Value, root: &Value, keep: bool) -> Option<Value> {
    let mut start = Start {
        root,
        following: match std::ptr::eq(schema, root) {
            true => vec!["#".into()],
            false => Vec::new(),
        },
        depth: 0,
        objects: 0,
    };
    start.of(schema, keep)
}

/// The most objects a value starts with, and how deep they stand in each other: a schema can double
/// at each step.
const OBJECTS: usize = 500;
const DEEP: usize = 24;

struct Start<'a> {
    root: &'a Value,
    /// The references on the way down here.
    following: Vec<String>,
    depth: usize,
    objects: usize,
}

impl Start<'_> {
    fn of(&mut self, schema: &Value, keep: bool) -> Option<Value> {
        let names = references(schema);
        if names.iter().any(|name| self.following.contains(name)) {
            return None;
        }
        let before = self.following.len();
        self.following.extend(names);
        let value = self.opened(schema, keep);
        self.following.truncate(before);
        value
    }

    fn opened(&mut self, schema: &Value, keep: bool) -> Option<Value> {
        let root = self.root;
        let at = field_schema(schema, root);
        if let Some(default) = get(&at, "default")
            && (keep || default.is_object() || default.is_array())
        {
            return Some(default.clone());
        }
        if let Some(constant) = get(&at, "const") {
            return Some(constant.clone());
        }
        if let Some(Value::Object(properties)) = get(&at, "properties") {
            if self.objects == OBJECTS || self.depth == DEEP {
                return None;
            }
            self.objects += 1;
            self.depth += 1;
            let required = required(&at);
            let mut out = Map::new();
            for (key, child) in properties {
                if let Some(value) = self.of(child, required.contains(key)) {
                    out.insert(key.clone(), value);
                }
            }
            self.depth -= 1;
            return Some(Value::Object(out));
        }
        let main = types(&at).0;
        if main.first().map(String::as_str) == Some("array") {
            let length = match widget_of(&at, root) {
                Some(SchemaWidget::Vector) => vector_length(&at, root).unwrap_or(0),
                _ => 0,
            };
            return Some(Value::Array(vec![Value::from(0); length]));
        }
        // a required switch reads off, so it starts as false rather than unset
        if keep && main.len() == 1 && main[0] == "boolean" && get(&at, "enum").is_none() {
            return Some(Value::Bool(false));
        }
        None
    }
}

/// What a list's new or emptied item holds: its initial value, else `""` for a plain string, so a
/// list never holds nothing where a string goes. A number or a choice without a default stays unset.
pub(crate) fn blank_item(items: &Value, root: &Value) -> Option<Value> {
    if let Some(start) = initial(items, root, true) {
        return Some(start);
    }
    let at = field_schema(items, root);
    let main = types(&at).0;
    (main.len() == 1 && main[0] == "string" && get(&at, "enum").is_none() && scalar_union(&at, root).is_none())
        .then(|| Value::String(String::new()))
}

/// The kind of control a field takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Its properties in a fieldset.
    Object,
    /// A list of objects, each a box of fields.
    Records,
    /// A list of scalars, each a control.
    List,
    /// A set of choices, a checkbox each.
    Choices,
    /// An object of any keys whose values are each one scalar: a key and a value per row.
    Map,
    Enum,
    Boolean,
    Number,
    /// A choice of scalar types in one text box.
    Scalars,
    Text,
    LongText,
    /// Anything else, edited as JSON.
    Json,
}

pub(crate) fn kind_of(at: &Value, root: &Value) -> Kind {
    kind_within(at, root, 0)
}

fn kind_within(at: &Value, root: &Value, depth: usize) -> Kind {
    // a list of itself, or of lists as deep, is edited as JSON
    if depth == 4 {
        return Kind::Json;
    }
    let main = types(at).0;
    let first = main.first().map(String::as_str);
    if get(at, "properties").is_some() {
        return Kind::Object;
    }
    if first == Some("array")
        && let Some(items) = get(at, "items")
    {
        let items = field_schema(items, root);
        if get(&items, "enum").is_some() {
            return Kind::Choices;
        }
        if get(&items, "properties").is_some() {
            return Kind::Records;
        }
        return match kind_within(&items, root, depth + 1) {
            Kind::Json | Kind::Object | Kind::Map => Kind::Json,
            _ => Kind::List,
        };
    }
    // an object of any keys whose values are each one scalar, such as headers or environment variables
    if let Some(extra @ Value::Object(_)) = get(at, "additionalProperties")
        && (main.is_empty() || first == Some("object"))
    {
        return match kind_within(&field_schema(extra, root), root, depth + 1) {
            Kind::Enum | Kind::Boolean | Kind::Number | Kind::Scalars | Kind::Text => Kind::Map,
            _ => Kind::Json,
        };
    }
    if get(at, "enum").is_some() {
        return Kind::Enum;
    }
    if scalar_union(at, root).is_some() {
        return Kind::Scalars;
    }
    if main.len() > 1 {
        return Kind::Json;
    }
    match first {
        Some("boolean") => Kind::Boolean,
        Some("number" | "integer") => Kind::Number,
        Some("string") => {
            let long = get(at, "maxLength").and_then(Value::as_u64).unwrap_or(0) > 200
                || text(at, "format") == Some("markdown")
                || get(at, "contentMediaType").is_some();
            if long { Kind::LongText } else { Kind::Text }
        }
        _ => Kind::Json,
    }
}

/// Whether a field takes half a row: numbers, choices, switches, dates and short text.
pub(crate) fn short(at: &Value, kind: Kind) -> bool {
    match kind {
        Kind::Number | Kind::Enum | Kind::Boolean | Kind::Scalars => true,
        Kind::Text => {
            matches!(text(at, "format"), Some("date" | "email"))
                || get(at, "maxLength").and_then(Value::as_u64).is_some_and(|n| n <= 64)
                || get(at, "pattern").is_some()
        }
        _ => false,
    }
}

/// The schema default an unset field shows as what applies, or `None` when it has none to show.
pub(crate) fn shown_default<'a>(at: &'a Value, value: Option<&Value>) -> Option<&'a Value> {
    if value.is_some_and(|v| !v.is_null()) {
        return None;
    }
    get(at, "default").filter(|d| !d.is_null())
}

/// Whether the form's own control shows an unset field's default in its place, so it need not be
/// said again under it.
pub(crate) fn shows_default(at: &Value, kind: Kind, value: Option<&Value>) -> bool {
    shown_default(at, value).is_some()
        && !flag(at, "writeOnly")
        && matches!(
            kind,
            Kind::Enum | Kind::Number | Kind::LongText | Kind::Scalars | Kind::Text
        )
}

/// A select's empty choice, which unsets the field.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Unset {
    /// Back to the schema default, which then shows.
    Default(String),
    None,
}

/// The empty choice an enum's select offers, or `None` where it must hold a value.
pub(crate) fn unset_choice(at: &Value, required: bool) -> Option<Unset> {
    let fallback = get(at, "default").filter(|d| !d.is_null());
    if let Some(fallback) = fallback.filter(|_| !required) {
        return Some(Unset::Default(shown(fallback)));
    }
    (types(at).1 || get(at, "default").is_none()).then_some(Unset::None)
}

/// Where a place stands in the order the fields are drawn: its step in each object down to it.
pub(crate) fn rank(schema: &Value, value: &Value, path: &[String]) -> Vec<usize> {
    let mut at = field_schema(schema, schema);
    let mut here = Some(value);
    let mut out = Vec::new();
    for (depth, part) in path.iter().enumerate() {
        let place = |map: Option<&Value>| map.and_then(Value::as_object)?.keys().position(|key| key == part);
        let step = place(get(&at, "properties"))
            .or_else(|| part.parse().ok())
            .or_else(|| place(here));
        out.push(step.unwrap_or(usize::MAX));
        at = schema_at(schema, &path[..=depth], schema);
        here = here.and_then(|value| value_at(value, std::slice::from_ref(part)));
    }
    out
}

/// The schema that describes the value at a path.
pub(crate) fn schema_at(schema: &Value, path: &[String], root: &Value) -> Value {
    let mut at = field_schema(schema, root);
    for part in path {
        let index = part.parse::<usize>().is_ok() && get(&at, "items").is_some();
        let next = if index {
            get(&at, "items").cloned()
        } else {
            get(&at, "properties")
                .and_then(|p| p.get(part))
                .cloned()
                .or_else(|| get(&at, "additionalProperties").filter(|a| a.is_object()).cloned())
        };
        let Some(next) = next else {
            return Value::Object(Map::new());
        };
        at = field_schema(&next, root);
    }
    at
}

/// A field's name from its schema's title down the path, or its key when the schema gives none.
pub(crate) fn title_at(schema: &Value, path: &[String]) -> String {
    let at = schema_at(schema, path, schema);
    text(&at, "title")
        .map(str::to_owned)
        .unwrap_or_else(|| path.last().cloned().unwrap_or_default())
}

/// The label a field is drawn with: its title, else its key; the key beside a title that does not
/// already say it.
pub(crate) fn label_of(at: &Value, name: &str) -> (String, Option<String>) {
    let Some(title) = text(at, "title") else {
        return (name.to_owned(), None);
    };
    let plain = |s: &str| -> String { s.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect() };
    let hint = (plain(title) != plain(name)).then(|| name.to_owned());
    (title.to_owned(), hint)
}

/// A read-only schema's own properties marked read-only too, so a locked object or item locks what
/// it holds.
pub(crate) fn lock(schema: &Value) -> Value {
    let mut out = schema.as_object().cloned().unwrap_or_default();
    out.insert("readOnly".into(), Value::Bool(true));
    if let Some(Value::Object(properties)) = out.get_mut("properties") {
        for child in properties.values_mut() {
            if let Value::Object(child) = child {
                child.insert("readOnly".into(), Value::Bool(true));
            } else {
                *child = serde_json::json!({ "readOnly": true });
            }
        }
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::widgets::chat::code::document::path_of;

    fn kinds(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn a_choice_of_scalar_types_is_told_from_other_choices() {
        let root = json!({});
        let union = |s: Value| scalar_union(&s, &root);
        assert_eq!(
            union(json!({"anyOf": [{"type": "string"}, {"type": "integer"}]})),
            Some(kinds(&["string", "integer"]))
        );
        assert_eq!(
            union(json!({"type": ["integer", "boolean", "null"]})),
            Some(kinds(&["integer", "boolean"]))
        );
        assert_eq!(
            union(json!({"anyOf": [{"type": "integer"}, {"enum": ["none"]}]})),
            Some(kinds(&["integer", "string"]))
        );
        assert_eq!(union(json!({"anyOf": [{"type": "string"}, {"type": "object"}]})), None);
        assert_eq!(
            union(json!({"anyOf": [{"type": "string"}, {"type": "string", "pattern": "^a"}]})),
            None
        );
        assert_eq!(
            union(json!({"type": "string", "anyOf": [{"minLength": 1}, {"maxLength": 0}]})),
            None
        );
    }

    #[test]
    fn typed_text_reads_as_the_narrowest_type_it_parses_as() {
        let sizes = kinds(&["string", "integer"]);
        assert_eq!(read_scalar("16384", &sizes), Some(json!(16384)));
        assert_eq!(read_scalar("16KB", &sizes), Some(json!("16KB")));
        assert_eq!(read_scalar("1.5", &sizes), Some(json!("1.5")));
        assert_eq!(read_scalar("1.5", &kinds(&["string", "number"])), Some(json!(1.5)));
        assert_eq!(read_scalar("true", &kinds(&["string", "boolean"])), Some(json!(true)));
        assert_eq!(read_scalar("true", &sizes), Some(json!("true")));
        assert_eq!(read_scalar("  ", &sizes), None);
    }

    #[test]
    fn a_field_left_at_its_default_is_left_out_unless_it_is_required() {
        let schema = json!({
            "type": "object",
            "required": ["code"],
            "properties": {
                "code": {"type": "string", "default": "nightly-export"},
                "priority": {"type": "string", "enum": ["low", "normal", "high"], "default": "normal"},
                "region": {"type": "string", "default": "europe"},
                "retries": {"type": "integer", "default": 3},
                "paused": {"type": "boolean", "default": true},
                "note": {"type": ["string", "null"], "default": null}
            }
        });
        assert_eq!(initial_value(&schema), json!({"code": "nightly-export"}));
    }

    #[test]
    fn a_required_boolean_without_a_default_starts_as_false() {
        let schema = json!({
            "type": "object",
            "required": ["paused"],
            "properties": {"paused": {"type": "boolean"}, "notify": {"type": "boolean"}}
        });
        assert_eq!(initial_value(&schema), json!({"paused": false}));
        assert_eq!(initial_value(&json!({"type": "boolean"})), json!(false));
        let vector = json!({"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3});
        assert_eq!(initial_value(&vector), json!([0, 0, 0]));
    }

    #[test]
    fn a_schema_that_holds_itself_starts_once() {
        let node = json!({"properties": {
            "name": {"type": "string"},
            "parent": {"$ref": "#/$defs/node"},
            "next": {"anyOf": [{"$ref": "#/$defs/node"}, {"type": "null"}]},
            "children": {"type": "array", "items": {"$ref": "#/$defs/node"}}
        }});
        let schema = json!({"$ref": "#/$defs/node", "$defs": {"node": node}});
        assert_eq!(initial_value(&schema), json!({"children": []}));
        let item = &schema["$defs"]["node"]["properties"]["children"]["items"];
        assert_eq!(blank_item(item, &schema), Some(json!({"children": []})));
        let own = json!({"properties": {"parent": {"$ref": "#"}}});
        assert_eq!(initial_value(&own), json!({}));
        let list = json!({"type": "array", "items": {"$ref": "#"}});
        assert_eq!(kind_of(&list, &list), Kind::Json);
    }

    #[test]
    fn a_schema_that_doubles_at_each_step_starts_with_a_bounded_value() {
        let mut names = serde_json::Map::new();
        for n in 0..40 {
            let next = json!({"$ref": format!("#/$defs/s{}", n + 1)});
            names.insert(format!("s{n}"), json!({"properties": {"a": next, "b": next}}));
        }
        let schema = json!({"$ref": "#/$defs/s0", "$defs": names});
        assert!(initial_value(&schema).to_string().len() < 10_000);
    }

    #[test]
    fn a_color_carries_its_alpha_when_its_schema_says_so() {
        assert!(color_alpha(&json!({"x-alpha": true, "pattern": "^#[0-9a-f]{6}$"})));
        assert!(color_alpha(&json!({"pattern": "^#[0-9a-f]{8}$"})));
        assert!(!color_alpha(&json!({"pattern": "^#[0-9a-f]{6}$"})));
        assert!(!color_alpha(&json!({})));
    }

    #[test]
    fn a_key_an_object_already_has_is_a_key_like_any_other() {
        let schema = json!({
            "type": "object",
            "required": ["__proto__"],
            "properties": {"__proto__": {"type": "string", "default": "x"}}
        });
        assert_eq!(
            serde_json::to_string(&initial_value(&schema)).unwrap(),
            r#"{"__proto__":"x"}"#
        );
    }

    #[test]
    fn an_empty_row_in_a_list_of_text_holds_an_empty_string() {
        let root = json!({});
        assert_eq!(blank_item(&json!({"type": "string"}), &root), Some(json!("")));
        assert_eq!(
            blank_item(&json!({"type": "string", "default": "harbor"}), &root),
            Some(json!("harbor"))
        );
        assert_eq!(blank_item(&json!({"type": "boolean"}), &root), Some(json!(false)));
        assert_eq!(blank_item(&json!({"type": "integer"}), &root), None);
    }

    #[test]
    fn a_select_offers_a_choice_back_to_its_default_while_it_is_optional() {
        let method = json!({"type": "string", "enum": ["GET", "POST"], "default": "GET"});
        assert_eq!(unset_choice(&method, false), Some(Unset::Default("GET".into())));
        assert_eq!(unset_choice(&method, true), None);
        let size = json!({"type": "integer", "enum": [1, 2], "default": 2});
        assert_eq!(unset_choice(&size, false), Some(Unset::Default("2".into())));
        assert_eq!(
            unset_choice(&json!({"enum": ["GET", "POST"]}), false),
            Some(Unset::None)
        );
        let nullable = json!({"type": ["string", "null"], "enum": ["GET", null], "default": null});
        assert_eq!(unset_choice(&nullable, false), Some(Unset::None));
    }

    #[test]
    fn fields_take_the_kind_of_control_the_web_gives_them() {
        let root = json!({});
        let kind = |s: Value| kind_of(&field_schema(&s, &root), &root);
        assert_eq!(kind(json!({"type": "string"})), Kind::Text);
        assert_eq!(kind(json!({"type": "string", "maxLength": 500})), Kind::LongText);
        assert_eq!(kind(json!({"enum": ["a", "b"]})), Kind::Enum);
        assert_eq!(kind(json!({"type": "integer"})), Kind::Number);
        assert_eq!(kind(json!({"type": "boolean"})), Kind::Boolean);
        assert_eq!(
            kind(json!({"anyOf": [{"type": "integer"}, {"type": "null"}]})),
            Kind::Number
        );
        assert_eq!(kind(json!({"type": "array", "items": {"type": "string"}})), Kind::List);
        assert_eq!(kind(json!({"type": "array", "items": {"enum": ["a"]}})), Kind::Choices);
        assert_eq!(
            kind(json!({"type": "array", "items": {"type": "object", "properties": {}}})),
            Kind::Records
        );
        assert_eq!(
            kind(json!({"type": "object", "additionalProperties": {"type": "integer"}})),
            Kind::Map
        );
        assert_eq!(
            kind(json!({"type": "object", "additionalProperties": {"type": "object", "properties": {"a": {}}}})),
            Kind::Json
        );
        assert_eq!(
            kind(json!({"anyOf": [{"type": "string"}, {"type": "object"}]})),
            Kind::Json
        );
    }

    #[test]
    fn places_are_ordered_as_the_fields_are_drawn() {
        let schema = json!({"properties": {
            "name": {"type": "string"},
            "env": {"additionalProperties": {"type": "string"}},
            "steps": {"items": {"properties": {"run": {}, "at": {}}}}
        }});
        let value = json!({"steps": [{}, {}], "env": {"B": "", "A": ""}});
        let mut places = ["/steps/1/at", "/env/A", "/steps/1/run", "/steps", "/env/B", "/name", ""];
        places.sort_by_key(|at| rank(&schema, &value, &path_of(at)));
        assert_eq!(
            places,
            ["", "/name", "/env/B", "/env/A", "/steps", "/steps/1/run", "/steps/1/at"]
        );
    }

    #[test]
    fn a_value_is_set_and_unset_at_its_path() {
        let mut value = json!({"code": "x", "tags": ["a"]});
        set_at(&mut value, &["owner".into(), "name".into()], Some(json!("ada")));
        set_at(&mut value, &["tags".into(), "1".into()], Some(json!("b")));
        set_at(&mut value, &["code".into()], None);
        assert_eq!(value, json!({"tags": ["a", "b"], "owner": {"name": "ada"}}));
    }
}
