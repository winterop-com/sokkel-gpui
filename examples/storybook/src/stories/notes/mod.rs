//! The parts that came with the notes example.

use crate::Story;

mod lists;
mod panes;
mod searches;

pub fn stories() -> Vec<Story> {
    [searches::stories(), panes::stories(), lists::stories()].concat()
}
