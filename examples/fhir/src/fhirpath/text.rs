//! The functions over texts, counted in UTF-16 units as JavaScript counts them, and its regular
//! expressions put as the `regex` crate reads them.

use std::rc::Rc;

use regex::{Regex, RegexBuilder};

use super::eval::{Engine, MAX_TEXT, Out, Scope, list, none};
use super::functions::{Params, Shape};
use super::math::{joined, single};
use super::value::{Item, List, Val};
use crate::js::{base64_decode, base64_encode, byte_at, len16, trim};
use crate::json::quote;

const ESCAPES: [(char, &str); 5] = [
    ('&', "&amp;"),
    ('<', "&lt;"),
    ('>', "&gt;"),
    ('"', "&quot;"),
    ('\'', "&#39;"),
];

pub fn run<'a>(
    engine: &Engine<'a, '_>,
    _: &mut Scope<'a>,
    name: &str,
    input: &List<'a>,
    params: &Params<'a, '_>,
) -> Out<List<'a>> {
    if name == "join" {
        let mut parts: Vec<&str> = Vec::new();
        for item in input.iter() {
            match item.data() {
                Val::Str(text) => parts.push(text),
                Val::Null => {}
                _ => return Err("Join requires a collection of strings.".to_owned()),
            }
        }
        if parts.is_empty() {
            return Ok(none());
        }
        let between = params.text(0).unwrap_or_default();
        let total = parts.iter().map(|part| part.len() + between.len()).sum::<usize>();
        engine.charge(total / 16)?;
        if total > MAX_TEXT {
            joined(&parts)?;
        }
        return Ok(list(Val::text(parts.join(between))));
    }
    let Val::Str(text) = single(input, Shape::Text)? else {
        return Ok(none());
    };
    engine.charge(text.len() / 16)?;
    let said = |text: String| Ok(list(Val::text(text)));
    let flag = |flag: bool| Ok(list(Val::Bool(flag)));
    let at = |place: Option<usize>| {
        let units = place.map_or(-1.0, |at| len16(&text[..at]) as f64);
        Ok(list(Val::raw(units)))
    };
    match name {
        "upper" => return said(text.to_uppercase()),
        "lower" => return said(text.to_lowercase()),
        "trim" => return said(trim(&text).to_owned()),
        "length" => return Ok(list(Val::raw(len16(&text) as f64))),
        "toChars" => return pieces(engine, &text, ""),
        "split" => return pieces(engine, &text, params.text(0).unwrap_or_default()),
        "substring" => return part(&text, params),
        _ => {}
    }
    if matches!(params.value(0), Some(Val::Null)) {
        return Ok(none());
    }
    let first = params.text(0).unwrap_or_default();
    match name {
        "indexOf" => at(text.find(first)),
        "lastIndexOf" => at(text.rfind(first)),
        "startsWith" => flag(text.starts_with(first)),
        "endsWith" => flag(text.ends_with(first)),
        "contains" => flag(text.contains(first)),
        "encode" => encode(&text, first),
        "decode" => decode(&text, first),
        "escape" => match first {
            "html" => said(text.chars().fold(String::new(), |mut out, c| {
                match ESCAPES.iter().find(|(plain, _)| *plain == c) {
                    Some((_, escape)) => out.push_str(escape),
                    None => out.push(c),
                }
                out
            })),
            "json" => {
                let quoted = quote(&text);
                said(quoted[1..quoted.len() - 1].to_owned())
            }
            _ => Ok(none()),
        },
        "unescape" => match first {
            "html" => said(unescape_html(&text)),
            "json" => said(unescape_json(&text)),
            _ => Ok(none()),
        },
        "matches" | "matchesFull" => {
            let mut flags = (false, false);
            for c in params.text(1).unwrap_or_default().chars() {
                match c {
                    'i' => flags.0 = true,
                    'm' => flags.1 = true,
                    _ => return Err("matches/matchesFull flags must only contain i and/or m".to_owned()),
                }
            }
            let whole = format!("^(?:{first})$");
            let pattern = if name == "matches" { first } else { &whole };
            engine.charge(text.len() / 8 + pattern.len())?;
            flag(regex(pattern, flags, true)?.is_match(&text))
        }
        _ => {
            if matches!(params.value(1), Some(Val::Null)) {
                return Ok(none());
            }
            let pattern = if name == "replace" {
                Regex::new(&regex::escape(first)).map_err(|_| unread(first))?
            } else {
                regex(first, (false, false), false)?
            };
            engine.charge(text.len() / 8 + first.len())?;
            said(replaced(&text, &pattern, params.text(1).unwrap_or_default())?)
        }
    }
}

fn pieces<'a>(engine: &Engine<'a, '_>, text: &str, between: &str) -> Out<List<'a>> {
    let items: Vec<Item> = if between.is_empty() {
        text.chars().map(|c| Val::text(c.to_string()).into()).collect()
    } else {
        text.split(between).map(|part| Val::text(part).into()).collect()
    };
    engine.charge(items.len())?;
    Ok(Rc::new(items))
}

