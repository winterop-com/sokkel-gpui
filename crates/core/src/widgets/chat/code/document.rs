//! Reads JSON and YAML documents into values. Each value and its key also have their place in the text, by JSON
//! Pointer, as sokkel-ui's `readDocument` reads CodeMirror's syntax tree. If a document is not correct in its language,
//! the result gives the place of the error.

use std::collections::HashMap;

use serde_json::{Map, Number, Value};

/// Where a value is written, and its key when it has one, as byte offsets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Span {
    pub from: usize,
    pub to: usize,
    pub key: Option<(usize, usize)>,
}

pub(crate) type Spans = HashMap<String, Span>;

/// A document read: its value (none while empty), where each value is written, where the text
/// stops being the language, and each document of a YAML stream of several.
#[derive(Clone, Debug, Default)]
pub(crate) struct ReadDocument {
    pub value: Option<Value>,
    pub spans: Spans,
    pub broken: Option<(usize, usize)>,
    pub documents: Vec<(Value, Spans)>,
}

/// The place of a value's key or item.
pub(crate) fn child(at: &str, part: &str) -> String {
    format!("{at}/{}", part.replace('~', "~0").replace('/', "~1"))
}

/// A JSON Pointer read back into a path.
pub(crate) fn path_of(at: &str) -> Vec<String> {
    if at.is_empty() {
        return Vec::new();
    }
    at.strip_prefix('/')
        .unwrap_or(at)
        .split('/')
        .map(|part| part.replace("~1", "/").replace("~0", "~"))
        .collect()
}

/// The deepest a document nests; past it the document reads as broken there. Reading, checking and
/// dropping a value all go down it by recursion.
const NESTED: usize = 100;
/// The most bytes the places of a document's values and the copies its aliases make take.
const ROOM: usize = 64_000_000;
/// The place of a value whose own would be too long to keep.
const LOST: &str = "?";

/// What a reader keeps of the values it reads, within bounds whatever the text.
#[derive(Default)]
struct Kept {
    spans: Spans,
    depth: usize,
    places: usize,
    copies: usize,
    error: Option<usize>,
}

impl Kept {
    fn child(&mut self, at: &str, part: &str) -> String {
        let length = at.len() + part.len() + 1;
        if at == LOST || length > 2000 || self.places + length > ROOM {
            return LOST.to_owned();
        }
        self.places += length;
        child(at, part)
    }

    fn keep(&mut self, at: String, from: usize, to: usize, key: Option<(usize, usize)>) {
        self.spans.insert(at, Span { from, to, key });
    }

    fn fail(&mut self, at: usize) {
        self.error.get_or_insert(at);
    }
}

impl ReadDocument {
    /// The documents of a stream, or the one there is.
    pub fn each(&self) -> impl Iterator<Item = (&Value, &Spans)> {
        let one = self.value.as_ref().filter(|_| self.documents.is_empty());
        let one = one.map(|value| (value, &self.spans));
        one.into_iter()
            .chain(self.documents.iter().map(|(value, spans)| (value, spans)))
    }
}

fn broken_at(text: &str, at: usize) -> (usize, usize) {
    let from = at.min(text.len());
    let to = text[from..].chars().next().map_or(from, |c| from + c.len_utf8());
    (from, to)
}

// --- JSON -------------------------------------------------------------------------------------

/// A JSON document read with its spans; what it holds up to a break is still read.
pub(crate) fn read_json(text: &str) -> ReadDocument {
    let mut reader = Json {
        text,
        b: text.as_bytes(),
        pos: 0,
        kept: Kept::default(),
    };
    reader.space();
    let value = if reader.pos < reader.b.len() {
        let value = reader.value(String::new(), None);
        reader.space();
        if reader.pos < reader.b.len() {
            reader.fail();
        }
        value
    } else {
        None
    };
    ReadDocument {
        value,
        broken: reader.kept.error.map(|at| broken_at(text, at)),
        spans: reader.kept.spans,
        documents: Vec::new(),
    }
}

struct Json<'a> {
    text: &'a str,
    b: &'a [u8],
    pos: usize,
    kept: Kept,
}

