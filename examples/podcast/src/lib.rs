//! The podcast player, ported one to one from sokkel-ui's `examples/podcast`: ten made-up shows whose
//! episodes a synthesizer speaks, with a queue, downloads and the player along the foot. Nothing
//! sounds: the library has no way to play sound yet.

mod app;
pub mod backend;
pub mod catalog;
pub mod discover;
mod js;
mod pages;
pub mod parts;
mod player_bar;
pub mod script;
mod settings;
mod shell;
mod sounds;
pub mod state;
pub mod stats;
pub mod voice;

pub use app::Podcast;
pub use player_bar::RATES;
