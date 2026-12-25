//! The camera watch, ported one to one from sokkel-ui's `examples/cameras`: a wall of live feeds,
//! what the finder sees in each, zones that raise alerts, and the last half hour reviewed. Nothing
//! here is a camera: every picture is painted from a simulated world.

mod app;
mod data;
mod facts;
mod feed;
mod finder;
mod format;
mod pages;
mod settings;
mod shell;
mod sim;
mod watch;

pub use app::Cameras;
