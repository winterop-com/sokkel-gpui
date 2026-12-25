//! A date, a date and time, or a time of day as far as it is written, as the engine's `FP_Date`,
//! `FP_DateTime`, `FP_Instant` and `FP_Time` hold one: equality, order, a duration added, and the
//! bounds of what it leaves open.

use sokkel_gpui::dates::Zone;

use super::quantity::{Quantity, calendar_seconds, duration_word, months_of};
use crate::js::{civil_from_days, days_from_civil, days_in_month, iso_instant};

const DAY: i64 = 86_400_000;
/// As far from 1970 as a `Date` reaches.
const REACH: f64 = 8.64e15;
const INVALID: &str = "Invalid Date";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Date,
    DateTime,
    Instant,
    Time,
}

/// Year, month, day, hour, minute, second and what is after its point; a time starts at the hour.
#[derive(Clone, Debug)]
pub struct Moment {
    pub kind: Kind,
    pub text: String,
    /// The parts written, each without its mark: `2026`, `11`, `18`, `09`, `00`.
    parts: Vec<String>,
    /// `Z`, or a sign, the hours and the minutes.
    pub zone: Option<String>,
}

/// Reads `count` digits off the start of a text, held between two numbers.
fn number<'a>(rest: &mut &'a str, count: usize, least: u32, most: u32) -> Option<&'a str> {
    let digits = rest.get(..count)?;
    let value: u32 = digits
        .bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| digits.parse().ok())??;
    if value < least || value > most {
        return None;
    }
    *rest = &rest[count..];
    Some(digits)
}

/// Reads a mark and the number after it, or leaves the text as it was.
fn marked<'a>(rest: &mut &'a str, mark: char, least: u32, most: u32) -> Option<&'a str> {
    let mut after = rest.strip_prefix(mark)?;
    let digits = number(&mut after, 2, least, most)?;
    *rest = after;
    Some(digits)
}

/// `hh(:mm(:ss(.f+)?)?)?`.
fn clock(rest: &mut &str) -> Option<Vec<String>> {
    let mut parts = vec![number(rest, 2, 0, 23)?.to_owned()];
    for most in [59, 60] {
        let Some(part) = marked(rest, ':', 0, most) else {
            return Some(parts);
        };
        parts.push(part.to_owned());
    }
    if let Some(after) = rest.strip_prefix('.') {
        let len = after.bytes().take_while(u8::is_ascii_digit).count();
        if len > 0 {
            parts.push(after[..len].to_owned());
            *rest = &after[len..];
        }
    }
    Some(parts)
}

fn offset(rest: &mut &str) -> Option<String> {
    if let Some(after) = rest.strip_prefix('Z') {
        *rest = after;
        return Some("Z".to_owned());
    }
    let text = *rest;
    let mut after = text.strip_prefix(['+', '-'])?;
    let hours = number(&mut after, 2, 0, 14)?;
    let minutes = marked(&mut after, ':', 0, 59)?;
    if hours == "14" && minutes != "00" {
        return None;
    }
    let len = text.len() - after.len();
    *rest = after;
    Some(text[..len].to_owned())
}

/// What a moment and another are to each other where one says less than the other.
fn even(a: Option<&String>, b: Option<&String>) -> bool {
    a == b
}

impl Moment {
    /// A text read as one of a kind, or none where it is not one or its day is not in its month.
    pub fn read(kind: Kind, text: &str) -> Option<Self> {
        let mut rest = text;
        if kind == Kind::Time {
            rest = rest.strip_prefix('T').unwrap_or(rest);
            let text = rest;
            let parts = clock(&mut rest)?;
            return rest.is_empty().then(|| Self {
                kind,
                text: text.to_owned(),
                parts,
                zone: None,
            });
        }
        let mut parts = vec![number(&mut rest, 4, 0, 9999)?.to_owned()];
        for most in [12, 31] {
            let Some(part) = marked(&mut rest, '-', 1, most) else {
                break;
            };
            parts.push(part.to_owned());
        }
        let mut zone = None;
        if parts.len() == 3 && kind != Kind::Date {
            let mut after = rest.strip_prefix('T').unwrap_or("");
            if let Some(clock) = clock(&mut after) {
                parts.extend(clock);
                zone = offset(&mut after);
                rest = after;
            }
        }
        if kind == Kind::DateTime && parts.len() < 4 {
            rest = rest.strip_prefix('T').unwrap_or(rest);
        }
        let whole = kind != Kind::Instant || (parts.len() > 5 && zone.is_some());
        let day_fits = parts.len() < 3 || {
            let part = |at: usize| parts[at].parse().unwrap_or(1);
            part(2) <= days_in_month(part(0), part(1))
        };
        (rest.is_empty() && whole && day_fits).then(|| Self {
            kind,
            text: text.to_owned(),
            parts,
            zone,
        })
    }

