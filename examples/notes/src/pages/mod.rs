//! The app's pages, a file each.

mod daily;
mod graph;
mod list;
mod note;
mod panel;
mod search;
mod tags;

pub use daily::draw as daily;
pub use graph::draw as graph;
pub use list::{NOTE_KIND, draw as all_notes};
pub use note::draw as note;
pub use panel::draw as note_panel;
pub use search::draw as search;
pub use tags::{draw as tags, one as tag};
