//! What the web leans on JavaScript for, so an answer is counted, cut and picked the same here: what
//! its patterns match, a text's length and slices in UTF-16 units, and how numbers are written.

use sokkel_gpui::numbers::to_fixed;

/// Whether a character is one the web's `\s` matches.
pub fn is_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// A text without the spaces at its ends, as `String.prototype.trim` cuts them.
pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// A text's length in UTF-16 units, as `length` counts it.
pub fn len16(text: &str) -> usize {
    text.encode_utf16().count()
}

/// A text's first `count` UTF-16 units, as `slice(0, count)` cuts it.
pub fn slice16(text: &str, count: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().take(count).collect();
    String::from_utf16_lossy(&units)
}

/// Whether a character is one the web's `\w` matches, and so one side of a `\b`.
pub fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Whether `word` stands in `text` with a `\b` on each side, as `/\bword\b/` finds it.
pub fn has_word(text: &str, word: &str) -> bool {
    let first = word.chars().next().is_some_and(is_word);
    let last = word.chars().last().is_some_and(is_word);
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        let start = before.is_some_and(is_word) != first;
        let end = after.is_some_and(is_word) != last;
        start && end
    })
}

/// A text split at each run of spaces, as `split(/\s+/)` splits it: an empty piece at an end that
/// starts or ends with spaces.
pub fn split_spaces(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if is_space(c) {
            let mut end = at + c.len_utf8();
            while let Some(&(next, d)) = chars.peek() {
                if !is_space(d) {
                    break;
                }
                end = next + d.len_utf8();
                chars.next();
            }
            out.push(&text[start..at]);
            start = end;
        }
    }
    out.push(&text[start..]);
    out
}

/// The words of a text: `split(/\s+/).filter(Boolean)`.
pub fn words(text: &str) -> Vec<&str> {
    split_spaces(text).into_iter().filter(|one| !one.is_empty()).collect()
}

/// A number rounded as `Math.round` rounds it: to the nearest whole number, a half up.
pub fn round(value: f64) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let floor = value.floor();
    if value - floor >= 0.5 { floor + 1.0 } else { floor }
}

/// A number as `String(number)` writes it: the fewest digits that read back as it, in figures up
/// to 21 of them and with an exponent past that.
pub fn number_to_string(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value == 0.0 {
        return "0".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    if value < 0.0 {
        return format!("-{}", number_to_string(-value));
    }
    let written = format!("{value:e}");
    let (mantissa, exponent) = written.split_once('e').unwrap_or((&written, "0"));
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let k = digits.len() as i64;
    let n = exponent.parse::<i64>().unwrap_or(0) + 1;
    if k <= n && n <= 21 {
        format!("{digits}{}", "0".repeat((n - k) as usize))
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{digits}", "0".repeat((-n) as usize))
    } else {
        let sign = if n - 1 < 0 { '-' } else { '+' };
        let rest = if k > 1 {
            format!(".{}", &digits[1..])
        } else {
            String::new()
        };
        format!("{}{rest}e{sign}{}", &digits[..1], (n - 1).abs())
    }
}

/// A number rounded to `digits` places and read back, as `Number(value.toFixed(digits))`.
pub fn fixed(value: f64, digits: usize) -> f64 {
    to_fixed(value, digits).parse().unwrap_or(f64::NAN)
}

/// A whole number in base 36, as `Number.prototype.toString(36)` writes it.
pub fn base36(value: i64) -> String {
    if value == 0 {
        return "0".to_owned();
    }
    let digits = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut left = value.unsigned_abs();
    let mut out = Vec::new();
    while left > 0 {
        out.push(digits[(left % 36) as usize]);
        left /= 36;
    }
    out.reverse();
    let text = String::from_utf8(out).unwrap_or_default();
    if value < 0 { format!("-{text}") } else { text }
}

/// The keys `Object.keys` gives of a parsed JSON value: an array's indices, an object's keys with
/// those that read as indices first and in order, nothing for anything else.
pub fn object_keys(value: &serde_json::Value) -> Vec<String> {
    match value {
        serde_json::Value::Array(items) => (0..items.len()).map(|index| index.to_string()).collect(),
        serde_json::Value::Object(map) => {
            let index = |key: &str| -> Option<u32> {
                let number: u32 = key.parse().ok()?;
                (number < u32::MAX && number.to_string() == key).then_some(number)
            };
            let mut numbered: Vec<(u32, String)> = map
                .keys()
                .filter_map(|key| index(key).map(|number| (number, key.clone())))
                .collect();
            numbered.sort();
            let mut keys: Vec<String> = numbered.into_iter().map(|(_, key)| key).collect();
            keys.extend(map.keys().filter(|key| index(key).is_none()).cloned());
            keys
        }
        _ => Vec::new(),
    }
}
