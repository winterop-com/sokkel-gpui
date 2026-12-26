//! The words that a schema gives while the user writes a JSON or YAML document. This file finds the place of the caret
//! in the structure, and the keys and values that the schema allows there. It also finds the description of a key on
//! hover.

use std::borrow::Cow;

use serde_json::Value;

use super::super::CompletionKind;
use super::check::{Say, literal};
use super::document::{ReadDocument, YamlVersion, parse_string, path_of, yaml_scalar};
use super::schema::{get, resolve, same, schemas_at, type_label, types_of};

/// Where the caret is in the document's structure: the path to the object or list it is in, and
/// whether it is at a key or a value.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Slot {
    pub path: Vec<String>,
    pub at_key: bool,
    pub key: Option<String>,
    pub from: usize,
    pub quoted: bool,
}

enum Frame {
    Object { key: Option<String>, at_key: bool },
    Array(usize),
}

/// The slot at a position in JSON, read by scanning the text before it.
pub(crate) fn json_slot(source: &str, pos: usize) -> Option<Slot> {
    let b = source.as_bytes();
    let mut stack: Vec<Frame> = Vec::new();
    let mut string_start: Option<usize> = None;
    let mut i = 0;
    while i < pos {
        let c = b[i];
        if let Some(start) = string_start {
            if c == b'\\' {
                i += 1;
            } else if c == b'"' {
                if let Some(Frame::Object { key, at_key: true }) = stack.last_mut() {
                    *key = Some(parse_string(&source[start..=i]));
                }
                string_start = None;
            }
            i += 1;
            continue;
        }
        match c {
            b'"' => string_start = Some(i),
            b'{' => stack.push(Frame::Object {
                key: None,
                at_key: true,
            }),
            b'[' => stack.push(Frame::Array(0)),
            b'}' | b']' => {
                stack.pop();
            }
            b':' => {
                if let Some(Frame::Object { at_key, .. }) = stack.last_mut() {
                    *at_key = false;
                }
            }
            b',' => match stack.last_mut() {
                Some(Frame::Object { key, at_key }) => {
                    *at_key = true;
                    *key = None;
                }
                Some(Frame::Array(index)) => *index += 1,
                None => {}
            },
            _ => {}
        }
        i += 1;
    }
    let top = stack.last()?;
    let path: Vec<String> = stack[..stack.len() - 1]
        .iter()
        .map(|f| match f {
            Frame::Object { key, .. } => key.clone().unwrap_or_default(),
            Frame::Array(i) => i.to_string(),
        })
        .collect();
    let quoted = string_start.is_some();
    let from = match string_start {
        Some(s) => s + 1,
        None => {
            let before = &source[..pos];
            pos - (before.len()
                - before
                    .trim_end_matches(|c: char| c.is_alphanumeric() || c == '_' || c == '-')
                    .len())
        }
    };
    Some(match top {
        Frame::Array(index) => Slot {
            path: with(&path, index.to_string()),
            at_key: false,
            key: None,
            from,
            quoted,
        },
        Frame::Object { at_key: true, .. } => Slot {
            path,
            at_key: true,
            key: None,
            from,
            quoted,
        },
        Frame::Object { key, .. } => Slot {
            path,
            at_key: false,
            key: key.clone(),
            from,
            quoted,
        },
    })
}

struct YamlLine {
    dashes: Vec<usize>,
    key: Option<(String, usize, bool)>,
    content: usize,
}

/// The columns a YAML line opens: its dashes and its key, each with the column it starts at.
fn yaml_line(line: &str) -> YamlLine {
    let mut dashes = Vec::new();
    let mut column = line.len() - line.trim_start_matches(' ').len();
    loop {
        let rest = &line[column..];
        if rest.starts_with('-') && (rest.len() == 1 || rest[1..].starts_with(' ')) {
            dashes.push(column);
            column += 1 + (rest[1..].len() - rest[1..].trim_start_matches(' ').len());
        } else {
            break;
        }
    }
    let rest = &line[column..];
    let key = super::document::key_end(rest).map(|end| {
        let raw = &rest[..end];
        let name = if raw.starts_with('"') {
            parse_string(raw)
        } else {
            raw.trim_matches('\'').to_owned()
        };
        let after = &rest[end..];
        let after = after[after.find(':').map_or(after.len(), |c| c + 1)..].to_owned();
        let after = after.split(" #").next().unwrap_or("").trim().to_owned();
        (name, column, after.is_empty() || after.starts_with('#'))
    });
    YamlLine {
        dashes,
        key,
        content: column,
    }
}

