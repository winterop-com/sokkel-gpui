//! Simulated feeds for a console without a live feed. Each is calculated from a seed and a
//! simulated time, and has the shape of its real feed. Thus the readers of the live feeds also read
//! it.
//!
//! The same time always gives the same picture, live or in a replay. A seed gives the same result
//! as the simulations of sokkel-ui.

mod clock;
mod coast;
mod draw;
mod flights;
mod health;
mod incidents;
mod network;
mod nmea;
mod orbits;

pub use clock::SimClock;
pub use coast::*;
pub use flights::*;
pub use health::*;
pub use incidents::*;
pub use network::*;
pub use nmea::*;
pub use orbits::*;

const SECOND: i64 = 1000;
const MINUTE: i64 = 60 * SECOND;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// A moment as JavaScript writes one: `2026-11-20T17:00:00.000Z`.
fn iso(at: i64) -> String {
    let at = jiff::Timestamp::from_millisecond(at).unwrap_or_default();
    format!("{at:.3}")
}
