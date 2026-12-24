//! The parts that came with the runs example.

use crate::Story;

mod adds;
mod doors;
mod edits;
mod logs;
mod marks;
mod pages;

pub fn stories() -> Vec<Story> {
    [
        marks::stories(),
        logs::stories(),
        edits::stories(),
        doors::stories(),
        pages::stories(),
        adds::stories(),
    ]
    .concat()
}
