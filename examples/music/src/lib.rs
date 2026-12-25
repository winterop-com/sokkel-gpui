//! The music player, ported one to one from sokkel-ui's `examples/music`: a library of songs a
//! synthesizer makes, its playlists and its radio, with the player along the foot. Nothing sounds:
//! the library has no way to play sound yet.

mod app;
pub mod catalog;
pub mod data;
mod dialogs;
mod js;
pub mod look;
pub mod lyrics;
mod pages;
mod panel;
pub mod player;
mod player_bar;
pub mod search;
mod settings;
mod shell;
mod songs;
mod sounds;
pub mod synth;

pub use app::Music;