fn part<'a>(text: &str, params: &Params<'a, '_>) -> Out<List<'a>> {
    let number = |at: usize| match params.value(at) {
        Some(Val::Num(number)) => Some(number.value),
        _ => None,
    };
    let Some(start) = number(0).filter(|start| *start >= 0.0 && *start < len16(text) as f64) else {
        return Ok(none());
    };
    let rest = &text[byte_at(text, start as usize)..];
    let cut = match number(1) {
        None => rest,
        Some(length) if length > 0.0 => &rest[..byte_at(rest, length as usize)],
        Some(_) => "",
    };
    Ok(list(Val::text(cut)))
}

fn encode<'a>(text: &str, format: &str) -> Out<List<'a>> {
    if format == "hex" {
        let hex = |c: char| {
            if c.is_ascii() {
                format!("{:x}", c as u32)
            } else {
                let mut bytes = [0; 4];
                c.encode_utf8(&mut bytes)
                    .bytes()
                    .map(|byte| format!("{byte:02X}"))
                    .collect()
            }
        };
        return Ok(list(Val::text(text.chars().map(hex).collect::<String>())));
    }
    if !matches!(format, "base64" | "urlbase64" | "base64url") {
        return Ok(none());
    }
    let bytes: Option<Vec<u8>> = text.chars().map(|c| u8::try_from(c as u32).ok()).collect();
    let bytes = bytes.ok_or_else(|| "The string contains invalid characters.".to_owned())?;
    let mut out = base64_encode(&bytes);
    if format != "base64" {
        out = out.replace('+', "-").replace('/', "_");
    }
    Ok(list(Val::text(out)))
}

fn decode<'a>(text: &str, format: &str) -> Out<List<'a>> {
    if format == "hex" {
        if !len16(text).is_multiple_of(2) {
            return Err("Decode 'hex' requires an even number of characters.".to_owned());
        }
        let digits: Option<Vec<u8>> = text
            .chars()
            .map(|c| c.to_digit(16).and_then(|digit| u8::try_from(digit).ok()))
            .collect();
        let bytes = digits.map(|digits| digits.chunks(2).map(|pair| pair[0] << 4 | pair[1]).collect());
        let text = bytes.and_then(|bytes| String::from_utf8(bytes).ok());
        return text
            .map(|text| list(Val::text(text)))
            .ok_or_else(|| "URI error".to_owned());
    }
    let bytes = match format {
        "base64" => base64_decode(text),
        "urlbase64" | "base64url" => base64_decode(&text.replace('-', "+").replace('_', "/")),
        _ => return Ok(none()),
    };
    let bytes = bytes.ok_or_else(|| "The string contains invalid characters.".to_owned())?;
    Ok(list(Val::text(bytes.into_iter().map(char::from).collect::<String>())))
}

fn unescape_html(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let found = ESCAPES.iter().find(|(_, escape)| rest.starts_with(escape));
        let (c, len) = found.map_or(('&', 1), |(c, escape)| (*c, escape.len()));
        out.push(c);
        rest = &rest[len..];
    }
    out + rest
}

fn unescape_json(text: &str) -> String {
    let mut out: Vec<u16> = Vec::new();
    let mut rest = text;
    let mut unit = [0; 2];
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        let escaped = if c == '\\' { after.chars().next() } else { None };
        let plain = match escaped {
            Some(c @ ('"' | '\\' | '/')) => Some(c),
            Some('b') => Some('\u{8}'),
            Some('f') => Some('\u{c}'),
            Some('n') => Some('\n'),
            Some('r') => Some('\r'),
            Some('t') => Some('\t'),
            _ => None,
        };
        let code = after
            .strip_prefix('u')
            .and_then(|hex| hex.get(..4))
            .filter(|hex| c == '\\' && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .and_then(|hex| u16::from_str_radix(hex, 16).ok());
        if let Some(code) = code {
            out.push(code);
            rest = &after[5..];
        } else if let Some(plain) = plain {
            out.extend_from_slice(plain.encode_utf16(&mut unit));
            rest = &after[1..];
        } else {
            out.extend_from_slice(c.encode_utf16(&mut unit));
            rest = after;
        }
    }
    String::from_utf16_lossy(&out)
}

