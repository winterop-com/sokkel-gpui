//! Flight watch, ported one to one from sokkel-ui's `examples/flights/web`: aircraft over southern
//! Norway and the North Sea on a map with their trails, listed and filtered, one of them followed,
//! and the last hour played back. They are simulated until a person chooses the live feed in the
//! settings, which asks adsb.lol for the aircraft around the middle of the map.

mod app;
pub mod feed;
pub mod flights;
pub mod live;
mod pages;
pub mod prefs;
mod settings;
mod shell;

pub use app::Flights;
