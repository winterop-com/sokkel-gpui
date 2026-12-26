//! Reads the values of an answer that can have any shape.

use jiff::{Timestamp, civil::DateTime, tz::TimeZone};
use serde_json::Value;

/// A number written as one.
pub fn number(value: &Value) -> Option<f64> {
    value.as_f64()
}

/// Text with something in it, without the spaces around it.
pub fn text(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|text| !text.is_empty())
}

/// A date and time, read as UTC when it names no zone.
pub fn instant(value: &Value) -> Option<Timestamp> {
    let written = text(value)?;
    let zoned = written.parse::<Timestamp>().ok();
    zoned.or_else(|| {
        let plain = written.parse::<DateTime>().ok()?;
        Some(plain.to_zoned_datetime(TimeZone::UTC).ok()?.timestamp())
    })
}
