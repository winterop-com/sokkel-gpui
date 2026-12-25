//! A FHIRPath expression cut into the grammar's tokens, with the words ANTLR's lexer has for what
//! is none.

/// A token's type by its number in the grammar, which orders the words of an error.
pub type Kind = u8;

pub const EOF: Kind = 0;
pub const DOT: Kind = 1;
pub const OPEN_INDEX: Kind = 2;
pub const CLOSE_INDEX: Kind = 3;
pub const PLUS: Kind = 4;
pub const MINUS: Kind = 5;
pub const IS: Kind = 11;
pub const AS: Kind = 12;
pub const OPEN: Kind = 28;
pub const CLOSE: Kind = 29;
pub const OPEN_BRACE: Kind = 30;
pub const CLOSE_BRACE: Kind = 31;
pub const TRUE: Kind = 32;
pub const FALSE: Kind = 33;
pub const PERCENT: Kind = 34;
pub const THIS: Kind = 35;
pub const INDEX: Kind = 36;
pub const TOTAL: Kind = 37;
pub const SORT: Kind = 38;
pub const SORT_QUOTED: Kind = 39;
pub const COMMA: Kind = 40;
pub const ASC: Kind = 41;
pub const DESC: Kind = 42;
pub const COLON: Kind = 43;
pub const YEAR: Kind = 44;
pub const MILLISECONDS: Kind = 59;
pub const DATE: Kind = 60;
pub const DATETIME: Kind = 61;
pub const TIME: Kind = 62;
pub const IDENTIFIER: Kind = 63;
pub const DELIMITED: Kind = 64;
pub const STRING: Kind = 65;
pub const INTEGER: Kind = 66;
pub const DECIMAL: Kind = 67;
pub const LONG: Kind = 68;

/// The tokens written one way, in the grammar's order from 1.
const LITERALS: [&str; 59] = [
    ".",
    "[",
    "]",
    "+",
    "-",
    "*",
    "/",
    "div",
    "mod",
    "&",
    "is",
    "as",
    "|",
    "<=",
    "<",
    ">",
    ">=",
    "=",
    "~",
    "!=",
    "!~",
    "in",
    "contains",
    "and",
    "or",
    "xor",
    "implies",
    "(",
    ")",
    "{",
    "}",
    "true",
    "false",
    "%",
    "$this",
    "$index",
    "$total",
    "sort",
    "`sort`",
    ",",
    "asc",
    "desc",
    ":",
    "year",
    "month",
    "week",
    "day",
    "hour",
    "minute",
    "second",
    "millisecond",
    "years",
    "months",
    "weeks",
    "days",
    "hours",
    "minutes",
    "seconds",
    "milliseconds",
];

const CLASSES: [&str; 9] = [
    "DATE",
    "DATETIME",
    "TIME",
    "IDENTIFIER",
    "DELIMITEDIDENTIFIER",
    "STRING",
    "INTEGER",
    "DECIMAL",
    "LONGNUMBER",
];