    /// The moment `ms` on the zone's clock, as far as a date (2), the minute (4) or all of it (5).
    fn of(kind: Kind, ms: f64, precision: usize, zone: &Zone) -> Result<Self, String> {
        if ms.is_nan() || ms.abs() > REACH {
            return Err(INVALID.to_owned());
        }
        let ms = ms.trunc() as i64;
        let ahead = zone.offset_at(ms);
        let local = ms + ahead;
        let (year, month, day) = civil_from_days(local.div_euclid(DAY));
        let rest = local.rem_euclid(DAY);
        let mut date = year.to_string();
        if precision > 0 {
            date += &format!("-{month:02}");
        }
        if precision > 1 {
            date += &format!("-{day:02}");
        }
        let mut time = format!("{:02}", rest / 3_600_000);
        if precision > 3 {
            time += &format!(":{:02}", rest / 60_000 % 60);
        }
        if precision > 4 {
            time += &format!(":{:02}", rest / 1000 % 60);
            if rest % 1000 > 0 {
                time += &format!(".{:03}", rest % 1000);
            }
        }
        let text = if kind == Kind::Time {
            time
        } else if precision > 2 {
            // an offset of nothing is written as behind, as the engine writes it
            let sign = if ahead > 0 { '+' } else { '-' };
            let minutes = ahead.abs() / 60_000;
            format!("{date}T{time}{sign}{:02}:{:02}", minutes / 60, minutes % 60)
        } else {
            date
        };
        Self::read(kind, &text).ok_or_else(|| INVALID.to_owned())
    }

    pub fn now(ms: i64, zone: &Zone) -> Result<Self, String> {
        Self::of(Kind::DateTime, ms as f64, 5, zone)
    }

    pub fn today(ms: i64, zone: &Zone) -> Result<Self, String> {
        Self::of(Kind::Date, ms as f64, 2, zone)
    }

    pub fn time_of_day(ms: i64, zone: &Zone) -> Result<Self, String> {
        Self::of(Kind::Time, ms as f64, 5, zone)
    }

    pub fn is_time(&self) -> bool {
        self.kind == Kind::Time
    }

