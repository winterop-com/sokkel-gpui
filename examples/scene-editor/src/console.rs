//! What the scene, its scripts and the editor tell the console, after the web's `console.ts`.

use sokkel_gpui::{LogLevel, LogLine, Zone};

/// The wall clock as the console prints it: `20:14:02.118`, at `ms` since 1970 in `zone`.
pub fn stamp(ms: i64, zone: &Zone) -> String {
    let within = (ms + zone.offset_at(ms)).rem_euclid(86_400_000);
    let (hours, minutes) = (within / 3_600_000, within / 60_000 % 60);
    let (seconds, millis) = (within / 1000 % 60, within % 1000);
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

/// A line of the console, written at `stamp`.
pub fn line(level: LogLevel, source: &str, text: impl Into<String>, stamp: &str) -> LogLine {
    LogLine::new(text.into())
        .at(stamp.to_owned())
        .level(level)
        .source(source.to_owned())
}
