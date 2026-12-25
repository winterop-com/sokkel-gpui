//! Departures, ported one to one from sokkel-ui's `examples/departures/web`: each station's next
//! departures, the notices of trouble on the lines, the lines themselves, and a station's board on
//! its own for a screen on the wall. The trains are Tidevann's, worked out from the clock.

mod app;
pub mod network;
mod pages;
mod settings;

pub use app::{Departures, Settings};
