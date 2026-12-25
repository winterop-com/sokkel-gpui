//! Harbor watch, ported one to one from sokkel-ui's `examples/harbor/web`: vessels and aircraft
//! round three harbors on a map, with their affiliations, the watch's tasks and zones, a log, and a
//! timeline to look back. The waters are simulated: nothing here listens to a receiver or a feed.

mod app;
pub mod data;
mod dialogs;
mod format;
mod map;
mod pages;
mod settings;
mod shell;
mod tasks;
#[cfg(test)]
mod tests;

pub use app::{Harbor, LogShown, TasksShown};
pub use dialogs::Asked;
