//! Network, ported one to one from sokkel-ui's `examples/network/web`: a watch over a machine's
//! connections, on a map, in a table and charted over time, with a timeline to look back and alerts
//! to acknowledge. The machine is a simulated one: nothing here reads the one it runs on.

pub mod alerts;
mod app;
mod format;
pub mod model;
mod pages;
mod settings;
mod shell;
mod tones;
pub mod watch;

pub use app::Network;