impl Json<'_> {
    fn fail(&mut self) {
        self.kept.fail(self.pos);
    }

    fn space(&mut self) {
        while self.pos < self.b.len() && matches!(self.b[self.pos], b' ' | b'\t' | b'\n' | b'\r') {
            self.pos += 1;
        }
    }

    fn value(&mut self, at: String, key: Option<(usize, usize)>) -> Option<Value> {
        self.space();
        if self.kept.depth == NESTED {
            self.fail();
            return None;
        }
        self.kept.depth += 1;
        let value = self.read(at, key);
        self.kept.depth -= 1;
        value
    }

    fn read(&mut self, at: String, key: Option<(usize, usize)>) -> Option<Value> {
        let from = self.pos;
        let value = match self.b.get(self.pos) {
            Some(b'{') => {
                self.pos += 1;
                let mut out = Map::new();
                self.space();
                if self.b.get(self.pos) == Some(&b'}') {
                    self.pos += 1;
                } else {
                    loop {
                        self.space();
                        if self.b.get(self.pos) != Some(&b'"') {
                            self.fail();
                            break;
                        }
                        let key_from = self.pos;
                        let Some(name) = self.string() else {
                            self.fail();
                            break;
                        };
                        let key_span = (key_from, self.pos);
                        self.space();
                        if self.b.get(self.pos) != Some(&b':') {
                            self.fail();
                            let here = self.kept.child(&at, &name);
                            self.kept.keep(here, key_from, self.pos, Some(key_span));
                            out.insert(name, Value::Null);
                            break;
                        }
                        self.pos += 1;
                        let here = self.kept.child(&at, &name);
                        let held = self.value(here, Some(key_span));
                        out.insert(name, held.unwrap_or(Value::Null));
                        if self.kept.error.is_some() {
                            break;
                        }
                        self.space();
                        match self.b.get(self.pos) {
                            Some(b',') => self.pos += 1,
                            Some(b'}') => {
                                self.pos += 1;
                                break;
                            }
                            _ => {
                                self.fail();
                                break;
                            }
                        }
                    }
                }
                Some(Value::Object(out))
            }
            Some(b'[') => {
                self.pos += 1;
                let mut out = Vec::new();
                self.space();
                if self.b.get(self.pos) == Some(&b']') {
                    self.pos += 1;
                } else {
                    loop {
                        let here = self.kept.child(&at, &out.len().to_string());
                        let held = self.value(here, None);
                        let Some(held) = held else { break };
                        out.push(held);
                        if self.kept.error.is_some() {
                            break;
                        }
                        self.space();
                        match self.b.get(self.pos) {
                            Some(b',') => self.pos += 1,
                            Some(b']') => {
                                self.pos += 1;
                                break;
                            }
                            _ => {
                                self.fail();
                                break;
                            }
                        }
                    }
                }
                Some(Value::Array(out))
            }
            Some(b'"') => match self.string() {
                Some(s) => Some(Value::String(s)),
                None => {
                    self.fail();
                    None
                }
            },
            Some(b'-' | b'0'..=b'9') => {
                let start = self.pos;
                if self.b[self.pos] == b'-' {
                    self.pos += 1;
                }
                while self.pos < self.b.len()
                    && matches!(self.b[self.pos], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
                {
                    self.pos += 1;
                }
                match serde_json::from_str::<Number>(&self.text[start..self.pos]) {
                    Ok(n) => Some(Value::Number(n)),
                    Err(_) => {
                        self.pos = start;
                        self.fail();
                        None
                    }
                }
            }
            _ => {
                let rest = &self.text[self.pos..];
                let word = |w: &str| rest.starts_with(w) && !rest[w.len()..].starts_with(|c: char| c.is_alphanumeric());
                if word("true") {
                    self.pos += 4;
                    Some(Value::Bool(true))
                } else if word("false") {
                    self.pos += 5;
                    Some(Value::Bool(false))
                } else if word("null") {
                    self.pos += 4;
                    Some(Value::Null)
                } else {
                    self.fail();
                    None
                }
            }
        };
        if value.is_some() {
            self.kept.keep(at, from, self.pos, key);
        }
        value
    }

    /// A string at the position, read past its closing quote; `None` when it does not close on its line.
    fn string(&mut self) -> Option<String> {
        let start = self.pos;
        let mut i = self.pos + 1;
        while i < self.b.len() && self.b[i] != b'"' {
            if self.b[i] == b'\n' {
                return None;
            }
            i += if self.b[i] == b'\\' { 2 } else { 1 };
        }
        if i >= self.b.len() {
            return None;
        }
        self.pos = i + 1;
        Some(parse_string(&self.text[start..self.pos]))
    }
}

/// A JSON string's text read, or its inside when it does not read.
pub(crate) fn parse_string(source: &str) -> String {
    serde_json::from_str::<String>(source)
        .unwrap_or_else(|_| source.trim_start_matches('"').trim_end_matches('"').to_owned())
}

// --- YAML -------------------------------------------------------------------------------------

/// The YAML version that sets how the plain values of a document are read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum YamlVersion {
    /// As a YAML 1.1 server reads them. The words yes, no, on and off are booleans, `010` is octal, and `1:30` is 90.
    /// An underscore in a number only separates its digits.
    V1_1,
    /// As the core schema of YAML 1.2.
    #[default]
    V1_2,
}

/// A plain YAML scalar as the version reads it: null, a boolean, a number, else the string. The
/// core schema reads 1.2's.
pub(crate) fn yaml_scalar(source: &str, version: YamlVersion) -> Value {
    let plain = source.split('\n').map(str::trim).collect::<Vec<_>>().join(" ");
    let p = plain.as_str();
    if matches!(p, "" | "~" | "null" | "Null" | "NULL") {
        return Value::Null;
    }
    if version == YamlVersion::V1_1 {
        return yaml11_scalar(p).unwrap_or(Value::String(plain));
    }
    match p {
        "true" | "True" | "TRUE" => return Value::Bool(true),
        "false" | "False" | "FALSE" => return Value::Bool(false),
        _ => {}
    }
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let unsigned = p.strip_prefix(['-', '+']).unwrap_or(p);
    if digits(unsigned) {
        if let Ok(n) = p.trim_start_matches('+').parse::<i64>() {
            return Value::Number(n.into());
        }
        if let Some(n) = p.parse::<f64>().ok().and_then(Number::from_f64) {
            return Value::Number(n);
        }
    }
    if let Some(oct) = p.strip_prefix("0o").filter(|oct| digits(oct))
        && let Ok(n) = i64::from_str_radix(oct, 8)
    {
        return Value::Number(n.into());
    }
    if let Some(hex) = p.strip_prefix("0x").filter(|hex| !hex.starts_with(['-', '+']))
        && let Ok(n) = i64::from_str_radix(hex, 16)
    {
        return Value::Number(n.into());
    }
    let float = {
        let (mantissa, exponent) = match unsigned.find(['e', 'E']) {
            Some(e) => (&unsigned[..e], Some(&unsigned[e + 1..])),
            None => (unsigned, None),
        };
        let mantissa_ok = match mantissa.split_once('.') {
            Some((a, b)) => {
                (digits(a) || a.is_empty()) && (digits(b) || b.is_empty()) && !(a.is_empty() && b.is_empty())
            }
            None => digits(mantissa),
        };
        let exponent_ok = exponent.is_none_or(|e| digits(e.strip_prefix(['-', '+']).unwrap_or(e)));
        mantissa_ok && exponent_ok
    };
    if float && let Some(n) = p.parse::<f64>().ok().and_then(Number::from_f64) {
        return Value::Number(n);
    }
    Value::String(plain)
}

