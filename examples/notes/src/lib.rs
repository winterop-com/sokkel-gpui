//! Notes, ported one to one from sokkel-ui's `examples/notes/web`: a vault of markdown notes that
//! link to each other, written beside the page they make, with a journal, tags, a graph and a search.

mod app;
pub mod backend;
mod dialogs;
pub mod model;
mod order;
mod pages;
mod palette;
pub mod search;
mod seed;
mod settings;
mod shell;
pub mod vault;

pub use app::Notes;
