//! Writes numbers as the web does in the parts of sokkel-ui.
//!
//! - With groups (`toLocaleString`), in the locale of the app or in `en-US`.
//! - Short (`Intl.NumberFormat` with `notation: 'compact'`: `48.2K`).
//! - With a fixed number of decimals (`toFixed`).
//!
//! Each number is rounded from its exact or its shortest decimal, as in the browser. Thus a count is the same here as
//! on the web.

use std::ops::RangeInclusive;

use gpui::App;

use crate::tongue::{Tongue, tongue};
use crate::{locale, read_number};

/// The number as `String(number)` writes it, for what is not finite.
fn not_finite(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_owned()
    } else if value > 0.0 {
        "Infinity".to_owned()
    } else {
        "-Infinity".to_owned()
    }
}

/// The digits of a number's exact decimal value, rounded at `digits` places after the point with a
/// half going up, as `toFixed` rounds.
fn round_decimal(whole: &str, fraction: &str, digits: usize) -> (String, String) {
    let mut kept: Vec<u8> = whole.bytes().chain(fraction.bytes().take(digits)).collect();
    while kept.len() < whole.len() + digits {
        kept.push(b'0');
    }
    if fraction.as_bytes().get(digits).is_some_and(|next| *next >= b'5') {
        let mut at = kept.len();
        loop {
            if at == 0 {
                kept.insert(0, b'1');
                break;
            }
            at -= 1;
            if kept[at] == b'9' {
                kept[at] = b'0';
            } else {
                kept[at] += 1;
                break;
            }
        }
    }
    let split = kept.len() - digits;
    let text = String::from_utf8(kept).unwrap_or_default();
    (text[..split].to_owned(), text[split..].to_owned())
}

/// A number with `digits` places after the point, as from `toFixed`. It is rounded from its exact
/// value, and a half goes up.
pub fn to_fixed(value: f64, digits: usize) -> String {
    if !value.is_finite() || value.abs() >= 1e21 {
        return if value.is_finite() {
            format!("{value}")
        } else {
            not_finite(value)
        };
    }
    let exact = format!("{:.1074}", value.abs());
    let (whole, fraction) = exact.split_once('.').unwrap_or((&exact, ""));
    let (whole, fraction) = round_decimal(whole, fraction, digits);
    let sign = if value < 0.0 { "-" } else { "" };
    if digits == 0 {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}.{fraction}")
    }
}

/// A number's shortest decimal, the one that reads back as it (as ICU starts from), with its point
/// moved `shift` places to the left, rounded at `digits` places after the point with a half going
/// up: its whole part and its fraction.
fn shifted(value: f64, shift: usize, digits: usize) -> (String, String) {
    let written = format!("{:e}", value.abs());
    let (mantissa, exponent) = written.split_once('e').unwrap_or((&written, "0"));
    let figures: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let point = exponent.parse::<i64>().unwrap_or(0) + 1;
    let (whole, fraction) = if point <= 0 {
        ("0".to_owned(), format!("{}{figures}", "0".repeat((-point) as usize)))
    } else if point as usize >= figures.len() {
        (
            format!("{figures}{}", "0".repeat(point as usize - figures.len())),
            String::new(),
        )
    } else {
        (
            figures[..point as usize].to_owned(),
            figures[point as usize..].to_owned(),
        )
    };
    let (whole, fraction) = (whole.as_str(), fraction.as_str());
    let whole = whole.trim_start_matches('0');
    let padded = format!("{}{whole}", "0".repeat(shift.saturating_sub(whole.len())));
    let split = padded.len() - shift;
    let (head, moved) = padded.split_at(split);
    let fraction = format!("{moved}{fraction}");
    let (head, fraction) = round_decimal(if head.is_empty() { "0" } else { head }, &fraction, digits);
    let head = head.trim_start_matches('0');
    (
        if head.is_empty() {
            "0".to_owned()
        } else {
            head.to_owned()
        },
        fraction,
    )
}

