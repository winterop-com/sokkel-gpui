//! What the web's studio leans on the browser for, so that a query, a run and a YAML text give the
//! same here: how a number is rounded, read and written, how a text is measured and cut in UTF-16
//! units, how a list is sorted, and moments in UTC.

use std::cmp::Ordering;

use jiff::Timestamp;
use jiff::civil::date;
use jiff::tz::TimeZone;

/// Whether a character is one `\s` matches.
pub fn is_space(c: char) -> bool {
    c.is_whitespace() && c != '\u{85}' || c == '\u{feff}'
}

/// A text without the spaces at its ends, as `trim` cuts them.
pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// A text's length in UTF-16 units, as `length` counts it.
pub fn len16(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Where a `slice(start, end)` of a list `len` long starts and ends, as the web reads its numbers:
/// a fraction cut toward zero, NaN as 0, a negative one from the end.
pub fn slice_range(len: usize, start: f64, end: Option<f64>) -> (usize, usize) {
    let place = |at: f64| -> usize {
        let at = if at.is_nan() { 0.0 } else { at.trunc() };
        let len = len as f64;
        let at = if at < 0.0 { (len + at).max(0.0) } else { at.min(len) };
        at as usize
    };
    let from = place(start);
    let to = end.map_or(len, place);
    (from, to.max(from))
}

/// A part of a text by UTF-16 units, as `slice` cuts it.
pub fn slice(text: &str, start: f64, end: Option<f64>) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    let (from, to) = slice_range(units.len(), start, end);
    String::from_utf16_lossy(&units[from..to])
}

/// Every `search` in a text replaced, as `replaceAll` with a text replaces it: `$$`, `$&`, `` $` ``
/// and `$'` in the replacement stand for a dollar, the match, and what comes before and after it.
pub fn replace_all(text: &str, search: &str, replacement: &str) -> String {
    let mut found: Vec<usize> = Vec::new();
    if search.is_empty() {
        found.extend(text.char_indices().map(|(at, _)| at));
        found.push(text.len());
    } else {
        let mut from = 0;
        while let Some(at) = text[from..].find(search) {
            found.push(from + at);
            from += at + search.len();
        }
    }
    let mut out = String::new();
    let mut last = 0;
    for at in found {
        out.push_str(&text[last..at]);
        let end = at + search.len();
        let mut chars = replacement.char_indices().peekable();
        while let Some((_, c)) = chars.next() {
            if c != '$' {
                out.push(c);
                continue;
            }
            match chars.peek().map(|(_, next)| *next) {
                Some('$') => {
                    out.push('$');
                    chars.next();
                }
                Some('&') => {
                    out.push_str(search);
                    chars.next();
                }
                Some('`') => {
                    out.push_str(&text[..at]);
                    chars.next();
                }
                Some('\'') => {
                    out.push_str(&text[end..]);
                    chars.next();
                }
                _ => out.push('$'),
            }
        }
        last = end;
    }
    out.push_str(&text[last..]);
    out
}