fn text_lines(text: &str) -> Vec<(usize, &str)> {
    let mut offset = 0;
    text.split('\n')
        .map(|l| {
            let at = offset;
            offset += l.len() + 1;
            (at, l)
        })
        .collect()
}

fn skip_line(line: &str) -> bool {
    line.trim().is_empty() || line.trim_start().starts_with('#')
}

fn items_before(lines: &[(usize, &str)], number: usize, column: usize) -> usize {
    let mut count = 0;
    for (_, text) in lines[..number].iter().rev() {
        if skip_line(text) {
            continue;
        }
        let parsed = yaml_line(text);
        let start = parsed.dashes.first().copied().unwrap_or(parsed.content);
        if start < column {
            break;
        }
        if parsed.dashes.first() == Some(&column) {
            count += 1;
        }
    }
    count
}

/// The slot at a position in YAML, read from the indentation of the lines above it.
pub(crate) fn yaml_slot(text: &str, pos: usize) -> Slot {
    let lines = text_lines(text);
    let number = lines.iter().rposition(|(at, _)| *at <= pos).unwrap_or(0);
    let (line_from, _) = lines[number];
    let before = &text[line_from..pos];
    let here = yaml_line(before);
    let word = before.len() - before.trim_end_matches(|c: char| !c.is_whitespace() && c != ':').len();
    let from = pos - word;
    let mut tail: Vec<String> = Vec::new();
    for (i, dash) in here.dashes.iter().enumerate() {
        tail.push(if i == 0 {
            items_before(&lines, number, *dash).to_string()
        } else {
            "0".into()
        });
    }
    let mut target = here.dashes.first().copied().unwrap_or(here.content);
    let mut path: Vec<Vec<String>> = Vec::new();
    for n in (0..number).rev() {
        if target == 0 {
            break;
        }
        let above = lines[n].1;
        if skip_line(above) {
            continue;
        }
        let parsed = yaml_line(above);
        let mut found: Vec<String> = Vec::new();
        if let Some((name, column, open)) = &parsed.key
            && *column < target
            && *open
        {
            found.insert(0, name.clone());
            target = *column;
        }
        for dash in parsed.dashes.iter().rev() {
            if *dash < target {
                found.insert(
                    0,
                    if Some(dash) == parsed.dashes.first() {
                        items_before(&lines, n, *dash).to_string()
                    } else {
                        "0".into()
                    },
                );
                target = *dash;
            }
        }
        if !found.is_empty() {
            path.insert(0, found);
        }
    }
    let mut at: Vec<String> = path.into_iter().flatten().collect();
    at.extend(tail);
    if let Some((name, column, _)) = &here.key
        && pos - line_from > column + name.len()
    {
        return Slot {
            path: at,
            at_key: false,
            key: Some(name.clone()),
            from,
            quoted: false,
        };
    }
    Slot {
        path: at,
        at_key: true,
        key: None,
        from,
        quoted: false,
    }
}

fn with(path: &[String], part: impl Into<String>) -> Vec<String> {
    let mut path = path.to_vec();
    path.push(part.into());
    path
}

fn string_end(b: &[u8], start: usize) -> usize {
    let mut end = start + 1;
    while end < b.len() && b[end] != b'"' && b[end] != b'\n' {
        end += if b[end] == b'\\' { 2 } else { 1 };
    }
    if end < b.len() && b[end] == b'"' {
        end + 1
    } else {
        end.min(b.len())
    }
}