/// A plain scalar, not null, as YAML 1.1's types read it; `None` for a string.
fn yaml11_scalar(p: &str) -> Option<Value> {
    match p {
        "y" | "Y" | "yes" | "Yes" | "YES" | "on" | "On" | "ON" | "true" | "True" | "TRUE" => {
            return Some(Value::Bool(true));
        }
        "n" | "N" | "no" | "No" | "NO" | "off" | "Off" | "OFF" | "false" | "False" | "FALSE" => {
            return Some(Value::Bool(false));
        }
        _ => {}
    }
    let negative = p.starts_with('-');
    let body = p.strip_prefix(['-', '+']).unwrap_or(p);
    let digits: String = body.chars().filter(|c| *c != '_').collect();
    let all = |s: &str, ok: fn(char) -> bool| !s.is_empty() && s.chars().all(|c| ok(c) || c == '_');
    let signed = |n: f64| if negative { -n } else { n };
    let whole = |n: i64| Some(Value::Number((if negative { -n } else { n }).into()));
    if let Some(bits) = body.strip_prefix("0b")
        && all(bits, |c| c == '0' || c == '1')
    {
        return i64::from_str_radix(&digits[2..], 2).ok().and_then(whole);
    }
    if let Some(hex) = body.strip_prefix("0x")
        && all(hex, |c| c.is_ascii_hexdigit())
    {
        return i64::from_str_radix(&digits[2..], 16).ok().and_then(whole);
    }
    if let Some(oct) = body.strip_prefix('0')
        && all(oct, |c| ('0'..='7').contains(&c))
    {
        let oct = &digits[1..];
        return if oct.is_empty() {
            whole(0)
        } else {
            i64::from_str_radix(oct, 8).ok().and_then(whole)
        };
    }
    if body == "0" || (body.starts_with(|c: char| ('1'..='9').contains(&c)) && all(body, |c| c.is_ascii_digit())) {
        return digits.parse::<i64>().ok().and_then(whole);
    }
    // sexagesimal, base 60: 1:30 is 90, 1:30.5 is 90.5
    if let Some((head, _)) = body.split_once(':') {
        let parts: Vec<&str> = body.split(':').collect();
        let (last, middle) = parts[1..].split_last()?;
        let sixty = |s: &str| {
            !s.is_empty()
                && s.len() <= 2
                && s.chars().all(|c| c.is_ascii_digit())
                && (s.len() < 2 || s.as_bytes()[0] <= b'5')
        };
        let (last_whole, fraction) = match last.split_once('.') {
            Some((w, f)) => (w, Some(f)),
            None => (*last, None),
        };
        let head_ok = match fraction {
            None => head.starts_with(|c: char| ('1'..='9').contains(&c)) && all(head, |c| c.is_ascii_digit()),
            Some(f) => {
                all(head, |c| c.is_ascii_digit())
                    && !head.starts_with('_')
                    && f.chars().all(|c| c.is_ascii_digit() || c == '_')
            }
        };
        if head_ok && middle.iter().all(|m| sixty(m)) && sixty(last_whole) {
            let parts: Vec<&str> = digits.split(':').collect();
            let mut sum = 0.0;
            for part in &parts {
                sum = sum * 60.0 + part.parse::<f64>().ok()?;
            }
            return if fraction.is_none() {
                whole(sum as i64)
            } else {
                Number::from_f64(signed(sum)).map(Value::Number)
            };
        }
        return None;
    }
    let (mantissa, exponent) = match body.find(['e', 'E']) {
        Some(e) => (&body[..e], Some(&body[e + 1..])),
        None => (body, None),
    };
    let mantissa_ok = match mantissa.split_once('.') {
        Some((a, b)) => {
            (a.is_empty() && all(b, |c| c.is_ascii_digit()) && !b.starts_with('_'))
                || (all(a, |c| c.is_ascii_digit())
                    && !a.starts_with('_')
                    && b.chars().all(|c| c.is_ascii_digit() || c == '_'))
        }
        None => false,
    };
    let exponent_ok = exponent.is_none_or(|e| {
        let e = e.strip_prefix(['-', '+']).unwrap_or(e);
        !e.is_empty() && e.chars().all(|c| c.is_ascii_digit())
    });
    if mantissa_ok && exponent_ok {
        return digits
            .parse::<f64>()
            .ok()
            .map(signed)
            .and_then(Number::from_f64)
            .map(Value::Number);
    }
    None
}

fn yaml_quoted(source: &str) -> String {
    if let Some(inner) = source.strip_prefix('\'') {
        return inner.strip_suffix('\'').unwrap_or(inner).replace("''", "'");
    }
    let joined: String = source
        .split('\n')
        .enumerate()
        .map(|(i, l)| {
            if i == 0 {
                l.to_owned()
            } else {
                format!(" {}", l.trim_start())
            }
        })
        .collect();
    serde_json::from_str::<String>(&joined).unwrap_or_else(|_| {
        let inner = source.strip_prefix('"').unwrap_or(source);
        inner.strip_suffix('"').unwrap_or(inner).to_owned()
    })
}

#[derive(Clone, Copy, Debug)]
struct Line {
    /// Where the line starts in the document.
    start: usize,
    /// Where its content starts: past its indent, or past a list item's dash on a line re-read.
    content: usize,
    /// Where its content ends, before a comment and trailing spaces.
    end: usize,
    /// Its indent: the column its content starts at.
    indent: usize,
}

impl Line {
    fn blank(&self) -> bool {
        self.content >= self.end
    }
}

/// A YAML document or stream read with its spans; each document of a stream is read on its own.
pub(crate) fn read_yaml(text: &str, version: YamlVersion) -> ReadDocument {
    let mut all: Vec<Line> = Vec::new();
    let mut offset = 0;
    for raw in text.split('\n') {
        let indent = raw.len() - raw.trim_start_matches(' ').len();
        let comment = super::highlight::yaml_comment(raw, indent).unwrap_or(raw.len());
        let end = raw[..comment].trim_end().len().max(indent);
        all.push(Line {
            start: offset,
            content: offset + indent,
            end: offset + end,
            indent,
        });
        offset += raw.len() + 1;
    }
    // the documents of a stream, split at `---` and ended by `...`
    let mut documents: Vec<Vec<Line>> = vec![Vec::new()];
    let mut directives = true;
    for line in all {
        let content = &text[line.content..line.end];
        if line.indent == 0 && (content == "---" || content.starts_with("--- ")) {
            if !documents.last().is_some_and(|d| d.iter().all(Line::blank)) || !directives {
                documents.push(Vec::new());
            }
            directives = false;
            if content.len() > 3 {
                let mut rest = line;
                rest.content += 4;
                rest.content += text[rest.content..rest.end].len() - text[rest.content..rest.end].trim_start().len();
                rest.indent = rest.content - rest.start;
                if let Some(d) = documents.last_mut() {
                    d.push(rest);
                }
            }
            continue;
        }
        if line.indent == 0 && content == "..." {
            documents.push(Vec::new());
            continue;
        }
        if line.indent == 0 && content.starts_with('%') {
            continue;
        }
        directives = false;
        if let Some(d) = documents.last_mut() {
            d.push(line);
        }
    }
    let mut broken = None;
    let mut values = Vec::new();
    for lines in documents {
        if lines.iter().all(Line::blank) && !values.is_empty() {
            continue;
        }
        let mut parser = Yaml {
            text,
            lines,
            at: 0,
            kept: Kept::default(),
            anchors: HashMap::new(),
            version,
        };
        let value = parser.node(0, String::new(), None);
        if let Some(line) = parser.line() {
            parser.kept.fail(line.content);
        }
        broken = broken.or(parser.kept.error);
        values.push((value, parser.kept.spans));
    }
    let mut read = ReadDocument {
        broken: broken.map(|at| broken_at(text, at)),
        ..ReadDocument::default()
    };
    if values.len() > 1 {
        read.value = Some(values[0].0.clone());
        read.spans = values[0].1.clone();
        read.documents = values;
    } else if let Some((value, spans)) = values.pop() {
        read.value = Some(value);
        read.spans = spans;
    }
    read
}