/// A whole part with a comma between each three digits, as `en-US` groups them.
fn grouped(whole: &str) -> String {
    let mut out = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// A whole part and a fraction written with the fraction's trailing zeros left out.
fn joined(whole: &str, fraction: &str) -> String {
    let fraction = fraction.trim_end_matches('0');
    if fraction.is_empty() {
        whole.to_owned()
    } else {
        format!("{whole}.{fraction}")
    }
}

/// A number as from `toLocaleString('en-US')`: with commas between the groups, and a maximum of
/// three places after the point. A half is rounded away from zero.
pub fn locale_number(value: f64) -> String {
    if !value.is_finite() {
        return if value.is_nan() {
            "NaN".to_owned()
        } else if value > 0.0 {
            "∞".to_owned()
        } else {
            "-∞".to_owned()
        };
    }
    let (whole, fraction) = shifted(value, 0, 3);
    let written = joined(&grouped(&whole), &fraction);
    if value < 0.0 && written != "0" {
        format!("-{written}")
    } else {
        written
    }
}

/// A number with `digits` places after the point, as from `Intl.NumberFormat('en-US')`, with commas
/// between the groups.
///
/// It is rounded from its shortest decimal. Thus 62.35715 to four places is `62.3572`, but
/// [`to_fixed`] rounds the exact value, which is slightly lower, to `62.3571`.
pub fn fixed_number(value: f64, digits: usize) -> String {
    if !value.is_finite() {
        return locale_number(value);
    }
    let (whole, fraction) = shifted(value, 0, digits);
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let point = if digits == 0 { "" } else { "." };
    format!("{sign}{}{point}{fraction}", grouped(&whole))
}

/// A number in the locale of the app (`toLocaleString`): `1,234.5`, `1 234,5` in nb-NO.
pub fn number(value: f64, cx: &App) -> String {
    number_in(value, locale(cx))
}

pub(crate) fn number_in(value: f64, tag: &str) -> String {
    if value.is_finite() {
        tongue(tag).number(&plain(value))
    } else {
        locale_number(value)
    }
}

/// A number in `locale`, with a range for the number of places after the point: 2.5 to `2..=2`
/// places is `2.50`, and `2,50` in nb-NO.
pub fn number_to(value: f64, places: RangeInclusive<usize>, locale: &str) -> String {
    if !value.is_finite() {
        return locale_number(value);
    }
    let (whole, mut fraction) = shifted(value, 0, *places.end());
    while fraction.len() > *places.start() && fraction.ends_with('0') {
        fraction.pop();
    }
    let nought = whole == "0" && fraction.bytes().all(|digit| digit == b'0');
    let sign = if value < 0.0 && !nought { "-" } else { "" };
    let point = if fraction.is_empty() { "" } else { "." };
    tongue(locale).number(&format!("{sign}{whole}{point}{fraction}"))
}

/// A share of 1 as a full percentage in the locale of the app: `42%`, `42 %` in nb-NO.
pub fn percent(share: f64, cx: &App) -> String {
    percent_in(share, locale(cx))
}

/// A share of 1 as a full percentage in `locale`, as `formatPercent` on the web. The share is
/// limited to 0 to 1.
///
/// A share above zero that rounds to 0 is `<1%`, and a share below 1 that rounds to 100 is `>99%`.
/// Thus the text does not show an uncertain share as certain.
pub fn format_percent(share: f64, locale: &str) -> String {
    let share = if share.is_finite() { share.clamp(0.0, 1.0) } else { 0.0 };
    match (share * 100.0).round() {
        0.0 if share > 0.0 => format!("<{}", percent_in(0.01, locale)),
        100.0 if share < 1.0 => format!(">{}", percent_in(0.99, locale)),
        _ => percent_in(share, locale),
    }
}

pub(crate) fn percent_in(share: f64, tag: &str) -> String {
    tongue(tag).percent(&number_in((share * 100.0).round(), tag))
}

/// [`compact_number`] with the marks of the app's locale and the same letters: `52,4K` in nb-NO.
pub fn compact(value: f64, cx: &App) -> String {
    compact_in(value, locale(cx))
}

/// [`compact`] in the locale `tag`.
pub fn compact_in(value: f64, tag: &str) -> String {
    let written = compact_number(value);
    let end = written.trim_end_matches(|c: char| c.is_ascii_uppercase()).len();
    let (number, unit) = written.split_at(end);
    format!("{}{unit}", tongue(tag).number(number))
}

/// A size of `bytes` in words for a reader, with the decimal mark of the app's locale: `3.1 MB`, `3,1 MB` in nb-NO.
/// The units are the same letters in each locale. The next unit starts where the number would round to 1000.
pub fn file_size(bytes: u64, cx: &App) -> String {
    file_size_in(bytes, locale(cx))
}

/// [`file_size`] in the locale `tag`.
pub fn file_size_in(bytes: u64, tag: &str) -> String {
    let (number, unit) = sized(bytes);
    format!("{} {unit}", tongue(tag).number(&number))
}

/// The number of a size, with a point and no groups, and its unit.
pub(crate) fn sized(bytes: u64) -> (String, &'static str) {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while (value >= 1000.0 || (unit > 0 && value.round() >= 1000.0)) && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    let number = if unit == 0 {
        bytes.to_string()
    } else if (value * 10.0).round() < 100.0 {
        to_fixed(value, 1)
    } else {
        value.round().to_string()
    };
    (number, UNITS[unit])
}