/// The schema a document names for itself: a top-level `$schema` key, or in YAML a
/// `# yaml-language-server: $schema=<address>` line, which goes first.
pub(crate) fn named_schema(source: &str, yaml: bool) -> Option<String> {
    if yaml {
        let comment = source.lines().find_map(|line| {
            let rest = line.strip_prefix('#')?.trim_start();
            let rest = rest.strip_prefix("yaml-language-server:")?.trim_start();
            let address = rest.strip_prefix("$schema=")?;
            let address = address.split_whitespace().next()?;
            Some(address.to_owned())
        });
        if comment.is_some() {
            return comment;
        }
        return source.lines().find_map(|line| {
            let rest = ["$schema", "\"$schema\"", "'$schema'"]
                .iter()
                .find_map(|key| line.strip_prefix(key))?
                .trim_start();
            let rest = rest.strip_prefix(':')?.trim_start();
            let rest = rest.strip_prefix(['"', '\'']).unwrap_or(rest);
            let end = rest
                .find(|c: char| c.is_whitespace() || "\"'#".contains(c))
                .unwrap_or(rest.len());
            (end > 0).then(|| rest[..end].to_owned())
        });
    }
    let bytes = source.as_bytes();
    let string_end = |from: usize| {
        let mut at = from + 1;
        while at < bytes.len() {
            match bytes[at] {
                b'\\' => at += 2,
                b'"' => return at + 1,
                _ => at += 1,
            }
        }
        bytes.len()
    };
    let mut depth = 0;
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth -= 1,
            b'"' => {
                let end = string_end(at);
                let name = &source[at..end];
                at = end;
                if depth == 1 && name == "\"$schema\"" {
                    let rest = source[end..].trim_start();
                    if let Some(rest) = rest.strip_prefix(':') {
                        let rest = rest.trim_start();
                        if rest.starts_with('"') {
                            let start = source.len() - rest.len();
                            let close = string_end(start);
                            if close <= source.len() && source[..close].ends_with('"') && close > start + 1 {
                                return Some(parse_string(&source[start..close]));
                            }
                        }
                    }
                }
                continue;
            }
            _ => {}
        }
        at += 1;
    }
    None
}

/// The keys of the JSON object around `pos`, without the key being written there.
pub(crate) fn json_keys(source: &str, pos: usize) -> Vec<String> {
    let b = source.as_bytes();
    let mut found = Vec::new();
    let mut opens: Vec<usize> = Vec::new();
    let mut quote: Option<usize> = None;
    let mut i = 0;
    while i < pos {
        let c = b[i];
        if quote.is_some() {
            if c == b'\\' {
                i += 1;
            } else if c == b'"' {
                quote = None;
            }
            i += 1;
            continue;
        }
        match c {
            b'"' => quote = Some(i),
            b'{' | b'[' => opens.push(i),
            b'}' | b']' => {
                opens.pop();
            }
            _ => {}
        }
        i += 1;
    }
    let Some(&open) = opens.last() else { return found };
    if b[open] != b'{' {
        return found;
    }
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c == b'$' || c == b'-';
    let (mut start, mut end) = (pos, pos);
    if let Some(q) = quote {
        start = q;
        end = string_end(b, q);
    } else {
        while start > open + 1 && word(b[start - 1]) {
            start -= 1;
        }
        while end < b.len() && word(b[end]) {
            end += 1;
        }
    }
    let mut scan = |from: usize, to: usize| {
        let mut depth: i32 = 0;
        let mut pending: Option<String> = None;
        let mut i = from;
        while i < to {
            let c = b[i];
            if c == b'"' {
                let close = string_end(b, i);
                if depth == 0 {
                    pending = Some(parse_string(&source[i..close]));
                }
                i = close;
                continue;
            }
            if c == b':'
                && depth == 0
                && let Some(p) = pending.take()
            {
                found.push(p);
            }
            if !c.is_ascii_whitespace() {
                pending = None;
            }
            if c == b'{' || c == b'[' {
                depth += 1;
            } else if c == b'}' || c == b']' {
                depth -= 1;
                if depth < 0 {
                    return;
                }
            }
            i += 1;
        }
    };
    scan(open + 1, start);
    scan(end, source.len());
    found
}

/// The keys a YAML mapping already holds beside the line at `pos`, read from the lines with the same key column.
pub(crate) fn yaml_keys(text: &str, pos: usize, column: usize) -> Vec<String> {
    let lines = text_lines(text);
    let here = lines.iter().rposition(|(at, _)| *at <= pos).unwrap_or(0);
    let start_of = |p: &YamlLine| p.dashes.first().copied().unwrap_or(p.content);
    let mut found = Vec::new();
    for (_, line) in lines[..here].iter().rev() {
        if skip_line(line) {
            continue;
        }
        let parsed = yaml_line(line);
        if let Some((name, c, _)) = &parsed.key
            && *c == column
            && start_of(&parsed) <= column
        {
            found.push(name.clone());
        }
        if start_of(&parsed) < column {
            break;
        }
    }
    for (_, line) in &lines[here + 1..] {
        if skip_line(line) {
            continue;
        }
        let parsed = yaml_line(line);
        if start_of(&parsed) < column {
            break;
        }
        if let Some((name, c, _)) = &parsed.key
            && *c == column
            && parsed.dashes.is_empty()
        {
            found.push(name.clone());
        }
    }
    found
}

