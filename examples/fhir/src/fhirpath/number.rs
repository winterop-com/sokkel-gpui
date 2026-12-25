//! A number as the engine holds one: JavaScript's double, with the digits it was written with, and
//! whether it is the engine's decimal or a plain number, which count and compare a little apart.

use std::rc::Rc;

use crate::js::{number_to_string, round, trim};

#[derive(Clone, Debug)]
pub struct Num {
    pub value: f64,
    /// How it was written, where that is not how JavaScript writes it: `1.0`.
    pub text: Option<Rc<str>>,
    /// A plain JavaScript number, such as a count, and not the engine's decimal.
    pub raw: bool,
}

/// How many digits stand after a number's point, all of them and those before its closing zeros.
fn places(text: &str) -> Option<(i32, i32)> {
    let text = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (mantissa, exponent) = text.split_once(['e', 'E']).unwrap_or((text, "0"));
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    if whole.is_empty() || !digits(whole) || !digits(fraction) {
        return None;
    }
    let written = text.contains(['e', 'E']);
    let exponent: i32 = exponent.parse().ok()?;
    let len = i32::try_from(fraction.len()).ok()?;
    let zeros = len - i32::try_from(fraction.trim_end_matches('0').len()).ok()?;
    let own = if fraction == "0" { i32::from(!written) } else { len };
    let all = own.saturating_sub(exponent).max(0);
    Some((all, all - zeros))
}

/// Whether the engine reads a text as a decimal: figures, a fraction and an exponent, with spaces
/// around them.
fn is_decimal(text: &str) -> bool {
    let text = trim(text);
    let text = text.strip_prefix(['+', '-']).unwrap_or(text);
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let (mantissa, exponent) = match text.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, Some(exponent)),
        None => (text, None),
    };
    let (whole, fraction) = match mantissa.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (mantissa, None),
    };
    digits(whole)
        && fraction.is_none_or(digits)
        && exponent.is_none_or(|exponent| digits(exponent.strip_prefix(['+', '-']).unwrap_or(exponent)))
}

/// Rounded to the eight places the engine compares by.
pub fn to_most_places(value: f64) -> f64 {
    round(value / 1e-8) * 1e-8
}

impl Num {
    pub fn raw(value: f64) -> Self {
        Self {
            value,
            text: None,
            raw: true,
        }
    }

    pub fn decimal(value: f64) -> Self {
        Self {
            value,
            text: None,
            raw: false,
        }
    }

    /// A text as a decimal that keeps its digits.
    pub fn read(text: &str) -> Option<Self> {
        is_decimal(text).then(|| Self {
            value: trim(text).parse().unwrap_or(f64::NAN),
            text: Some(text.into()),
            raw: false,
        })
    }

    pub fn is_integer(&self) -> bool {
        match &self.text {
            Some(text) if !self.raw => places(text).is_some_and(|(all, _)| all == 0),
            _ => self.value.is_finite() && self.value.fract() == 0.0,
        }
    }

    pub fn equals(&self, other: f64) -> bool {
        to_most_places(self.value) == to_most_places(other)
    }

    pub fn equivalent(&self, other: &Self) -> bool {
        let (a, b) = (self.value, other.value);
        if a.fract() == 0.0 && b.fract() == 0.0 {
            return a == b;
        }
        let digits = |one: &Self| places(&one.to_string()).map(|(_, digits)| digits);
        let Some(least) = digits(self).zip(digits(other)).map(|(a, b)| a.min(b)) else {
            return false;
        };
        let scale = 10_f64.powi(least);
        round(a * scale) / scale == round(b * scale) / scale
    }

    /// Below, at or above nothing as this is less than, the same as or more than another.
    pub fn compare(&self, other: f64) -> f64 {
        let (a, b) = (to_most_places(self.value), to_most_places(other));
        if a < b {
            -1.0
        } else if a > b {
            1.0
        } else {
            0.0
        }
    }

    pub fn rounded(&self, digits: Option<f64>) -> f64 {
        match digits {
            None => round(self.value),
            Some(digits) => {
                let scale = 10_f64.powf(digits);
                round(self.value * scale) / scale
            }
        }
    }

    /// The least or the most a decimal can be, written with this many digits.
    pub fn bound(&self, digits: Option<f64>, high: bool) -> Option<Self> {
        let digits = digits.unwrap_or(8.0);
        if digits.fract() != 0.0 || !(0.0..=8.0).contains(&digits) {
            return None;
        }
        let digits = digits as u32;
        let text = self.to_string();
        let (mantissa, exponent) = text.split_once(['e', 'E']).unwrap_or((&text, "0"));
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let exponent: i32 = exponent.parse().ok()?;
        // counted in tenths of the last place, so that half of one is five
        let scale = i32::try_from(fraction.len()).ok()? - exponent;
        let (all, _) = places(&text)?;
        let shift = u32::try_from(all - scale).ok()?;
        let value = format!("{whole}{fraction}0")
            .parse::<i128>()
            .ok()?
            .checked_mul(10_i128.checked_pow(shift)?)?;
        let value = if high { value + 5 } else { value - 5 };
        let places = u32::try_from(all).ok()? + 1;
        let cut = if digits >= places {
            value.checked_mul(10_i128.checked_pow(digits - places)?)?
        } else {
            let unit = 10_i128.checked_pow(places - digits)?;
            value.div_euclid(unit) + i128::from(high && value.rem_euclid(unit) != 0)
        };
        let figures = format!("{:0>width$}", cut.unsigned_abs(), width = digits as usize + 1);
        let (whole, fraction) = figures.split_at(figures.len() - digits as usize);
        let sign = if cut < 0 { "-" } else { "" };
        Self::read(&if digits > 0 {
            format!("{sign}{whole}.{fraction}")
        } else {
            format!("{sign}{whole}")
        })
    }
}

impl std::fmt::Display for Num {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.text {
            Some(text) => f.write_str(text),
            None => f.write_str(&number_to_string(self.value)),
        }
    }
}
