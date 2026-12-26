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

use crate::locale;
use crate::tongue::tongue;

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