/// An option as offered and put in.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SchemaOption {
    pub label: String,
    pub detail: Option<String>,
    pub info: Option<String>,
    pub kind: CompletionKind,
    pub boost: i32,
    pub deprecated: bool,
    /// The text put in.
    pub insert: String,
    /// How long the name is where this is a key, its value after it.
    pub name: Option<usize>,
    /// Offsets into `insert` to select once it is in.
    pub select: (usize, usize),
    /// A snippet's fields as offsets into `insert`, reached in turn with Tab.
    pub fields: Vec<(usize, usize)>,
}

fn quote_yaml(value: &Value) -> String {
    match value {
        Value::String(s)
            if !s.is_empty()
                && s.chars()
                    .next()
                    .is_some_and(|c| c.is_alphanumeric() || "_./@-".contains(c))
                && s.chars().all(|c| c.is_alphanumeric() || " _./@-".contains(c))
                // a word either version reads as something else, such as yes or 010, is quoted
                && yaml_scalar(s, YamlVersion::V1_2).is_string()
                && yaml_scalar(s, YamlVersion::V1_1).is_string() =>
        {
            s.clone()
        }
        other => literal(other),
    }
}

fn write_value(value: &Value, json: bool) -> String {
    if json { literal(value) } else { quote_yaml(value) }
}

/// Text with fields: pieces of plain text and fields, built into one string and its field offsets.
#[derive(Default)]
struct Snippet {
    text: String,
    fields: Vec<(usize, usize)>,
}

impl Snippet {
    fn push(&mut self, s: &str) {
        self.text.push_str(s);
    }
    fn field(&mut self, s: &str) {
        let from = self.text.len();
        self.text.push_str(s);
        self.fields.push((from, self.text.len()));
    }
}

/// The value a required key is put in with: its default, its constant or first choice, or a field
/// for the type it takes.
fn required_value(property: Option<&Value>, root: &Value, json: bool, out: &mut Snippet) {
    let resolved = property.map_or(Cow::Owned(Value::Null), |p| resolve(p, root));
    let given = get(&resolved, "default")
        .or_else(|| get(&resolved, "const"))
        .or_else(|| get(&resolved, "enum").and_then(Value::as_array).and_then(|l| l.first()));
    if let Some(given) = given {
        out.field(&write_value(given, json));
        return;
    }
    let kinds = types_of(&resolved);
    match kinds.as_slice() {
        [k] if k == "string" => {
            if json {
                out.push("\"");
                out.field("");
                out.push("\"");
            } else {
                out.field("");
            }
        }
        [k] if k == "number" || k == "integer" => out.field("0"),
        [k] if k == "boolean" => out.field("false"),
        [k] if k == "object" => {
            out.push("{");
            out.field("");
            out.push("}");
        }
        [k] if k == "array" => {
            out.push("[");
            out.field("");
            out.push("]");
        }
        [k] if k == "null" => out.push("null"),
        _ => out.field(""),
    }
}

/// A key whose object has `required` keys, put in whole with each required key and a field for its
/// value; `None` for an object that requires nothing. `column` is where the key starts on its line
/// and `indent` the line's own indent.
fn required_snippet(
    name: &str,
    property: &Value,
    root: &Value,
    json: bool,
    column: usize,
    indent: usize,
) -> Option<Snippet> {
    let resolved = resolve(property, root);
    let kinds = types_of(&resolved);
    let mut required: Vec<String> = Vec::new();
    for key in get(&resolved, "required")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(k) = key.as_str()
            && !required.iter().any(|r| r == k)
        {
            required.push(k.to_owned());
        }
    }
    if kinds.len() != 1 || kinds[0] != "object" || required.is_empty() {
        return None;
    }
    let props = get(&resolved, "properties");
    let mut out = Snippet::default();
    if json {
        let pad = " ".repeat(indent);
        out.push(&format!("{}: {{\n", literal(&Value::String(name.to_owned()))));
        for (i, key) in required.iter().enumerate() {
            out.push(&format!("{pad}  {}: ", literal(&Value::String(key.clone()))));
            required_value(props.and_then(|p| p.get(key)), root, json, &mut out);
            out.push(if i + 1 < required.len() { ",\n" } else { "\n" });
        }
        out.push(&format!("{pad}}}"));
    } else {
        let pad = " ".repeat(column + 2);
        out.push(&format!("{name}:"));
        for key in &required {
            out.push(&format!("\n{pad}{key}: "));
            required_value(props.and_then(|p| p.get(key)), root, json, &mut out);
        }
    }
    Some(out)
}

