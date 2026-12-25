//! The control site, ported one to one from sokkel-ui's `examples/control/web`: many feeds on one
//! map and one status wall, with an operator's view, the sources and their checks, and a second
//! window kept in step. Every source is simulated until a person asks for its live read.

mod app;
pub mod live;
mod map;
mod pages;
pub mod picture;
mod settings;
mod shell;
pub mod site;
pub mod sources;
mod words;

pub use app::Control;