/// A value an alias can name, and how much a copy of it takes.
struct Anchor {
    value: Value,
    depth: usize,
    bytes: usize,
}

/// How deep a value nests and about how many bytes it takes.
fn measured(value: &Value) -> (usize, usize) {
    let held = |(depth, bytes): (usize, usize), (more, held): (usize, usize)| (depth.max(more + 1), bytes + held);
    let node = 72;
    match value {
        Value::Array(list) => list.iter().map(measured).fold((1, node), held),
        Value::Object(map) => map
            .iter()
            .map(|(key, value)| {
                let (depth, bytes) = measured(value);
                (depth, bytes + key.len() + node)
            })
            .fold((1, node), held),
        Value::String(text) => (1, node + text.len()),
        _ => (1, node),
    }
}

struct Yaml<'a> {
    text: &'a str,
    lines: Vec<Line>,
    at: usize,
    kept: Kept,
    anchors: HashMap<String, Anchor>,
    version: YamlVersion,
}

impl Yaml<'_> {
    /// The next line with something on it, where a value or a key starts; a tab cannot indent one.
    fn line(&mut self) -> Option<Line> {
        while self.lines.get(self.at)?.blank() {
            self.at += 1;
        }
        let line = self.lines[self.at];
        if self.text[line.content..].starts_with('\t') {
            self.kept.fail(line.content);
        }
        Some(line)
    }

    fn content(&self, line: &Line) -> &str {
        &self.text[line.content..line.end]
    }

    /// Gives up at a place: nothing after it is read.
    fn stop(&mut self, at: usize) {
        self.kept.fail(at);
        self.at = self.lines.len();
    }

    /// Keeps a value for the aliases that name it, where there is room for the copy.
    fn anchor(&mut self, name: String, value: &Value, at: usize) {
        let (depth, bytes) = measured(value);
        self.kept.copies += bytes;
        if self.kept.copies > ROOM {
            return self.stop(at);
        }
        let value = value.clone();
        self.anchors.insert(name, Anchor { value, depth, bytes });
    }

    /// The value an alias names. Aliases of aliases double at each step, so their copies are counted.
    fn alias(&mut self, name: &str, at: usize) -> Value {
        let Some(anchor) = self.anchors.get(name) else {
            self.kept.fail(at);
            return Value::Null;
        };
        self.kept.copies += anchor.bytes;
        if self.kept.copies > ROOM || self.kept.depth + anchor.depth > NESTED {
            self.stop(at);
            return Value::Null;
        }
        anchor.value.clone()
    }

    /// A node at a deeper indent than `min`: a mapping, a list, or a scalar; null when nothing is there.
    fn node(&mut self, min: usize, at: String, key: Option<(usize, usize)>) -> Value {
        let Some(line) = self.line().filter(|line| line.indent >= min) else {
            return self.null(at, key);
        };
        if self.kept.depth == NESTED {
            self.stop(line.content);
            return self.null(at, key);
        }
        self.kept.depth += 1;
        let value = self.node_at(line, at, key);
        self.kept.depth -= 1;
        value
    }

    fn node_at(&mut self, line: Line, at: String, key: Option<(usize, usize)>) -> Value {
        let content = self.content(&line);
        if content == "-" || content.starts_with("- ") {
            return self.sequence(line.indent, at, key);
        }
        if key_end(content).is_some() {
            return self.mapping(line.indent, at, key);
        }
        // a scalar, a flow collection or an alias standing alone on its line
        let (value, from, to) = self.inline_value(line.content, line.indent.saturating_sub(1), &at);
        self.kept.keep(at, from, to, key);
        value
    }

    fn null(&mut self, at: String, key: Option<(usize, usize)>) -> Value {
        if let Some((from, to)) = key {
            self.kept.keep(at, from, to, key);
        }
        Value::Null
    }

    fn sequence(&mut self, indent: usize, at: String, key: Option<(usize, usize)>) -> Value {
        let mut items = Vec::new();
        let from = self.lines[self.at].content;
        let mut to = from;
        while let Some(line) = self.line() {
            let content = self.content(&line);
            if line.indent != indent || !(content == "-" || content.starts_with("- ")) {
                if line.indent > indent {
                    self.kept.fail(line.content);
                }
                break;
            }
            let path = self.kept.child(&at, &items.len().to_string());
            let after = &self.text[line.content + 1..line.end];
            let gap = after.len() - after.trim_start().len();
            let value = if after.trim().is_empty() {
                self.at += 1;
                let value = self.node(indent + 1, path.clone(), None);
                if !self.kept.spans.contains_key(&path) {
                    self.kept.keep(path.clone(), line.content, line.content + 1, None);
                }
                value
            } else {
                // the item's content re-read as a line of its own at its column
                let column = indent + 1 + gap;
                self.lines[self.at].content = line.content + 1 + gap;
                self.lines[self.at].indent = column;
                self.node(column, path.clone(), None)
            };
            if let Some(span) = self.kept.spans.get(&path) {
                to = to.max(span.to);
            }
            items.push(value);
        }
        self.kept.keep(at, from, to, key);
        Value::Array(items)
    }

    fn mapping(&mut self, indent: usize, at: String, key: Option<(usize, usize)>) -> Value {
        let mut out = Map::new();
        let mut merged: Vec<Map<String, Value>> = Vec::new();
        let from = self.lines[self.at].content;
        let mut to = from;
        while let Some(line) = self.line() {
            if line.indent != indent {
                if line.indent > indent {
                    self.kept.fail(line.content);
                }
                break;
            }
            let content = self.content(&line).to_owned();
            if content == "-" || content.starts_with("- ") {
                break;
            }
            let Some(end) = key_end(&content) else {
                self.kept.fail(line.content);
                break;
            };
            let raw_key = &content[..end];
            let name = if raw_key.starts_with(['"', '\'']) {
                yaml_quoted(raw_key)
            } else {
                raw_key.split_whitespace().collect::<Vec<_>>().join(" ")
            };
            let key_span = (line.content, line.content + end);
            let colon = end + content[end..].find(':').unwrap_or(0);
            let rest_at = line.content + colon + 1;
            let rest = self.text[rest_at..line.end].trim_start();
            let path = self.kept.child(&at, &name);
            let value = if rest.is_empty() || is_properties_only(rest) {
                let anchor = anchor_of(rest);
                self.at += 1;
                let value = match self.line() {
                    Some(n) if n.indent > indent => self.node(indent + 1, path.clone(), Some(key_span)),
                    Some(n)
                        if n.indent == indent && {
                            let c = self.content(&n);
                            c == "-" || c.starts_with("- ")
                        } =>
                    {
                        self.sequence(indent, path.clone(), Some(key_span))
                    }
                    _ => self.null(path.clone(), Some(key_span)),
                };
                if let Some(anchor) = anchor {
                    self.anchor(anchor, &value, rest_at);
                }
                value
            } else {
                let start = line.end - rest.len();
                let (value, vfrom, vto) = self.inline_value(start, indent, &path);
                self.kept.keep(path.clone(), vfrom, vto, Some(key_span));
                value
            };
            if let Some(span) = self.kept.spans.get(&path) {
                to = to.max(span.to);
            }
            if name == "<<" && !raw_key.starts_with(['"', '\'']) {
                self.kept.spans.remove(&path);
                merge(&mut merged, value);
                continue;
            }
            out.insert(name, value);
        }
        self.kept.keep(at, from, to, key);
        Value::Object(under(merged, out))
    }

    /// A value written after a key or a dash, from `start` on the current line: an alias, a
    /// flow collection, a quoted string, a block literal or a plain scalar, with its anchor and
    /// tag. Moves past every line it takes. `indent` is the indent of the line's key or dash.
    fn inline_value(&mut self, start: usize, indent: usize, at: &str) -> (Value, usize, usize) {
        let line = self.lines[self.at];
        let mut from = start;
        let mut anchor = None;
        // properties: an anchor and a tag, in either order
        loop {
            let rest = &self.text[from..line.end];
            if rest.starts_with('&') || rest.starts_with('!') {
                let len = rest.find([' ', '\t']).unwrap_or(rest.len());
                if rest.starts_with('&') {
                    anchor = Some(rest[1..len].to_owned());
                }
                from += len;
                from += self.text[from..line.end].len() - self.text[from..line.end].trim_start().len();
                if from >= line.end {
                    // the value is on the lines below
                    self.at += 1;
                    let value = self.node(indent + 1, at.to_owned(), None);
                    let to = self.kept.spans.get(at).map_or(from, |s| s.to);
                    if let Some(anchor) = anchor {
                        self.anchor(anchor, &value, start);
                    }
                    return (value, start, to);
                }
            } else {
                break;
            }
        }
        let rest = &self.text[from..line.end];
        let (value, to) = if let Some(name) = rest.strip_prefix('*') {
            let name = name.trim().to_owned();
            self.at += 1;
            (self.alias(&name, from), line.end)
        } else if rest.starts_with('[') || rest.starts_with('{') {
            let mut flow = Flow { doc: self, pos: from };
            let value = flow.value(at.to_owned(), None);
            let end = flow.pos;
            self.past(end);
            (value, end)
        } else if rest.starts_with('"') || rest.starts_with('\'') {
            let end = quoted_end(self.text, from).unwrap_or_else(|| {
                self.kept.fail(from);
                self.text.len()
            });
            self.past(end);
            (Value::String(yaml_quoted(&self.text[from..end])), end)
        } else if rest.starts_with('|') || rest.starts_with('>') {
            let folded = rest.starts_with('>');
            let strip = rest.contains('-');
            let keep = rest.contains('+');
            self.at += 1;
            let mut body: Vec<&str> = Vec::new();
            let mut to = line.end;
            let mut content_indent = None;
            while self.at < self.lines.len() {
                let l = self.lines[self.at];
                let raw = &self.text[l.start..l.start + self.line_len(self.at)];
                if raw.trim().is_empty() {
                    body.push("");
                    self.at += 1;
                    continue;
                }
                if l.indent <= indent {
                    break;
                }
                let ci = *content_indent.get_or_insert(l.indent);
                if l.indent < ci {
                    break;
                }
                body.push(&raw[ci.min(raw.len())..]);
                to = l.start + raw.trim_end().len();
                self.at += 1;
            }
            while body.last() == Some(&"") && !keep {
                body.pop();
            }
            let mut text = if folded {
                let mut out = String::new();
                for (i, l) in body.iter().enumerate() {
                    if i > 0 {
                        out.push(if l.is_empty() || body[i - 1].is_empty() {
                            '\n'
                        } else {
                            ' '
                        });
                    }
                    out.push_str(l);
                }
                out
            } else {
                body.join("\n")
            };
            if !strip && !text.is_empty() {
                text.push('\n');
            }
            (Value::String(text), to)
        } else {
            // a plain scalar, and its continuation lines deeper than its key
            let mut parts = vec![rest.to_owned()];
            let mut to = line.end;
            self.at += 1;
            while self.at < self.lines.len() {
                let l = self.lines[self.at];
                if l.blank() {
                    break;
                }
                let c = self.content(&l);
                if l.indent <= indent || key_end(c).is_some() || c.starts_with("- ") || c == "-" {
                    break;
                }
                parts.push(c.to_owned());
                to = l.end;
                self.at += 1;
            }
            if rest.contains(": ") || rest.ends_with(':') {
                self.kept.fail(from);
            }
            (yaml_scalar(&parts.join("\n"), self.version), to)
        };
        if let Some(anchor) = anchor {
            self.anchor(anchor, &value, from);
        }
        (value, from, to)
    }

    /// Past the lines a value takes that ends at `end`, with nothing after it on the last.
    fn past(&mut self, end: usize) {
        while self.at < self.lines.len() && self.lines[self.at].start + self.line_len(self.at) < end {
            self.at += 1;
        }
        if let Some(last) = self.lines.get(self.at).copied() {
            let after = self.text[end.min(last.end)..last.end].trim();
            if !after.is_empty() {
                self.kept.fail(last.end - after.len());
            }
        }
        self.at += 1;
    }

    fn line_len(&self, index: usize) -> usize {
        let start = self.lines[index].start;
        self.text[start..].find('\n').unwrap_or(self.text.len() - start)
    }
}