    /// The engine's name for its class.
    pub fn class(&self) -> &'static str {
        match self.kind {
            Kind::Date => "FP_Date",
            Kind::DateTime => "FP_DateTime",
            Kind::Instant => "FP_Instant",
            Kind::Time => "FP_Time",
        }
    }

    /// The part at a place, a year or an hour first, as the number it is.
    pub fn part(&self, at: usize) -> Option<f64> {
        self.parts.get(at)?.parse().ok()
    }

    /// The last part written but what is after the second's point.
    fn precision(&self) -> usize {
        let most = if self.is_time() { 2 } else { 5 };
        (self.parts.len() - 1).min(most)
    }

    /// The moment as far as `precision`, in milliseconds.
    fn at(&self, precision: usize, zone: &Zone) -> f64 {
        let part = |at: usize| self.part(at).unwrap_or(0.0);
        let own = self.precision();
        let (day, clock) = if self.is_time() {
            (days_from_civil(2010, 1, 1), 0)
        } else {
            let year = part(0) as i64;
            // as `Date` reads the first hundred years
            let year = if year < 100 { year + 1900 } else { year };
            let month = self.part(1).unwrap_or(1.0) as i64;
            let day = self.part(2).unwrap_or(1.0) as i64;
            (days_from_civil(year, month, 1) + day - 1, 3)
        };
        let within = ((part(clock) * 60.0 + part(clock + 1)) * 60.0 + part(clock + 2)) * 1000.0 + part(clock + 3);
        let wall = day as f64 * DAY as f64 + within;
        let ms = match self.zone.as_deref() {
            Some("Z") => wall,
            Some(offset) => {
                let hours: f64 = offset[..3].parse().unwrap_or(0.0);
                let minutes: f64 = offset[4..].parse().unwrap_or(0.0);
                wall - (hours * 60.0 + if hours < 0.0 { -minutes } else { minutes }) * 60_000.0
            }
            None => on_the_clock(wall, zone),
        };
        if precision >= own || ms.abs() > REACH {
            return ms;
        }
        // cut on the zone's own clock
        let local = ms as i64 + zone.offset_at(ms as i64);
        let (year, month, day) = civil_from_days(local.div_euclid(DAY));
        let step = if self.is_time() { precision + 3 } else { precision };
        let month = if step > 0 { month } else { 1 };
        let day = if step > 1 { day } else { 1 };
        let rest = local.rem_euclid(DAY);
        let rest = match step {
            0..=2 => 0,
            3 => rest - rest % 3_600_000,
            _ => rest - rest % 60_000,
        };
        on_the_clock((days_from_civil(year, month, day) * DAY + rest) as f64, zone)
    }

    /// Whether two are of kinds that compare: a time is only like a time, an instant no date.
    fn like(&self, other: &Self) -> bool {
        self.kind == other.kind
            || self.kind == Kind::DateTime && !other.is_time()
            || other.kind == Kind::DateTime && !self.is_time()
    }

    /// Whether two are the same moment; none where one says too little to tell.
    pub fn equals(&self, other: &Self, zone: &Zone) -> Result<Option<bool>, String> {
        if !self.like(other) {
            return Ok(Some(false));
        }
        let (own, others) = (self.precision(), other.precision());
        let (a, b) = (self.at(own, zone), other.at(others, zone));
        if own == others {
            return Ok(Some(a == b));
        }
        let step = if self.is_time() { 3 } else { 0 };
        let parts = |one: &Self, precision: usize, at: f64| {
            if at.abs() > REACH {
                return Err(INVALID.to_owned());
            }
            if precision + step <= 2 {
                return Ok(one.parts.clone());
            }
            let utc = Self::read(Kind::DateTime, &iso_instant(at as i64));
            Ok(utc.map(|one| one.parts).unwrap_or_default())
        };
        let (a, b) = (parts(self, own, a)?, parts(other, others, b)?);
        let same = (0..=own.min(others) + step).all(|at| even(a.get(at), b.get(at)));
        Ok(if same { None } else { Some(false) })
    }

    pub fn equivalent(&self, other: &Self, zone: &Zone) -> bool {
        let within = self.kind == other.kind || self.kind == Kind::DateTime && !other.is_time();
        let precision = self.precision();
        within && precision == other.precision() && self.at(precision, zone) == other.at(precision, zone)
    }

    /// Below, at or above nothing as this is before, at or after another; none where one says too
    /// little to tell.
    pub fn compare(&self, other: &Self, zone: &Zone) -> Result<Option<f64>, String> {
        if self.is_time() != other.is_time() {
            return Err(self.not_comparable().to_owned());
        }
        let (own, others) = (self.precision(), other.precision());
        let least = own.min(others);
        let (a, b) = (self.at(least, zone), other.at(least, zone));
        Ok((own == others || a != b).then_some(a - b))
    }

    /// Why another kind of value cannot be compared with it.
    pub fn not_comparable(&self) -> &'static str {
        if self.is_time() {
            "Invalid comparison of a time with something else"
        } else {
            "Invalid comparison of a DateTime with something else"
        }
    }

    /// The moment a duration later.
    pub fn plus(&self, quantity: &Quantity, zone: &Zone) -> Result<Self, String> {
        const UNITS: [&str; 7] = ["year", "month", "day", "hour", "minute", "second", "millisecond"];
        let word = duration_word(&quantity.unit).or(quantity.calendar.and_then(duration_word));
        let Some(mut unit) = word else {
            return Err(Self::no_duration());
        };
        let step = if self.is_time() { 3 } else { 0 };
        let needed = UNITS
            .iter()
            .position(|one| *one == if unit == "week" { "day" } else { unit })
            .and_then(|at| at.checked_sub(step));
        let Some(needed) = needed else {
            return Err(
                "Unsupported unit for +.  The unit should be one of hour, minute, second, millisecond.".to_owned(),
            );
        };
        let mut amount = quantity.value.value;
        if needed + step < 5 {
            amount = amount.trunc();
        }
        let own = self.precision();
        let coarser = UNITS[own + step];
        if own < needed && coarser != "second" {
            let factor = match (months_of(unit), months_of(coarser)) {
                (Some(from), Some(to)) => (from, to),
                _ => (
                    calendar_seconds(unit).unwrap_or(1.0),
                    calendar_seconds(coarser).unwrap_or(1.0),
                ),
            };
            amount = (amount * factor.0 / factor.1).trunc();
            unit = coarser;
        }
        let from = self.at(own, zone);
        if from.abs() > REACH || amount.abs() > REACH {
            return Err(INVALID.to_owned());
        }
        let ms = match unit {
            "year" => add_months(from, amount * 12.0, zone),
            "month" => add_months(from, amount, zone),
            "week" => add_days(from, amount * 7.0, zone),
            "day" => add_days(from, amount, zone),
            _ => from + (amount * calendar_seconds(unit).unwrap_or(0.0) * 1000.0).trunc(),
        };
        Self::of(self.kind, ms, own + step, zone)
    }

    /// Why something that is no duration cannot be added.
    pub fn no_duration() -> String {
        "For date/time arithmetic, the unit of the quantity must be one of the following time-based units: \
         years,months,weeks,days,hours,minutes,seconds,milliseconds,year,month,week,day,hour,minute,second,\
         millisecond,'wk','d','h','min','s','ms'"
            .to_owned()
    }

    /// The first or the last moment this can be, as far as `digits` say.
    pub fn bound(&self, digits: Option<f64>, high: bool) -> Option<Self> {
        let steps: &[f64] = match self.kind {
            Kind::Time => &[2.0, 4.0, 6.0, 9.0],
            Kind::Date => &[4.0, 6.0, 8.0],
            Kind::DateTime | Kind::Instant => &[4.0, 6.0, 8.0, 10.0, 12.0, 14.0, 17.0],
        };
        let digits = digits.or(steps.last().copied())?;
        let last = steps.iter().position(|one| *one == digits)?;
        let step = if self.is_time() { 3 } else { 0 };
        let mut values: Vec<i64> = Vec::new();
        for at in 0..=last {
            let own = self.parts.get(at).map(|part| match at + step {
                6 => format!("{part:0<3}")[..3].parse().unwrap_or(0),
                _ => part.parse().unwrap_or(0),
            });
            let open = match at + step {
                1 => (1, 12),
                2 => (1, days_in_month(values[0], values[1])),
                3 => (0, 23),
                6 => (0, 999),
                _ => (0, 59),
            };
            values.push(own.unwrap_or(if high { open.1 } else { open.0 }));
        }
        let mut text = String::new();
        for (at, value) in values.iter().enumerate() {
            text += &match at + step {
                0 => format!("{value:04}"),
                1 | 2 => format!("-{value:02}"),
                3 if self.is_time() => format!("{value:02}"),
                3 => format!("T{value:02}"),
                6 => format!(".{value:03}"),
                _ => format!(":{value:02}"),
            };
        }
        if !self.is_time() && last > 2 {
            text += self.zone.as_deref().unwrap_or_default();
        }
        let kind = if self.kind == Kind::Instant {
            Kind::DateTime
        } else {
            self.kind
        };
        Self::read(kind, &text)
    }

    /// The day of a date and time, as far as it is written.
    pub fn date(&self) -> Option<Self> {
        Self::read(Kind::Date, &self.parts[..self.parts.len().min(3)].join("-"))
    }

    /// The time of a date and time, if it has one.
    pub fn time(&self) -> Option<Self> {
        let clock = self.parts.get(3..).filter(|parts| !parts.is_empty())?;
        let (whole, fraction) = clock.split_at(clock.len().min(3));
        let mut text = whole.join(":");
        if let Some(fraction) = fraction.first() {
            text = format!("{text}.{fraction}");
        }
        Self::read(Kind::Time, &text)
    }
}