#[allow(clippy::too_many_arguments)]
fn key_option(
    name: &str,
    property: &Value,
    root: &Value,
    json: bool,
    column: usize,
    required: bool,
    words: Say,
    indent: usize,
) -> SchemaOption {
    let resolved = resolve(property, root);
    let kinds = types_of(&resolved);
    let deprecated = get(&resolved, "deprecated") == Some(&Value::Bool(true));
    let mut option = SchemaOption {
        label: name.to_owned(),
        detail: Some(if deprecated {
            words("schema.deprecated", &[])
        } else {
            type_label(property, root)
        }),
        info: get(&resolved, "description").and_then(Value::as_str).map(str::to_owned),
        kind: CompletionKind::Property,
        boost: if deprecated { -99 } else { i32::from(required) },
        deprecated,
        insert: String::new(),
        name: Some(match json {
            true => literal(&Value::String(name.to_owned())).len(),
            false => name.len(),
        }),
        select: (0, 0),
        fields: Vec::new(),
    };
    let default = get(&resolved, "default");
    if default.is_none()
        && let Some(snippet) = required_snippet(name, property, root, json, column, indent)
    {
        option.select = snippet
            .fields
            .first()
            .copied()
            .unwrap_or((snippet.text.len(), snippet.text.len()));
        option.insert = snippet.text;
        option.fields = snippet.fields;
        return option;
    }
    let set = |option: &mut SchemaOption, insert: String, select: (usize, usize)| {
        option.insert = insert;
        option.select = select;
    };
    if json {
        let head = format!("{}: ", literal(&Value::String(name.to_owned())));
        if let Some(default) = default {
            let value = literal(default);
            let len = head.len();
            set(&mut option, format!("{head}{value}"), (len, len + value.len()));
            return option;
        }
        let empty = match kinds.as_slice() {
            [k] if k == "object" => Some("{}"),
            [k] if k == "array" => Some("[]"),
            [k] if k == "string" && get(&resolved, "enum").is_none() => Some("\"\""),
            _ => None,
        };
        let len = head.len();
        match empty {
            Some(e) => set(&mut option, format!("{head}{e}"), (len + 1, len + 1)),
            None => set(&mut option, head, (len, len)),
        }
        return option;
    }
    let head = format!("{name}:");
    if let Some(default) = default {
        let value = quote_yaml(default);
        let len = head.len() + 1;
        set(&mut option, format!("{head} {value}"), (len, len + value.len()));
        return option;
    }
    let pad = " ".repeat(column + 2);
    let insert = match kinds.as_slice() {
        [k] if k == "object" => format!("{head}\n{pad}"),
        [k] if k == "array" => format!("{head}\n{pad}- "),
        _ => format!("{head} "),
    };
    let len = insert.len();
    set(&mut option, insert, (len, len));
    option
}

/// The property names and values a schema allows where the caret is.
#[allow(clippy::too_many_arguments)]
pub(crate) fn options(
    schema: &Value,
    json: bool,
    slot: &Slot,
    present: &[String],
    column: usize,
    document: Option<&Value>,
    words: Say,
    indent: usize,
) -> Vec<SchemaOption> {
    if slot.at_key {
        let mut seen: Vec<String> = present.to_vec();
        let mut out = Vec::new();
        for each in schemas_at(schema, &slot.path, document) {
            let required: Vec<&str> = each
                .get("required")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            if let Some(Value::Object(props)) = each.get("properties") {
                for (name, property) in props {
                    if seen.contains(name) {
                        continue;
                    }
                    seen.push(name.clone());
                    out.push(key_option(
                        name,
                        property,
                        schema,
                        json,
                        column,
                        required.contains(&name.as_str()),
                        words,
                        indent,
                    ));
                }
            }
        }
        // required first, deprecated last, each kept in the schema's order
        out.sort_by_key(|o| -o.boost);
        return out;
    }
    let path = match &slot.key {
        Some(key) => with(&slot.path, key.clone()),
        None => slot.path.clone(),
    };
    let mut values: Vec<Value> = Vec::new();
    for each in schemas_at(schema, &path, document) {
        let found: Vec<Value> = if let Some(c) = each.get("const") {
            vec![c.clone()]
        } else if let Some(Value::Array(list)) = each.get("enum") {
            list.clone()
        } else if each.takes("boolean") {
            vec![Value::Bool(true), Value::Bool(false)]
        } else {
            Vec::new()
        };
        for v in found {
            if !values.iter().any(|x| same(x, &v)) {
                values.push(v);
            }
        }
    }
    values
        .into_iter()
        .map(|value| {
            let written = write_value(&value, json);
            let len = written.len();
            SchemaOption {
                label: match &value {
                    Value::String(s) => s.clone(),
                    _ => written.clone(),
                },
                detail: None,
                info: None,
                kind: CompletionKind::Enum,
                boost: 0,
                deprecated: false,
                insert: written,
                name: None,
                select: (len, len),
                fields: Vec::new(),
            }
        })
        .collect()
}