/// Whether a value is only an anchor or a tag, its node on the lines below.
fn is_properties_only(rest: &str) -> bool {
    rest.split_whitespace()
        .all(|w| w.starts_with('&') || w.starts_with('!'))
}

fn anchor_of(rest: &str) -> Option<String> {
    rest.split_whitespace()
        .find_map(|w| w.strip_prefix('&').map(str::to_owned))
}

/// The end of the quoted text at `from`, past its closing quote; none where it is never closed.
fn quoted_end(text: &str, from: usize) -> Option<usize> {
    let b = text.as_bytes();
    let quote = b[from];
    let mut i = from + 1;
    while i < b.len() {
        match b[i] {
            b'\\' if quote == b'"' => i += 2,
            c if c != quote => i += 1,
            // two single quotes stand for one
            _ if quote == b'\'' && b.get(i + 1) == Some(&quote) => i += 2,
            _ => return Some(i + 1),
        }
    }
    None
}

/// The end of the key a line's content starts with: a plain or quoted key and its `:`, followed
/// by a space or the line's end.
pub(crate) fn key_end(content: &str) -> Option<usize> {
    if content.starts_with('"') || content.starts_with('\'') {
        let end = quoted_end(content, 0)?;
        let after = content[end..].trim_start();
        return (after.starts_with(':') && after[1..].chars().next().is_none_or(char::is_whitespace)).then_some(end);
    }
    if content.starts_with(['[', '{', '&', '*', '!', '|', '>', '#', '%', '@', '`']) {
        return None;
    }
    let b = content.as_bytes();
    for i in 0..b.len() {
        if b[i] == b'#' && i > 0 && matches!(b[i - 1], b' ' | b'\t') {
            return None;
        }
        if b[i] == b':' && (i + 1 == b.len() || b[i + 1] == b' ' || b[i + 1] == b'\t') {
            let key = content[..i].trim_end();
            return (!key.is_empty()).then_some(key.len());
        }
    }
    None
}

