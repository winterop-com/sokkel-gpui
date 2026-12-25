//! JSON as the web reads and writes it: `JSON.parse`, with JavaScriptCore's words for what it
//! cannot read and an object's keys in the order JavaScript keeps them, and `JSON.stringify` with
//! and without its indent.

use serde_json::{Map, Value};

use crate::js::number_to_string;

/// How deep a text's objects and lists may nest: more than a resource ever does, and no more than
/// every walk over one has room for.
const MAX_DEPTH: usize = 128;

/// The index a key names where it is one, as an array index is: a whole number below 2^32 - 1
/// written without leading zeros.
fn index_of_key(key: &str) -> Option<u32> {
    if key.is_empty() || (key.len() > 1 && key.starts_with('0')) || !key.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    key.parse::<u64>()
        .ok()
        .filter(|value| *value < 4_294_967_295)
        .map(|value| value as u32)
}

/// An object's entries in the order JavaScript keeps them.
fn ordered(entries: Map<String, Value>) -> Map<String, Value> {
    let (mut indexes, rest): (Vec<_>, Vec<_>) = entries.into_iter().partition(|(key, _)| index_of_key(key).is_some());
    indexes.sort_by_key(|(key, _)| index_of_key(key));
    indexes.extend(rest);
    indexes.into_iter().collect()
}

/// A text read as `JSON.parse` reads it, or the words JavaScriptCore refuses it with.
pub fn parse_json(text: &str) -> Result<Value, String> {
    let mut parser = JsonParser {
        chars: text.chars().collect(),
        at: 0,
        depth: 0,
    };
    let value = parser.value()?;
    parser.space();
    if parser.at < parser.chars.len() {
        return Err(parser.fail("Unable to parse JSON string"));
    }
    Ok(value)
}

/// What a JSON document is read into, a token at a time, as JavaScriptCore's parser reads it.
enum Token {
    Open(char),
    Close(char),
    Comma,
    Colon,
    Text(String),
    Number(f64),
    Word(String),
    End,
}

struct JsonParser {
    chars: Vec<char>,
    at: usize,
    depth: usize,
}

impl JsonParser {
    fn fail(&self, message: &str) -> String {
        format!("JSON Parse error: {message}")
    }

    fn space(&mut self) {
        while self.at < self.chars.len() && matches!(self.chars[self.at], ' ' | '\t' | '\n' | '\r') {
            self.at += 1;
        }
    }