/// What the schema says of the key under a position: its type and its description, and the key's range.
pub(crate) fn hover(
    schema: &Value,
    read: &ReadDocument,
    pos: usize,
) -> Option<(String, Option<String>, (usize, usize))> {
    let (at, key) = read
        .spans
        .iter()
        .filter_map(|(at, span)| Some((at, span.key.filter(|key| key.0 <= pos && pos <= key.1)?)))
        .min_by_key(|(_, key)| key.1 - key.0)?;
    let found = schemas_at(schema, &path_of(at), read.value.as_ref());
    let typed = found.iter().find(|each| {
        ["type", "anyOf", "oneOf", "enum", "const", "properties"]
            .iter()
            .any(|k| each.get(k).is_some())
    });
    let description = found
        .iter()
        .find_map(|each| each.get("description").and_then(Value::as_str).map(str::to_owned));
    if typed.is_none() && description.is_none() {
        return None;
    }
    let kind = typed.map_or("any".into(), |typed| type_label(&typed.whole(), schema));
    Some((kind, description, key))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::document::{read_json, read_yaml};
    use super::*;

    fn english(id: &str, args: &[(&str, crate::Arg)]) -> String {
        crate::words::fill(&crate::words::english()[id], args)
    }

    fn pipeline() -> Value {
        json!({
            "type": "object",
            "required": ["name", "steps"],
            "additionalProperties": false,
            "properties": {
                "name": {"type": "string", "pattern": "^[a-z][a-z0-9-]*$", "description": "The pipeline's name."},
                "schedule": {"type": "string", "pattern": "^\\S+( \\S+){4}$"},
                "project": {"enum": ["harbor", "juniper", "larkspur"]},
                "steps": {"type": "array", "minItems": 1, "items": {"$ref": "#/$defs/step"}}
            },
            "$defs": {
                "step": {
                    "type": "object",
                    "required": ["id", "kind"],
                    "additionalProperties": false,
                    "properties": {
                        "id": {"type": "string"},
                        "kind": {"enum": ["fetch", "upload"]},
                        "retries": {"type": "integer", "minimum": 0, "maximum": 5, "default": 0},
                        "old": {"type": "string", "deprecated": true}
                    }
                }
            }
        })
    }

    #[test]
    fn a_document_names_its_schema() {
        assert_eq!(
            named_schema("# yaml-language-server: $schema=./job.schema.json\ncode: x\n", true).as_deref(),
            Some("./job.schema.json")
        );
        assert_eq!(
            named_schema(
                "$schema: https://json-schema.org/draft/2020-12/schema\ntype: object\n",
                true
            )
            .as_deref(),
            Some("https://json-schema.org/draft/2020-12/schema")
        );
        assert_eq!(named_schema("steps:\n  $schema: nested\n", true), None);
        assert_eq!(
            named_schema("{\"a\": {\"$schema\": \"nested\"}, \"$schema\": \"top\", ", false).as_deref(),
            Some("top")
        );
        assert_eq!(named_schema("{\"$schema\": \"unfinished", false), None);
    }

    #[test]
    fn keys_complete_with_required_first_and_snippets() {
        let schema = pipeline();
        let text = "{\n  \"steps\": [\n    {}\n  ]\n}";
        let pos = text.find("{}").unwrap() + 1;
        let slot = json_slot(text, pos).unwrap();
        assert_eq!(slot.path, vec!["steps".to_owned(), "0".to_owned()]);
        assert!(slot.at_key);
        let offered = options(&schema, true, &slot, &[], 5, None, &english, 4);
        let labels: Vec<&str> = offered.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(&labels[..2], &["id", "kind"]);
        assert_eq!(labels.last(), Some(&"old"));
        let retries = offered.iter().find(|o| o.label == "retries").unwrap();
        assert_eq!(retries.insert, "\"retries\": 0");
        assert_eq!(&retries.insert[retries.select.0..retries.select.1], "0");

        let top = json_slot("{\"name\": \"x\", }", 14).unwrap();
        let keys = json_keys("{\"name\": \"x\", }", 14);
        let offered = options(&schema, true, &top, &keys, 14, None, &english, 0);
        let steps = offered.iter().find(|o| o.label == "steps").unwrap();
        assert_eq!(steps.insert, "\"steps\": []");
        assert!(!offered.iter().any(|o| o.label == "name"));
    }

    #[test]
    fn yaml_values_complete_from_the_enum() {
        let text = "name: x\nsteps:\n  - id: a\n    kind: ";
        let slot = yaml_slot(text, text.len());
        assert_eq!(slot.path, vec!["steps".to_owned(), "0".to_owned()]);
        assert_eq!(slot.key.as_deref(), Some("kind"));
        let offered = options(&pipeline(), false, &slot, &[], 4, None, &english, 4);
        let labels: Vec<&str> = offered.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, ["fetch", "upload"]);
    }

    #[test]
    fn a_required_object_goes_in_as_a_snippet() {
        let schema = json!({"type": "object", "properties": {"step": {"$ref": "#/$defs/step"}}, "$defs": pipeline()["$defs"].clone()});
        let slot = yaml_slot("st", 2);
        let offered = options(&schema, false, &slot, &[], 0, None, &english, 0);
        let step = &offered[0];
        assert_eq!(step.insert, "step:\n  id: \n  kind: fetch");
        assert_eq!(step.fields.len(), 2);
        assert_eq!(&step.insert[step.fields[1].0..step.fields[1].1], "fetch");
    }

    #[test]
    fn hover_says_a_key_s_type_and_description() {
        let text = "name: x\n";
        let read = read_yaml(text, YamlVersion::V1_2);
        let (kind, description, _) = hover(&pipeline(), &read, 1).unwrap();
        assert_eq!(kind, "string");
        assert_eq!(description.as_deref(), Some("The pipeline's name."));
    }

    #[test]
    fn a_type_made_of_itself_has_a_name() {
        let schema = json!({
            "properties": {"extra": {"$ref": "#/$defs/json"}, "tree": {"$ref": "#"}},
            "$defs": {"json": {"anyOf": [{"type": "string"}, {"type": "array", "items": {"$ref": "#/$defs/json"}}]}}
        });
        assert_eq!(
            type_label(&schema["properties"]["extra"], &schema),
            "string or array of json"
        );
        let read = read_json(r#"{"tree": {"tree": {"extra": []}}}"#);
        let (kind, ..) = hover(&schema, &read, 20).unwrap();
        assert_eq!(kind, "string or array of string or array of json");
        let own = json!({"type": "array", "items": {"$ref": "#"}});
        assert_eq!(type_label(&own, &own), "array of array of any");
    }

    #[test]
    fn a_schema_that_doubles_at_each_step_is_read_in_time() {
        let half = json!({"$ref": "#/$defs/a"});
        for word in ["allOf", "anyOf", "oneOf"] {
            let schema =
                json!({"$ref": "#/$defs/a", "$defs": {"a": {word: [half, half, half], "properties": {"a": half}}}});
            let slot = json_slot("{\"a\": {\"a\": {", 13).unwrap();
            assert!(!options(&schema, true, &slot, &[], 0, None, &english, 0).is_empty());
            type_label(&schema, &schema);
        }
        // a list in a list a hundred deep, by a schema that leads back to itself with keys of its own
        let again = json!({"$ref": "#", "description": "again"});
        let own = json!({"anyOf": [again, {"items": again}, {"$ref": "#", "title": "b"}], "items": again, "enum": [1]});
        let text = "[".repeat(100);
        let slot = json_slot(&text, 100).unwrap();
        let start = crate::work::Work::start();
        assert_eq!(options(&own, true, &slot, &[], 0, None, &english, 0).len(), 1);
        start.under(2);
    }
}
