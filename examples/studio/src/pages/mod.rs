//! The app's pages: the work area with an editor for each kind of file, and the runs.

mod canvas;
mod parts;
mod pipeline;
mod problems;
mod query;
mod results;
mod runs;
mod schema;
mod step;
mod table;
mod work;

pub use results::ResultRow;
pub use runs::{draw as runs, one as run};
pub use step::refusal as step_name_refusal;
pub use work::draw as work;