/// Reads a number that a person types with the marks of `locale`, as `parse` of the web's `localeNumber`. It is the
/// reader for the text of [`number_to`] in the same locale.
///
/// - It uses the decimal mark of the locale. Thus `1,5` is 1.5 in nb-NO, and no number in en-US.
/// - It also reads a decimal point if the point is no mark of the locale, as in nb-NO.
/// - It drops the group marks between complete groups of digits. Thus `1.250,5` is 1250.5 in de-DE, and `3.5` is no
///   number there.
/// - If the locale groups digits with a space, it also reads a plain space.
/// - It reads the digits of the locale and also 0 to 9.
pub fn read_in(text: &str, locale: &str) -> Option<f64> {
    read_number(&plain_in(text, locale)?)
}

/// The text of [`read_in`] as plain digits with a point, if it is a number: `1250.5` for `1 250,5` in nb-NO. It keeps
/// each digit, so a number with more digits than an `f64` can hold does not change.
pub(crate) fn plain_in(text: &str, locale: &str) -> Option<String> {
    // the marks come from the writer, so the two always agree
    let tongue = tongue(locale);
    let digits: Vec<char> = (0..10)
        .filter_map(|d: u8| tongue.number(&d.to_string()).chars().next())
        .collect();
    let digit = |c: char| match digits.iter().position(|own| *own == c) {
        Some(at) => char::from(b'0' + at as u8),
        None => c,
    };
    let (group, decimal) = marks(&tongue)?;

    // the marks for the direction of the text are not part of the number
    let text = text.replace(['\u{61c}', '\u{200e}', '\u{200f}'], "");
    let typed: String = text.trim().chars().map(digit).collect();
    let (sign, rest) = match typed.strip_prefix(['-', '\u{2212}']) {
        Some(rest) => ("-", rest),
        None => ("", typed.strip_prefix('+').unwrap_or(&typed)),
    };
    let (whole, fraction) = match rest.split_once(decimal) {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (rest, None),
    };
    let is_group = |c: char| group.is_some_and(|group| c == group || (group.is_whitespace() && c.is_whitespace()));
    let groups: Vec<&str> = whole.split(is_group).collect();
    if let [first, middle @ .., last] = groups.as_slice() {
        // some locales have groups of two digits before the last group of three
        let fits = |part: &str, sizes: RangeInclusive<usize>| {
            sizes.contains(&part.len()) && part.bytes().all(|c| c.is_ascii_digit())
        };
        if !fits(first, 1..=3) || !middle.iter().all(|part| fits(part, 2..=3)) || !fits(last, 3..=3) {
            return None;
        }
    }
    let point = if fraction.is_some() { "." } else { "" };
    let plain = format!("{sign}{}{point}{}", groups.concat(), fraction.unwrap_or(""));
    read_number(&plain).map(|_| plain)
}

/// The group mark, if there is one, and the decimal mark that `tongue` writes.
fn marks(tongue: &Tongue) -> Option<(Option<char>, char)> {
    let sample = tongue.number("12345.6");
    let mut marks = sample.chars().filter(|c| !c.is_numeric());
    let (first, second) = (marks.next()?, marks.next());
    Some(match second {
        Some(decimal) => (Some(first), decimal),
        None => (None, first),
    })
}

