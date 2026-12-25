//! What a tile says of its camera beside the picture: a battery camera's charge, the signal it
//! sends on, and how far behind live its picture runs, moving slowly with the scene's clock.

use sokkel_gpui::icons;
use sokkel_gpui_media::CameraFact;

use crate::data::{CameraRow, State};
use crate::sim::world::{CameraSpec, js_round};

/// A slow swing between 0 and 1, its own for each camera.
fn swing(seed: f64, t: f64, period: f64) -> f64 {
    0.5 + 0.5 * (t / period + seed).sin()
}

/// The charge a battery camera holds: it runs down through the day and is topped up at midnight.
fn charge(t: f64) -> f64 {
    js_round(96.0 - (t.rem_euclid(86_400.0) / 86_400.0) * 70.0)
}

/// A camera's facts as its tile shows them: the charge while it rests, and the signal and the lag
/// too while it sends.
pub fn facts_of(spec: &CameraSpec, row: &CameraRow, t: f64) -> Vec<CameraFact> {
    let mut facts = Vec::new();
    let sends = row.state.sends();
    if spec.battery && (sends || row.state == State::Asleep) {
        let charge = charge(t);
        let icon = if charge < 30.0 {
            icons::BATTERY_LOW
        } else {
            icons::BATTERY_MEDIUM
        };
        facts.push(CameraFact::new("Battery", format!("{charge}%")).icon(icon));
    }
    if sends {
        let seed = f64::from(spec.seed);
        let signal = js_round(-48.0 - 22.0 * swing(seed, t, 90.0));
        facts.push(CameraFact::new("Signal", format!("\u{2212}{} dBm", -signal)).icon(icons::WIFI));
        let behind = js_round((0.4 + 0.8 * swing(seed * 2.0, t, 40.0)) * 10.0) / 10.0;
        facts.push(CameraFact::new("Behind live", format!("{behind:.1} s")).icon(icons::TIMER));
    }
    facts
}
