//! Tasks, ported one to one from sokkel-ui's `examples/tasks/web`: lists in the rail, a quick add,
//! and tasks edited in place, as rows in the person's own order or on a board of their states.

mod app;
pub mod data;
pub mod lists;
mod page;
mod settings;

pub use app::Tasks;
