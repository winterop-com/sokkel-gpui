//! How the site says a time, an alert and how a source stands.

use gpui::{App, SharedString};
use sokkel_gpui::{ActivityTone, AlertTone, Zone, dates};
use sokkel_gpui_tracking::{CheckFailure, CheckStatus, SourceAlert, SourceMode, SourceState};

use crate::site::{Site, Times};

/// A moment as a clock in a zone says it, with its seconds.
fn clock(at: i64, zone: &Zone) -> String {
    let second = (at + zone.offset_at(at)).div_euclid(1000).rem_euclid(60);
    format!("{}:{second:02}", dates::clock_time(at, zone))
}

impl Site {
    /// A moment as the site's clocks say it: `14:30:00 UTC`.
    pub fn clock(&self, at: i64, cx: &App) -> String {
        let time = clock(at, &self.zone(cx));
        match self.options.zone {
            Times::Utc => format!("{time} UTC"),
            Times::Local => time,
        }
    }
}

/// An alert in a sentence: `Flights is down`.
pub fn alert_text(alert: &SourceAlert, cx: &App) -> String {
    let stands = alert.change.to.name(cx).to_lowercase();
    match &alert.reason {
        Some(reason) => format!("{} is {stands} ({reason})", alert.label),
        None => format!("{} is {stands}", alert.label),
    }
}

/// The tones an alert is said in, on the ticker and in the list, by the status its source took.
pub fn alert_tones(status: CheckStatus) -> (AlertTone, ActivityTone) {
    match status {
        CheckStatus::Down => (AlertTone::Critical, ActivityTone::Critical),
        CheckStatus::Degraded => (AlertTone::Warning, ActivityTone::Warning),
        CheckStatus::Up => (AlertTone::Good, ActivityTone::Good),
        CheckStatus::Unknown => (AlertTone::Quiet, ActivityTone::Quiet),
    }
}

/// A status by the name its look is found by.
pub fn status_key(status: CheckStatus) -> &'static str {
    match status {
        CheckStatus::Up => "up",
        CheckStatus::Degraded => "degraded",
        CheckStatus::Down => "down",
        CheckStatus::Unknown => "unknown",
    }
}

/// How a source's data reaches the site.
pub fn mode_word(mode: SourceMode) -> &'static str {
    match mode {
        SourceMode::Live => "Live",
        SourceMode::Simulated => "Simulated",
        SourceMode::Off => "Off",
    }
}

/// Why a check failed.
pub fn failure_text(failure: &CheckFailure, cx: &App) -> String {
    let reason = failure.reason.name(cx);
    match &failure.actual {
        Some(actual) => format!("{reason}: {actual}"),
        None => reason.to_string(),
    }
}

/// What a source's tile and row say under its status: that it is off, stood in for, or why it is
/// not up.
pub fn source_note(source: &SourceState, cx: &App) -> Option<SharedString> {
    if !source.enabled {
        return Some("Switched off".into());
    }
    if source.fallback {
        return Some("Live read failed; showing the simulation".into());
    }
    let failure = source.results.iter().find_map(|result| result.failure.as_ref())?;
    Some(failure_text(failure, cx).into())
}

/// The latencies a source answered with, in milliseconds, the reads without an answer left out.
pub fn latencies(source: &SourceState) -> Vec<f64> {
    let answered = source.latency.iter().flatten();
    answered.map(|latency| latency.as_secs_f64() * 1000.0).collect()
}