    fn token(&mut self) -> Result<Token, String> {
        self.space();
        let Some(&c) = self.chars.get(self.at) else {
            return Ok(Token::End);
        };
        match c {
            '{' | '[' => {
                self.at += 1;
                Ok(Token::Open(c))
            }
            '}' | ']' => {
                self.at += 1;
                Ok(Token::Close(c))
            }
            ',' => {
                self.at += 1;
                Ok(Token::Comma)
            }
            ':' => {
                self.at += 1;
                Ok(Token::Colon)
            }
            '"' => self.text(),
            '\'' => Err(self.fail("Single quotes (') are not allowed in JSON")),
            '-' | '0'..='9' => self.number(),
            c if c.is_ascii_alphabetic() || c == '_' || c == '$' => {
                let start = self.at;
                while self
                    .chars
                    .get(self.at)
                    .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '$')
                {
                    self.at += 1;
                }
                Ok(Token::Word(self.chars[start..self.at].iter().collect()))
            }
            '.' => Err(self.fail("Unexpected token '.'")),
            _ => Err(self.fail(&format!("Unrecognized token '{c}'"))),
        }
    }

    fn number(&mut self) -> Result<Token, String> {
        let start = self.at;
        if self.chars[self.at] == '-' {
            self.at += 1;
            if !self.chars.get(self.at).is_some_and(char::is_ascii_digit) {
                return Err(self.fail("Invalid number"));
            }
        }
        if self.chars[self.at] == '0' {
            self.at += 1;
        } else {
            while self.chars.get(self.at).is_some_and(char::is_ascii_digit) {
                self.at += 1;
            }
        }
        if self.chars.get(self.at) == Some(&'.') {
            self.at += 1;
            if !self.chars.get(self.at).is_some_and(char::is_ascii_digit) {
                return Err(self.fail("Invalid digits after decimal point"));
            }
            while self.chars.get(self.at).is_some_and(char::is_ascii_digit) {
                self.at += 1;
            }
        }
        if matches!(self.chars.get(self.at), Some('e' | 'E')) {
            let before = self.at;
            self.at += 1;
            if matches!(self.chars.get(self.at), Some('+' | '-')) {
                self.at += 1;
            }
            if self.chars.get(self.at).is_some_and(char::is_ascii_digit) {
                while self.chars.get(self.at).is_some_and(char::is_ascii_digit) {
                    self.at += 1;
                }
            } else {
                self.at = before;
            }
        }
        let written: String = self.chars[start..self.at].iter().collect();
        Ok(Token::Number(written.parse::<f64>().unwrap_or(f64::NAN)))
    }

    fn text(&mut self) -> Result<Token, String> {
        self.at += 1;
        let mut out = String::new();
        let mut units: Vec<u16> = Vec::new();
        let flush = |units: &mut Vec<u16>, out: &mut String| {
            if !units.is_empty() {
                out.push_str(&String::from_utf16_lossy(units));
                units.clear();
            }
        };
        loop {
            let Some(&c) = self.chars.get(self.at) else {
                return Err(self.fail("Unterminated string"));
            };
            match c {
                '"' => {
                    self.at += 1;
                    flush(&mut units, &mut out);
                    return Ok(Token::Text(out));
                }
                '\\' => {
                    let Some(&next) = self.chars.get(self.at + 1) else {
                        return Err(self.fail("Unterminated string"));
                    };
                    let plain = match next {
                        '"' => Some('"'),
                        '\\' => Some('\\'),
                        '/' => Some('/'),
                        'b' => Some('\u{8}'),
                        'f' => Some('\u{c}'),
                        'n' => Some('\n'),
                        'r' => Some('\r'),
                        't' => Some('\t'),
                        'u' => None,
                        other => return Err(self.fail(&format!("Invalid escape character {other}"))),
                    };
                    if let Some(plain) = plain {
                        flush(&mut units, &mut out);
                        out.push(plain);
                        self.at += 2;
                        continue;
                    }
                    let hex: String = self.chars[self.at + 2..(self.at + 6).min(self.chars.len())]
                        .iter()
                        .collect();
                    match u16::from_str_radix(&hex, 16) {
                        Ok(unit) if hex.len() == 4 && hex.chars().all(|c| c.is_ascii_hexdigit()) => {
                            units.push(unit);
                            self.at += 6;
                        }
                        _ => {
                            let shown: String = self.chars[self.at..(self.at + 6).min(self.chars.len())]
                                .iter()
                                .collect();
                            return Err(self.fail(&format!("\"{shown}\" is not a valid unicode escape")));
                        }
                    }
                }
                c if (c as u32) < 0x20 => return Err(self.fail("Unterminated string")),
                c => {
                    flush(&mut units, &mut out);
                    out.push(c);
                    self.at += 1;
                }
            }
        }
    }

    /// A value where one must stand.
    fn value(&mut self) -> Result<Value, String> {
        let token = self.token()?;
        self.value_from(token)
    }

    fn value_from(&mut self, token: Token) -> Result<Value, String> {
        match token {
            Token::Open(_) if self.depth == MAX_DEPTH => Err(self.fail("The text is nested too deeply")),
            Token::Open(open) => {
                self.depth += 1;
                let read = if open == '[' { self.array() } else { self.object() };
                self.depth -= 1;
                read
            }
            Token::Text(text) => Ok(Value::String(text)),
            Token::Number(value) => Ok(json_number(value)),
            Token::Word(word) => match word.as_str() {
                "true" => Ok(Value::Bool(true)),
                "false" => Ok(Value::Bool(false)),
                "null" => Ok(Value::Null),
                _ => Err(self.fail(&format!("Unexpected identifier \"{word}\""))),
            },
            Token::End => Err(self.fail("Unexpected EOF")),
            Token::Close(c) => Err(self.fail(&format!("Unexpected token '{c}'"))),
            Token::Comma => Err(self.fail("Unexpected token ','")),
            Token::Colon => Err(self.fail("Unexpected token ':'")),
        }
    }

    /// A token after a value, where an error of its own says no more than that the close was
    /// wanted; where a key stands, the error is the lexer's, as JavaScriptCore puts the lexer's
    /// words first (`{'a': 1}` is refused for its single quotes).
    fn after(&mut self) -> Option<Token> {
        self.token().ok()
    }

    fn array(&mut self) -> Result<Value, String> {
        let mut items = Vec::new();
        let first = self.token()?;
        if matches!(first, Token::Close(']')) {
            return Ok(Value::Array(items));
        }
        items.push(self.value_from(first)?);
        loop {
            match self.after() {
                Some(Token::Close(']')) => return Ok(Value::Array(items)),
                Some(Token::Comma) => {
                    let next = self.token()?;
                    if matches!(next, Token::Close(']')) {
                        return Err(self.fail("Unexpected comma at the end of array expression"));
                    }
                    items.push(self.value_from(next)?);
                }
                _ => return Err(self.fail("Expected ']'")),
            }
        }
    }

    fn object(&mut self) -> Result<Value, String> {
        let mut entries: Map<String, Value> = Map::new();
        let first = self.token()?;
        let mut key = match first {
            Token::Close('}') => return Ok(Value::Object(entries)),
            Token::Text(key) => key,
            _ => return Err(self.fail("Expected '}'")),
        };
        loop {
            if !matches!(self.after(), Some(Token::Colon)) {
                return Err(self.fail("Expected ':' before value in object property definition"));
            }
            let value = self.value()?;
            entries.insert(key, value);
            match self.after() {
                Some(Token::Close('}')) => return Ok(Value::Object(ordered(entries))),
                Some(Token::Comma) => match self.token()? {
                    Token::Text(next) => key = next,
                    _ => return Err(self.fail("Property name must be a string literal")),
                },
                _ => return Err(self.fail("Expected '}'")),
            }
        }
    }
}