/// A token type as an error names it.
pub fn kind_name(kind: Kind) -> String {
    match kind {
        EOF => "<EOF>".to_owned(),
        1..=59 => format!("'{}'", LITERALS[usize::from(kind) - 1]),
        _ => CLASSES
            .get(usize::from(kind) - 60)
            .copied()
            .unwrap_or_default()
            .to_owned(),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Token {
    pub kind: Kind,
    /// Where it stands in the expression, in bytes.
    pub start: usize,
    pub end: usize,
    /// Its line from 1 and its column from 0, in UTF-16 units.
    pub line: usize,
    pub column: usize,
}

/// An error of the lexer or the parser, before the token it is about.
#[derive(Clone, Debug)]
pub struct Fault {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

/// A text in quotes with its line breaks and tabs written out, as ANTLR quotes the input.
pub fn quoted(text: &str) -> String {
    let text = text.replace('\n', "\\n").replace('\r', "\\r").replace('\t', "\\t");
    format!("'{text}'")
}

/// How far a run of bytes `ok` holds for goes from the start of `rest`.
fn run(rest: &[u8], ok: impl Fn(&u8) -> bool) -> usize {
    rest.iter().take_while(|byte| ok(byte)).count()
}

/// `count` digits after `lead`, as much of it as is there.
fn digits_after(rest: &[u8], lead: u8, count: usize) -> Option<usize> {
    let ok = rest.first() == Some(&lead) && rest.len() > count && rest[1..=count].iter().all(u8::is_ascii_digit);
    ok.then_some(count + 1)
}

/// `hh(:mm(:ss(.f+)?)?)?` and how long it is.
fn time_len(rest: &[u8]) -> Option<usize> {
    if rest.len() < 2 || !rest[..2].iter().all(u8::is_ascii_digit) {
        return None;
    }
    let mut len = 2;
    for _ in 0..2 {
        let Some(more) = digits_after(&rest[len..], b':', 2) else {
            return Some(len);
        };
        len += more;
    }
    if rest.get(len) == Some(&b'.') {
        let fraction = run(&rest[len + 1..], u8::is_ascii_digit);
        if fraction > 0 {
            len += 1 + fraction;
        }
    }
    Some(len)
}

/// A date, a date and time or a time after its `@`, and how long it is with it.
fn temporal(rest: &[u8]) -> Option<(Kind, usize)> {
    if rest.get(1) == Some(&b'T') {
        return Some((TIME, 2 + time_len(&rest[2..])?));
    }
    let mut len = digits_after(rest, b'@', 4)?;
    for _ in 0..2 {
        let Some(more) = digits_after(&rest[len..], b'-', 2) else {
            break;
        };
        len += more;
    }
    if rest.get(len) != Some(&b'T') {
        return Some((DATE, len));
    }
    len += 1;
    if let Some(time) = time_len(&rest[len..]) {
        len += time;
        let zone = &rest[len..];
        let sign = zone.first().copied().unwrap_or_default();
        if sign == b'Z' {
            len += 1;
        } else if (sign == b'+' || sign == b'-')
            && let Some(hours) = digits_after(zone, sign, 2)
            && let Some(minutes) = digits_after(&zone[hours..], b':', 2)
        {
            len += hours + minutes;
        }
    }
    Some((DATETIME, len))
}

/// Where a text quoted by the quote it starts with ends, if it does. A quote after a backslash
/// closes it only where no other does.
fn quoted_len(rest: &[u8]) -> Option<usize> {
    let quote = rest[0];
    let mut at = 1;
    let mut escaped = None;
    while at < rest.len() {
        if rest[at] == b'\\' {
            if rest.get(at + 1) == Some(&quote) {
                escaped = Some(at + 2);
            }
            at += 2;
        } else if rest[at] == quote {
            return Some(at + 1);
        } else {
            at += 1;
        }
    }
    escaped
}

/// The token `rest` starts with and its length, or how much of it an error is about.
fn token(rest: &str) -> Result<(Kind, usize), usize> {
    let bytes = rest.as_bytes();
    let first = bytes[0];
    if first.is_ascii_alphabetic() || first == b'_' {
        let len = run(bytes, |byte| byte.is_ascii_alphanumeric() || *byte == b'_');
        let word = LITERALS.iter().position(|one| *one == &rest[..len]);
        return Ok((word.map_or(IDENTIFIER, |at| at as Kind + 1), len));
    }
    if first.is_ascii_digit() {
        let len = run(bytes, u8::is_ascii_digit);
        if bytes.get(len) == Some(&b'L') {
            return Ok((LONG, len + 1));
        }
        let fraction = match bytes.get(len) {
            Some(b'.') => run(&bytes[len + 1..], u8::is_ascii_digit),
            _ => 0,
        };
        return Ok(if fraction > 0 {
            (DECIMAL, len + 1 + fraction)
        } else {
            (INTEGER, len)
        });
    }
    match first {
        b'\'' => quoted_len(bytes).map(|len| (STRING, len)).ok_or(rest.len()),
        b'`' => match quoted_len(bytes) {
            Some(len) if &rest[..len] == "`sort`" => Ok((SORT_QUOTED, len)),
            Some(len) => Ok((DELIMITED, len)),
            None => Err(rest.len()),
        },
        b'@' => temporal(bytes).ok_or_else(|| {
            // what could still have become one, and the character that ended it
            let start = usize::from(bytes.get(1) == Some(&b'T')) + 1;
            start + run(&bytes[start..], u8::is_ascii_digit) + 1
        }),
        _ => {
            let written = LITERALS
                .iter()
                .enumerate()
                .filter(|(_, one)| rest.starts_with(**one))
                .max_by_key(|(_, one)| one.len());
            if let Some((at, one)) = written {
                return Ok((at as Kind + 1, one.len()));
            }
            let begun = LITERALS
                .iter()
                .filter(|one| one.as_bytes()[0] == first)
                .map(|one| one.bytes().zip(bytes).take_while(|(a, b)| a == *b).count())
                .max()
                .unwrap_or(0);
            Err(begun + 1)
        }
    }
}

/// How much of `rest` is nothing to the parser: spaces and comments.
fn hidden(rest: &str) -> usize {
    let bytes = rest.as_bytes();
    let spaces = run(bytes, |byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'));
    if spaces > 0 {
        spaces
    } else if rest.starts_with("//") {
        rest.find(['\r', '\n']).unwrap_or(rest.len())
    } else if let Some(inside) = rest.strip_prefix("/*") {
        inside.find("*/").map_or(0, |at| at + 4)
    } else {
        0
    }
}

/// An expression's tokens, the last its end, and what is none of them.
pub fn lex(text: &str) -> (Vec<Token>, Vec<Fault>) {
    let mut tokens = Vec::new();
    let mut faults = Vec::new();
    let (mut at, mut line, mut column) = (0, 1, 0);
    loop {
        let rest = &text[at..];
        let skipped = hidden(rest);
        let mut len = skipped;
        if skipped == 0 {
            if rest.is_empty() {
                tokens.push(Token {
                    kind: EOF,
                    start: at,
                    end: at,
                    line,
                    column,
                });
                return (tokens, faults);
            }
            match token(rest) {
                Ok((kind, found)) => {
                    len = found;
                    tokens.push(Token {
                        kind,
                        start: at,
                        end: at + len,
                        line,
                        column,
                    });
                }
                Err(found) => {
                    // whole characters, and no more than there are
                    len = (found..rest.len())
                        .find(|end| rest.is_char_boundary(*end))
                        .unwrap_or(rest.len());
                    faults.push(Fault {
                        line,
                        column,
                        message: format!("token recognition error at: {}", quoted(&rest[..len])),
                    });
                }
            }
        }
        for c in rest[..len].chars() {
            if c == '\n' {
                line += 1;
                column = 0;
            } else {
                column += c.len_utf16();
            }
        }
        at += len;
    }
}
