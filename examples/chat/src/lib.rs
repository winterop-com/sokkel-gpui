//! Chat, ported one to one from sokkel-ui's `examples/chat/web`: a team's channels and
//! conversations with threads, reactions, files, pins and calls, and simulated teammates who write,
//! answer, react and join.

mod app;
mod compose;
mod dialogs;
pub mod live;
mod messages;
pub mod model;
mod pages;
mod panel;
mod seed;
mod settings;
mod shell;
pub mod teammates;
pub mod words;

pub use app::{Asked, Chat};