/// A flow collection, `{ a: 1, b: [x, y] }`, read across lines.
struct Flow<'f, 'a> {
    doc: &'f mut Yaml<'a>,
    pos: usize,
}

impl Flow<'_, '_> {
    fn peek(&self) -> Option<u8> {
        self.doc.text.as_bytes().get(self.pos).copied()
    }

    fn space(&mut self) {
        let b = self.doc.text.as_bytes();
        while let Some(c) = b.get(self.pos) {
            match c {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                b'#' if self.pos > 0 && matches!(b[self.pos - 1], b' ' | b'\t' | b'\n') => {
                    self.pos += b[self.pos..].iter().take_while(|c| **c != b'\n').count();
                }
                _ => break,
            }
        }
    }

    fn fail(&mut self) {
        self.doc.kept.fail(self.pos);
    }

    fn value(&mut self, at: String, key: Option<(usize, usize)>) -> Value {
        self.space();
        if self.doc.kept.depth == NESTED {
            self.fail();
            return Value::Null;
        }
        self.doc.kept.depth += 1;
        let from = self.pos;
        let value = self.read(&at);
        self.doc.kept.depth -= 1;
        self.doc.kept.keep(at, from, self.pos, key);
        value
    }

    fn read(&mut self, at: &str) -> Value {
        match self.peek() {
            Some(b'{') => self.collection(at, true),
            Some(b'[') => self.collection(at, false),
            Some(b'"' | b'\'') => Value::String(self.scalar_text()),
            Some(b'*') => {
                let from = self.pos;
                let name = self.scalar_text();
                self.doc.alias(&name[1..], from)
            }
            Some(b'&' | b'!') => {
                // an anchor or a tag, then the value it is about
                let from = self.pos;
                let rest = &self.doc.text[from..];
                let word = &rest[..rest.find([' ', '\t', '\n', ',', ']', '}']).unwrap_or(rest.len())];
                let anchor = word.strip_prefix('&').map(str::to_owned);
                self.pos += word.len();
                self.space();
                let value = match self.ends() {
                    true => Value::Null,
                    false => self.value(at.to_owned(), None),
                };
                if let Some(anchor) = anchor {
                    self.doc.anchor(anchor, &value, from);
                }
                value
            }
            _ => {
                let start = self.pos;
                let text = self.scalar_text();
                if self.pos == start {
                    self.fail();
                }
                yaml_scalar(&text, self.doc.version)
            }
        }
    }

    /// Whether no value stands here before the next mark.
    fn ends(&self) -> bool {
        matches!(self.peek(), None | Some(b',' | b']' | b'}'))
    }

    /// Past the `:` of a pair; false where there is none.
    fn colon(&mut self) -> bool {
        self.space();
        let found = self.peek() == Some(b':');
        self.pos += usize::from(found);
        found
    }

    /// A pair's value after its colon, null where nothing stands there.
    fn held(&mut self, at: &str, name: &str, key: (usize, usize)) -> Value {
        let here = self.doc.kept.child(at, name);
        self.space();
        if self.ends() {
            self.doc.kept.keep(here, key.0, self.pos, Some(key));
            return Value::Null;
        }
        self.value(here, Some(key))
    }

