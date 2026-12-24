//! Simulated feeds for a console that has no live one at hand. Each is worked out from a seed and a
//! simulated moment and written in the shape its real feed has, so it is read through the same
//! readers a live feed is, and the same moment is the same picture whether it is reached live or
//! played back. A seed gives what sokkel-ui's simulations give for it.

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
