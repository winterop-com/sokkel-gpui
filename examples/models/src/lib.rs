//! Models, ported one to one from sokkel-ui's `examples/models`: Tidevann's local model runner,
//! with the library on the disk, pulls, a streaming chat, a comparison and the runner itself.
//! Everything is made up: no model runs, nothing is downloaded and no disk is touched.

mod app;
mod attach;
pub mod data;
mod delete;
pub mod engine;
mod js;
mod pages;
mod settings;
mod shell;

pub use app::Models;