    fn collection(&mut self, at: &str, mapping: bool) -> Value {
        let close = if mapping { b'}' } else { b']' };
        self.pos += 1;
        let mut map = Map::new();
        let mut merged = Vec::new();
        let mut list = Vec::new();
        loop {
            self.space();
            match self.peek() {
                None => {
                    self.fail();
                    break;
                }
                Some(c) if c == close => {
                    self.pos += 1;
                    break;
                }
                _ => {}
            }
            let from = self.pos;
            if mapping {
                let name = self.scalar_text();
                let key = (from, self.pos);
                if self.colon() {
                    let held = self.held(at, &name, key);
                    if self.doc.text[from..].starts_with("<<") {
                        merge(&mut merged, held);
                    } else {
                        map.insert(name, held);
                    }
                } else {
                    let here = self.doc.kept.child(at, &name);
                    self.doc.kept.keep(here, from, self.pos, Some(key));
                    map.insert(name, Value::Null);
                }
            } else {
                let here = self.doc.kept.child(at, &list.len().to_string());
                let held = self.value(here.clone(), None);
                let key = (from, self.pos);
                // `[a: 1]` holds a mapping of one pair
                list.push(if self.doc.kept.error.is_none() && self.colon() {
                    let name = match held {
                        Value::String(text) => text,
                        _ => self.doc.text[from..key.1].trim().to_owned(),
                    };
                    let held = self.held(&here, &name, key);
                    self.doc.kept.keep(here, from, self.pos, None);
                    Value::Object(Map::from_iter([(name, held)]))
                } else {
                    held
                });
            }
            self.space();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(c) if c == close => {}
                _ => self.fail(),
            }
            if self.doc.kept.error.is_some() {
                break;
            }
        }
        match mapping {
            true => Value::Object(under(merged, map)),
            false => Value::Array(list),
        }
    }

    /// A key or a scalar in flow: quoted, or plain up to its next mark.
    fn scalar_text(&mut self) -> String {
        let text = self.doc.text;
        let b = text.as_bytes();
        let from = self.pos;
        if matches!(self.peek(), Some(b'"' | b'\'')) {
            self.pos = quoted_end(text, from).unwrap_or(text.len());
            return yaml_quoted(&text[from..self.pos]);
        }
        while let Some(c) = b.get(self.pos) {
            if matches!(c, b',' | b'[' | b']' | b'{' | b'}' | b'\n')
                || (*c == b':' && matches!(b.get(self.pos + 1), None | Some(b' ' | b'\n' | b',' | b']' | b'}')))
            {
                break;
            }
            self.pos += 1;
        }
        text[from..self.pos].trim().to_owned()
    }
}

/// The mappings a `<<` names, one or a list of them.
fn merge(into: &mut Vec<Map<String, Value>>, value: Value) {
    match value {
        Value::Object(map) => into.push(map),
        Value::Array(list) => into.extend(list.into_iter().filter_map(|one| match one {
            Value::Object(map) => Some(map),
            _ => None,
        })),
        _ => {}
    }
}