/// A number as JSON holds it: a whole one as an integer, so it is written without a point.
pub fn json_number(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        Value::from(value as i64)
    } else {
        serde_json::Number::from_f64(value).map_or(Value::Null, Value::Number)
    }
}

fn quote_into(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// A text as `JSON.stringify` quotes it.
pub fn quote(text: &str) -> String {
    let mut out = String::new();
    quote_into(text, &mut out);
    out
}

fn write_json(value: &Value, indent: usize, depth: usize, out: &mut String) {
    let pad = |out: &mut String, depth: usize| {
        if indent > 0 {
            out.push('\n');
            out.push_str(&" ".repeat(indent * depth));
        }
    };
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(figure) => {
            let value = figure.as_f64().unwrap_or(0.0);
            out.push_str(&if value.is_finite() {
                number_to_string(value)
            } else {
                "null".to_owned()
            });
        }
        Value::String(text) => quote_into(text, out),
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (at, item) in items.iter().enumerate() {
                if at > 0 {
                    out.push(',');
                }
                pad(out, depth + 1);
                write_json(item, indent, depth + 1, out);
            }
            pad(out, depth);
            out.push(']');
        }
        Value::Object(fields) => {
            if fields.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (at, (key, item)) in fields.iter().enumerate() {
                if at > 0 {
                    out.push(',');
                }
                pad(out, depth + 1);
                quote_into(key, out);
                out.push(':');
                if indent > 0 {
                    out.push(' ');
                }
                write_json(item, indent, depth + 1, out);
            }
            pad(out, depth);
            out.push('}');
        }
    }
}

/// A value as `JSON.stringify(value)` writes it.
pub fn stringify(value: &Value) -> String {
    let mut out = String::new();
    write_json(value, 0, 0, &mut out);
    out
}

/// A value as `JSON.stringify(value, null, 2)` writes it.
pub fn pretty(value: &Value) -> String {
    let mut out = String::new();
    write_json(value, 2, 0, &mut out);
    out
}
