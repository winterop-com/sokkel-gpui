//! Tidevann's video editor, ported one to one from sokkel-ui's `examples/cut`: projects cut from a
//! bin of clips that are painted and synthesized as they are asked for, with a preview, an
//! inspector and a timeline of many tracks, undo and redo, and an export to a movie file.

mod app;
mod dialogs;
mod editor;
pub mod export;
pub mod history;
pub mod media;
pub mod model;
pub mod movie;
mod pages;
pub mod playback;
pub mod render;
pub mod seed;
mod settings;
mod shell;
pub mod sound;
mod stills;

pub use app::{Asking, Cut};