/// A mapping's own keys over those merged in, the first merged over the later ones.
fn under(merged: Vec<Map<String, Value>>, own: Map<String, Value>) -> Map<String, Value> {
    if merged.is_empty() {
        return own;
    }
    let mut all = Map::new();
    for one in merged.into_iter().rev().chain([own]) {
        all.extend(one);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn plain_scalars_read_as_yaml_1_1_reads_them_when_asked() {
        let old = |s: &str| yaml_scalar(s, YamlVersion::V1_1);
        let new = |s: &str| yaml_scalar(s, YamlVersion::V1_2);
        for word in ["y", "Y", "yes", "Yes", "YES", "on", "On", "ON", "true"] {
            assert_eq!(old(word), json!(true), "{word}");
        }
        for word in ["n", "N", "no", "No", "NO", "off", "Off", "OFF", "false"] {
            assert_eq!(old(word), json!(false), "{word}");
        }
        assert_eq!(old("~"), Value::Null);
        let cases = [
            ("010", json!(8)),
            ("-010", json!(-8)),
            ("0o10", json!("0o10")),
            ("0b101", json!(5)),
            ("0x1_f", json!(31)),
            ("1_000", json!(1000)),
            ("0", json!(0)),
            ("09", json!("09")),
            ("1:30", json!(90)),
            ("-1:30", json!(-90)),
            ("1:30.5", json!(90.5)),
            ("1_000.5", json!(1000.5)),
            (".5", json!(0.5)),
            ("nightly-export", json!("nightly-export")),
        ];
        for (word, value) in cases {
            assert_eq!(old(word), value, "{word}");
        }
        // YAML 1.2 reads the same words as strings and numbers by its core schema
        assert_eq!(
            [new("yes"), new("off"), new("010"), new("0o10")],
            [json!("yes"), json!("off"), json!(10), json!(8)]
        );
        assert_eq!(
            [new("0b101"), new("1_000"), new("1:30")],
            [json!("0b101"), json!("1_000"), json!("1:30")]
        );
    }

    #[test]
    fn a_document_reads_by_its_version() {
        let text = "code: nightly-export\npaused: yes\nsteps:\n  - name: fetch\n    retries: 010\n  - {name: upload, on: off}\n";
        assert_eq!(
            read_yaml(text, YamlVersion::V1_1).value,
            Some(json!({"code": "nightly-export", "paused": true,
                "steps": [{"name": "fetch", "retries": 8}, {"name": "upload", "on": false}]}))
        );
        assert_eq!(
            read_yaml(text, YamlVersion::V1_2).value,
            Some(json!({"code": "nightly-export", "paused": "yes",
                "steps": [{"name": "fetch", "retries": 10}, {"name": "upload", "on": "off"}]}))
        );
    }

    #[test]
    fn json_reads_with_spans() {
        let text = r#"{"name": "nightly-export", "steps": [{"id": "fetch"}]}"#;
        let read = read_json(text);
        assert_eq!(
            read.value,
            Some(json!({"name": "nightly-export", "steps": [{"id": "fetch"}]}))
        );
        assert!(read.broken.is_none());
        let span = read.spans["/steps/0/id"];
        assert_eq!(&text[span.from..span.to], "\"fetch\"");
        assert_eq!(&text[span.key.unwrap().0..span.key.unwrap().1], "\"id\"");
    }

    #[test]
    fn broken_json_says_where() {
        let read = read_json("{\"name\": \"x\",\n \"steps\" [] }");
        assert!(read.broken.is_some());
        assert_eq!(read.broken.unwrap().0, 23);
    }

    #[test]
    fn yaml_reads_mappings_lists_and_scalars() {
        let text = "name: nightly-export\nretries: 2\nsteps:\n  - id: fetch\n    kind: fetch\n  - id: upload\n    needs: [fetch]\nnote: |\n  line one\n  line two\nflag: true\n";
        let read = read_yaml(text, YamlVersion::V1_2);
        assert!(read.broken.is_none(), "{:?}", read.broken);
        assert_eq!(
            read.value,
            Some(json!({
                "name": "nightly-export",
                "retries": 2,
                "steps": [{"id": "fetch", "kind": "fetch"}, {"id": "upload", "needs": ["fetch"]}],
                "note": "line one\nline two\n",
                "flag": true
            }))
        );
        let span = read.spans["/steps/1/id"];
        assert_eq!(&text[span.from..span.to], "upload");
        let key = read.spans["/steps/1/needs"].key.unwrap();
        assert_eq!(&text[key.0..key.1], "needs");
    }

    #[test]
    fn yaml_lists_at_the_key_s_indent_anchors_and_streams() {
        let text = "base: &b\n  retries: 1\nsteps:\n- id: a\n  <<: *b\n---\nname: two\n";
        let read = read_yaml(text, YamlVersion::V1_2);
        assert!(read.broken.is_none(), "{:?}", read.broken);
        assert_eq!(
            read.value,
            Some(json!({"base": {"retries": 1}, "steps": [{"id": "a", "retries": 1}]}))
        );
        assert_eq!(read.documents.len(), 2);
        assert_eq!(read.documents[1].0, json!({"name": "two"}));
    }

    #[test]
    fn broken_yaml_says_where() {
        let read = read_yaml("name: x\n  bad: 1\n", YamlVersion::V1_2);
        assert!(read.broken.is_some());
    }

    fn yaml(text: &str) -> ReadDocument {
        read_yaml(text, YamlVersion::V1_2)
    }

    #[test]
    fn a_document_nested_past_the_limit_is_broken_there() {
        let deep = 50_000;
        assert!(read_json(&"[".repeat(deep)).broken.is_some());
        assert!(read_json(&"{\"a\":".repeat(deep)).broken.is_some());
        assert!(yaml(&"[".repeat(deep)).broken.is_some());
        assert!(yaml(&"{a: ".repeat(deep)).broken.is_some());
        assert!(yaml(&"- ".repeat(deep)).broken.is_some());
        assert!(yaml(&"!t ".repeat(deep)).broken.is_none());
        assert!(yaml(&format!("[{}", "!t ".repeat(deep))).broken.is_some());
        let steps: String = (0..2000).map(|n| format!("{}a:\n", " ".repeat(n))).collect();
        assert!(yaml(&steps).broken.is_some());
        let fits = format!("{}1{}", "[".repeat(90), "]".repeat(90));
        assert!(read_json(&fits).broken.is_none() && yaml(&fits).broken.is_none());
    }

    #[test]
    fn aliases_that_double_are_stopped() {
        let doubled: String = (1..60)
            .map(|n| format!("a{n}: &a{n} [*a{}, *a{}]\n", n - 1, n - 1))
            .collect();
        assert!(yaml(&format!("a0: &a0 [x, x]\n{doubled}")).broken.is_some());
        let chained: String = (1..5000).map(|n| format!("a{n}: &a{n} [*a{}]\n", n - 1)).collect();
        assert!(yaml(&format!("a0: &a0 [x]\n{chained}")).broken.is_some());
        let long = "x".repeat(500_000);
        assert!(
            yaml(&format!("a: &a {long}\nb: [{}]", "*a, ".repeat(5000)))
                .broken
                .is_some()
        );
    }

    #[test]
    fn a_long_key_over_many_values_keeps_the_room_small() {
        let text = format!("{{\"{}\": [{}1]}}", "k".repeat(100_000), "1,".repeat(100_000));
        let read = read_json(&text);
        assert!(read.broken.is_none());
        assert!(read.spans.keys().map(String::len).sum::<usize>() < 1_000_000);
    }

    #[test]
    fn a_tab_is_text_in_a_block_and_wrong_as_an_indent() {
        let read = yaml("run: |\n  \techo hi\n  done\nsay: \"a\n \tb\"\n");
        assert_eq!(read.broken, None);
        assert_eq!(read.value.unwrap()["run"], json!("\techo hi\ndone\n"));
        assert_eq!(yaml("a:\n\tb: 1\n").broken, Some((3, 4)));
    }

    #[test]
    fn flow_collections_read_aliases_anchors_and_pairs() {
        let read = yaml(
            "build: &build {id: compile}\nenv: &env {TEAM: harbor}\nall:\n  <<: [*build, *env]\nneeds: [*build, &x lint, *x]\n",
        );
        assert_eq!(read.broken, None);
        let value = read.value.unwrap();
        assert_eq!(value["all"], json!({"TEAM": "harbor", "id": "compile"}));
        assert_eq!(value["needs"], json!([{"id": "compile"}, "lint", "lint"]));
        let read = yaml("on: [push: 1, 'it''s': [2], a: , b]\nmap: {a: , <<: {c: 1}, \"d\":2}");
        assert_eq!(read.broken, None);
        let value = read.value.unwrap();
        assert_eq!(value["on"], json!([{"push": 1}, {"it's": [2]}, {"a": null}, "b"]));
        assert_eq!(value["map"], json!({"c": 1, "a": null, "d": 2}));
        assert!(yaml("a: *nowhere").broken.is_some());
    }

    #[test]
    fn a_broken_flow_keeps_its_places_in_the_text() {
        for text in ["{a:", "[", "{a: [1, å", "{å", "[&", "{\"å"] {
            let read = yaml(text);
            assert!(read.broken.is_some(), "{text}");
            assert!(
                read.spans.values().all(|span| text.get(span.from..span.to).is_some()),
                "{text}"
            );
        }
    }
}
