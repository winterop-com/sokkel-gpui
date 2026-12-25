//! Tidevann's video site, ported one to one from sokkel-ui's `examples/video`: channels and their
//! videos, a watch page, comments, playlists, a history and downloads. Nothing here is a file:
//! every clip is painted from its scene as it plays, and its sound is made.

mod app;
mod catalog;
mod clips;
mod data;
mod dialogs;
mod format;
mod next;
mod pages;
mod parts;
mod player;
mod search;
mod settings;
mod shell;
mod sounds;
#[cfg(test)]
mod web;

pub use app::VideoSite;