/// Every match replaced, `$1`, `$&`, `$<name>` and `$$` in the replacement as JavaScript reads
/// them.
fn replaced(text: &str, pattern: &Regex, by: &str) -> Out<String> {
    let mut out = String::new();
    let mut last = 0;
    for found in pattern.captures_iter(text) {
        let Some(whole) = found.get(0) else { continue };
        out.push_str(&text[last..whole.start()]);
        last = whole.end();
        let mut rest = by;
        while let Some(at) = rest.find('$') {
            out.push_str(&rest[..at]);
            rest = &rest[at + 1..];
            let digits = rest.bytes().take(2).take_while(u8::is_ascii_digit).count();
            let group = (1..=digits)
                .rev()
                .filter_map(|len| Some((len, rest[..len].parse::<usize>().ok()?)))
                .find(|(_, group)| (1..found.len()).contains(group));
            let named = rest
                .strip_prefix('<')
                .and_then(|name| name.split_once('>'))
                .filter(|_| pattern.capture_names().flatten().next().is_some());
            if let Some((len, group)) = group {
                out.push_str(found.get(group).map_or("", |group| group.as_str()));
                rest = &rest[len..];
            } else if let Some((name, after)) = named {
                out.push_str(found.name(name).map_or("", |group| group.as_str()));
                rest = after;
            } else {
                let put = match rest.chars().next() {
                    Some('$') => "$",
                    Some('&') => whole.as_str(),
                    Some('`') => &text[..whole.start()],
                    Some('\'') => &text[whole.end()..],
                    _ => {
                        out.push('$');
                        continue;
                    }
                };
                out.push_str(put);
                rest = &rest[1..];
            }
        }
        out.push_str(rest);
        if out.len() > MAX_TEXT {
            joined(&[&out])?;
        }
    }
    out.push_str(&text[last..]);
    Ok(out)
}

fn unread(pattern: &str) -> String {
    format!("Invalid regular expression: {pattern}")
}

/// A pattern of JavaScript's as the `regex` crate reads it, with the flags `i` and `m`. It has no
/// way back, so looking around and referring back are refused, and no pattern takes long.
fn regex(pattern: &str, (loose, lines): (bool, bool), dot_all: bool) -> Out<Regex> {
    RegexBuilder::new(&translated(pattern))
        .case_insensitive(loose)
        .multi_line(lines)
        .dot_matches_new_line(dot_all)
        .size_limit(1 << 20)
        .nest_limit(50)
        .build()
        .map_err(|_| unread(pattern))
}

fn translated(pattern: &str) -> String {
    const SPACES: &str = r"\t-\r \x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}\x{feff}";
    let mut out = String::new();
    let mut within = false;
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let Some(next) = chars.next() else {
                    out.push('\\');
                    break;
                };
                match next {
                    'd' if within => out.push_str("0-9"),
                    'd' => out.push_str("[0-9]"),
                    'D' => out.push_str("[^0-9]"),
                    'w' if within => out.push_str("0-9A-Za-z_"),
                    'w' => out.push_str("[0-9A-Za-z_]"),
                    'W' => out.push_str("[^0-9A-Za-z_]"),
                    's' if within => out.push_str(SPACES),
                    's' => out.push_str(&format!("[{SPACES}]")),
                    'S' => out.push_str(&format!("[^{SPACES}]")),
                    'b' if within => out.push_str(r"\x08"),
                    'b' => out.push_str(r"(?-u:\b)"),
                    '0' => out.push_str(r"\x00"),
                    '/' => out.push('/'),
                    'u' if chars.peek() == Some(&'{') => out.push_str(r"\x"),
                    'u' => {
                        let code: String = chars.by_ref().take(4).collect();
                        out.push_str(&format!(r"\x{{{code}}}"));
                    }
                    next => {
                        out.push('\\');
                        out.push(next);
                    }
                }
            }
            '[' if within => out.push_str(r"\["),
            '[' => {
                let negated = chars.next_if_eq(&'^').is_some();
                if chars.next_if_eq(&']').is_some() {
                    out.push_str(if negated { r"[\x00-\x{10ffff}]" } else { "[a&&b]" });
                } else {
                    out.push_str(if negated { "[^" } else { "[" });
                    within = true;
                }
            }
            ']' if within => {
                out.push(']');
                within = false;
            }
            '&' | '~' if within => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matches(pattern: &str, text: &str) -> bool {
        regex(pattern, (false, false), true).unwrap().is_match(text)
    }

    #[test]
    fn patterns_read_as_javascript_reads_them() {
        assert!(matches(r"^\d{3}-[\w.]+$", "123-a.b"));
        assert!(!matches(r"^\d$", "\u{0661}"));
        assert!(matches(r"a[^]b", "a\nb"));
        assert!(matches(r"[[&]\u00e5", "&\u{e5}"));
        assert!(matches(r"\/\bx\b", "/x"));
        assert!(regex(r"(?=a)", (false, false), true).is_err());
        assert!(regex("(", (false, false), true).is_err());
        assert!(regex("((a{1000}){1000}){1000}", (false, false), true).is_err());
    }

    #[test]
    fn a_replacement_names_what_was_found() {
        let pattern = regex(r"(\w+) (?<last>\w+)", (false, false), false).unwrap();
        assert_eq!(
            replaced("Ada Harbor", &pattern, "$<last>, $1 $$ $& $3").unwrap(),
            "Harbor, Ada $ Ada Harbor $3"
        );
        let empty = regex("", (false, false), false).unwrap();
        assert_eq!(replaced("ab", &empty, "-").unwrap(), "-a-b-");
    }
}