/// A list sorted stably, as the web's `Array.prototype.sort` sorts it: a merge of runs doubling in
/// width, each taking from the right only when `order` puts it first, so an order that is not
/// consistent (a NaN read as a tie) never stops it.
pub fn sort_by<T: Clone>(list: &mut [T], mut order: impl FnMut(&T, &T) -> Ordering) {
    let count = list.len();
    let mut source: Vec<T> = list.to_vec();
    let mut target: Vec<T> = list.to_vec();
    let mut width = 1;
    while width < count {
        let mut start = 0;
        while start < count {
            let (mut left, left_end) = (start, (start + width).min(count));
            let (mut right, right_end) = (left_end, (left_end + width).min(count));
            for slot in target.iter_mut().take(right_end).skip(start) {
                if right < right_end && (left >= left_end || order(&source[right], &source[left]) == Ordering::Less) {
                    *slot = source[right].clone();
                    right += 1;
                } else {
                    *slot = source[left].clone();
                    left += 1;
                }
            }
            start += 2 * width;
        }
        std::mem::swap(&mut source, &mut target);
        width *= 2;
    }
    list.clone_from_slice(&source);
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

/// A text read as `Number(text)` reads it: spaces at its ends left out, nothing as 0, a decimal
/// literal, `Infinity`, or a whole number in hexadecimal, octal or binary after `0x`, `0o` or
/// `0b`; anything else is NaN.
pub fn number_of_text(text: &str) -> f64 {
    let text = trim(text);
    if text.is_empty() {
        return 0.0;
    }
    let lower = text.as_bytes();
    if lower.len() > 2 && lower[0] == b'0' {
        let radix = match lower[1] {
            b'x' | b'X' => 16,
            b'o' | b'O' => 8,
            b'b' | b'B' => 2,
            _ => 0,
        };
        if radix > 0 {
            let mut value = 0.0_f64;
            for c in text[2..].chars() {
                match c.to_digit(radix) {
                    Some(digit) => value = value * f64::from(radix) + f64::from(digit),
                    None => return f64::NAN,
                }
            }
            return value;
        }
    }
    let (sign, body) = match text.as_bytes()[0] {
        b'+' => (1.0, &text[1..]),
        b'-' => (-1.0, &text[1..]),
        _ => (1.0, text),
    };
    if body == "Infinity" {
        return sign * f64::INFINITY;
    }
    if !is_decimal_literal(body) {
        return f64::NAN;
    }
    body.parse::<f64>().map_or(f64::NAN, |value| sign * value)
}

/// Whether a text is a decimal literal without its sign: digits with a point among or after them,
/// or a point before digits, and an exponent after.
fn is_decimal_literal(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = 0;
    let digits = |at: &mut usize| {
        let start = *at;
        while *at < bytes.len() && bytes[*at].is_ascii_digit() {
            *at += 1;
        }
        *at - start
    };
    let whole = digits(&mut at);
    let mut fraction = 0;
    if at < bytes.len() && bytes[at] == b'.' {
        at += 1;
        fraction = digits(&mut at);
    }
    if whole == 0 && fraction == 0 {
        return false;
    }
    if at < bytes.len() && (bytes[at] == b'e' || bytes[at] == b'E') {
        at += 1;
        if at < bytes.len() && (bytes[at] == b'+' || bytes[at] == b'-') {
            at += 1;
        }
        if digits(&mut at) == 0 {
            return false;
        }
    }
    at == bytes.len()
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

/// The moment `Date.UTC` gives, the month counted from 1.
pub fn utc(year: i16, month: i8, day: i8, hour: i8, minute: i8) -> i64 {
    let moment = TimeZone::UTC.to_timestamp(date(year, month, day).at(hour, minute, 0, 0));
    moment.map_or(0, Timestamp::as_millisecond)
}

/// A moment as `toISOString` writes it.
pub fn iso_instant(ms: i64) -> String {
    let moment = Timestamp::from_millisecond(ms).unwrap_or_default();
    moment.strftime("%Y-%m-%dT%H:%M:%S.%3fZ").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_as_the_web_writes_them() {
        assert_eq!(number_to_string(15.5), "15.5");
        assert_eq!(number_to_string(-2.0), "-2");
        assert_eq!(number_to_string(1e21), "1e+21");
        assert_eq!(number_to_string(1.5e-7), "1.5e-7");
        assert_eq!(number_to_string(0.000_001), "0.000001");
        assert_eq!(round(2.5), 3.0);
        assert_eq!(round(-2.5), -2.0);
        assert_eq!(round(0.499_999_999_999_999_94), 0.0);
        assert_eq!(base36(1_794_992_400_000), "mwlw4o00");
    }

    #[test]
    fn texts_are_read_and_cut_as_the_web_does_it() {
        assert_eq!(number_of_text(" +250 "), 250.0);
        assert_eq!(number_of_text("0x1F"), 31.0);
        assert_eq!(number_of_text(""), 0.0);
        assert!(number_of_text("inf").is_nan());
        assert_eq!(iso_instant(utc(2026, 10, 20, 0, 0)), "2026-10-20T00:00:00.000Z");
        assert_eq!(replace_all("a-b-c", "-", "[$&$$]"), "a[-$]b[-$]c");
        assert_eq!(replace_all("ab", "", "-"), "-a-b-");
        assert_eq!(slice("abcdef", 1.0, Some(-1.0)), "bcde");
    }
}