/// The moment a clock on the wall of the zone shows a time, given as if the wall were UTC's.
fn on_the_clock(wall: f64, zone: &Zone) -> f64 {
    if wall.abs() > REACH {
        return wall;
    }
    let local = wall as i64;
    let before = zone.offset_at(local - DAY);
    let after = zone.offset_at(local + DAY);
    let first = local - before.max(after);
    let fits = |ms: i64| zone.offset_at(ms) == local - ms;
    let second = local - before.min(after);
    let ms = if fits(first) {
        first
    } else if fits(second) {
        second
    } else {
        local - before
    };
    ms as f64
}

/// Days later at the same time of the zone's day.
fn add_days(from: f64, days: f64, zone: &Zone) -> f64 {
    let ms = from as i64;
    let wall = (ms + zone.offset_at(ms)) as f64 + days * DAY as f64;
    on_the_clock(wall, zone)
}

/// Months later at the same day and time, or the month's last day where it is shorter.
fn add_months(from: f64, months: f64, zone: &Zone) -> f64 {
    let ms = from as i64;
    let wall = ms + zone.offset_at(ms);
    let (year, month, day) = civil_from_days(wall.div_euclid(DAY));
    let all = (year * 12 + month - 1) as f64 + months;
    if all.abs() > 5_000_000.0 {
        return f64::INFINITY;
    }
    let (year, month) = ((all as i64).div_euclid(12), (all as i64).rem_euclid(12) + 1);
    let day = day.min(days_in_month(year, month));
    let ms = days_from_civil(year, month, day) * DAY + wall.rem_euclid(DAY);
    on_the_clock(ms as f64, zone)
}