/// A number of plain digits as an editor starts from it, as `editNumber` on the web: with the decimal mark of `locale`
/// and without group marks. Text that is not plain digits stays as it is.
pub(crate) fn ungrouped_in(plain: &str, locale: &str) -> String {
    let digits = plain.strip_prefix('-').unwrap_or(plain);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, "0"));
    if [whole, fraction]
        .iter()
        .any(|part| part.is_empty() || !part.bytes().all(|c| c.is_ascii_digit()))
    {
        return plain.to_owned();
    }
    let tongue = tongue(locale);
    let group = marks(&tongue).and_then(|(group, _)| group);
    tongue.number(plain).chars().filter(|c| Some(*c) != group).collect()
}

/// A number to three places with a point and no groups.
pub(crate) fn plain(value: f64) -> String {
    let (whole, fraction) = shifted(value, 0, 3);
    let written = joined(&whole, &fraction);
    if value < 0.0 && written != "0" {
        format!("-{written}")
    } else {
        written
    }
}

/// The compact units `en-US` writes, by the power of ten each stands for.
const UNITS: [(usize, &str); 4] = [(3, "K"), (6, "M"), (9, "B"), (12, "T")];

/// A number as from
/// `Intl.NumberFormat('en-US', { notation: 'compact', maximumFractionDigits: 1 })`: `52.4K`,
/// `1.2M`, `950`. A number that rounds up to the next unit uses that unit.
pub fn compact_number(value: f64) -> String {
    if !value.is_finite() {
        return locale_number(value);
    }
    // The whole part's digits, before any rounding.
    let digits = if value.abs() < 1.0 {
        0
    } else {
        let written = format!("{:e}", value.abs());
        written
            .split_once('e')
            .map_or(0, |(_, exponent)| exponent.parse::<usize>().unwrap_or(0) + 1)
    };
    let mut unit = UNITS
        .iter()
        .rposition(|(power, _)| digits > *power)
        .map_or(0, |at| at + 1);
    loop {
        let (power, suffix) = if unit == 0 { (0, "") } else { UNITS[unit - 1] };
        let (whole, fraction) = shifted(value, power, 1);
        if whole.len() > 3 && unit < UNITS.len() {
            unit += 1;
            continue;
        }
        let written = format!("{}{suffix}", joined(&whole, &fraction));
        return if value < 0.0 && joined(&whole, &fraction) != "0" {
            format!("-{written}")
        } else {
            written
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_keeps_its_least_places_and_drops_noughts_past_them() {
        assert_eq!(number_to(2.5, 2..=2, "en-US"), "2.50");
        assert_eq!(number_to(2.5, 0..=2, "en-US"), "2.5");
        assert_eq!(number_to(1234.0, 0..=2, "en-US"), "1,234");
        assert_eq!(number_to(-0.004, 0..=2, "en-US"), "0");
        assert_eq!(number_to(-1234.56, 1..=1, "nb-NO"), "\u{2212}1\u{a0}234,6");
    }

    #[test]
    fn a_size_has_the_decimal_mark_of_its_locale() {
        assert_eq!(file_size_in(3_100_000, "nb-NO"), "3,1 MB");
        assert_eq!(file_size_in(3_100_000, "en-US"), "3.1 MB");
        assert_eq!(file_size_in(812, "nb-NO"), "812 B");
        assert_eq!(file_size_in(24_310, "nb-NO"), "24 KB");
        assert_eq!(file_size_in(999_999, "nb-NO"), "1,0 MB");
    }

    #[test]
    fn a_number_is_read_with_the_marks_of_its_locale() {
        assert_eq!(read_in("1,5", "nb-NO"), Some(1.5));
        assert_eq!(read_in("3 600,5", "nb-NO"), Some(3600.5));
        assert_eq!(read_in("3\u{a0}600", "nb-NO"), Some(3600.0));
        assert_eq!(read_in("-0,25", "nb-NO"), Some(-0.25));
        assert_eq!(read_in(",5", "nb-NO"), Some(0.5));
        // a point is not a mark of this locale, so it can only be a decimal point
        assert_eq!(read_in("1.5", "nb-NO"), Some(1.5));
        assert_eq!(read_in("1.250,5", "de-DE"), Some(1250.5));
        assert_eq!(read_in("1,250,000", "en-US"), Some(1_250_000.0));
        assert_eq!(read_in("12,34,567.5", "en-IN"), Some(1_234_567.5));
        assert_eq!(read_in("\u{661}\u{662}\u{66b}\u{665}", "ar-EG"), Some(12.5));
        // a mark of another locale never gives another number
        for (text, locale) in [
            ("1,2,3", "nb-NO"),
            ("3 6", "nb-NO"),
            ("3.5", "de-DE"),
            ("1,5", "en-US"),
            ("1,5", "en-IN"),
            ("", "nb-NO"),
            ("-", "nb-NO"),
            (",", "nb-NO"),
            ("--1", "nb-NO"),
            ("12 kr", "nb-NO"),
        ] {
            assert_eq!(read_in(text, locale), None, "{text} in {locale}");
        }
    }

    #[test]
    fn an_editor_starts_without_groups_and_keeps_each_digit() {
        assert_eq!(ungrouped_in("1250.5", "nb-NO"), "1250,5");
        assert_eq!(ungrouped_in("1250.50", "de-DE"), "1250,50");
        assert_eq!(ungrouped_in("1250.5", "en-US"), "1250.5");
        for text in ["", "twelve", "1,5", "1e-7", "-", "."] {
            assert_eq!(ungrouped_in(text, "nb-NO"), text);
        }
        for tag in [
            "en-US", "nb-NO", "de-DE", "fr-FR", "en-IN", "ar-EG", "fa", "fil", "sv-SE",
        ] {
            for plain in ["0", "1.5", "-1250.50", "12345678901234567890.123"] {
                let typed = ungrouped_in(plain, tag);
                assert_eq!(plain_in(&typed, tag).as_deref(), Some(plain), "{typed} in {tag}");
            }
        }
    }

    #[test]
    fn a_number_reads_back_as_it_was_written() {
        for tag in [
            "en-US", "nb-NO", "de-DE", "fr-FR", "de-CH", "en-IN", "ar-EG", "fa", "pl", "es", "fil", "sv-SE",
        ] {
            for value in [
                0.0,
                1.5,
                -1.5,
                1234.5,
                -1_234_567.891_234_5,
                0.000_000_1,
                12_345_678_901.0,
            ] {
                let written = number_to(value, 0..=20, tag);
                assert_eq!(read_in(&written, tag), Some(value), "{written} in {tag}");
            }
        }
    }

    #[test]
    fn counts_are_written_as_en_us_writes_them() {
        assert_eq!(compact_number(48_201.0), "48.2K");
        assert_eq!(compact_number(1_249_999.0), "1.2M");
        assert_eq!(compact_number(999_950.0), "1M");
        assert_eq!(compact_number(950.0), "950");
        assert_eq!(locale_number(1_234_567.891_2), "1,234,567.891");
        assert_eq!(number_in(1_234_567.891_2, "nb-NO"), "1\u{a0}234\u{a0}567,891");
        assert_eq!(number_in(-0.000_1, "en-US"), "0");
        assert_eq!(compact_in(52_400.0, "nb-NO"), "52,4K");
        assert_eq!(percent_in(0.42, "nb-NO"), "42\u{a0}%");
        assert_eq!(
            [0.0, 0.004, 0.42, 0.996, 1.0].map(|share| format_percent(share, "en-US")),
            ["0%", "<1%", "42%", ">99%", "100%"]
        );
        assert_eq!(format_percent(0.996, "nb-NO"), ">99\u{a0}%");
        assert_eq!(to_fixed(1.25, 1), "1.3");
        assert_eq!(to_fixed(0.35, 1), "0.3");
        assert_eq!(
            fixed_number(0.35, 1),
            "0.4",
            "from what is written, not from what is held"
        );
        assert_eq!(fixed_number(62.357_15, 4), "62.3572");
        assert_eq!(fixed_number(-9_999.999_96, 4), "-10,000.0000");
        assert_eq!(fixed_number(1_250.5, 0), "1,251");
    }
}
