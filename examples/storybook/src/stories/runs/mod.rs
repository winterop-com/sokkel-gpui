//! The parts that came with the runs example.

use crate::Story;

mod accounts;
mod adds;
mod doors;
mod edits;
mod happenings;
mod logs;
mod marks;
mod pages;
mod waits;

pub fn stories() -> Vec<Story> {
    [
        marks::stories(),
        logs::stories(),
        edits::stories(),
        doors::stories(),
        accounts::stories(),
        pages::stories(),
        adds::stories(),
        happenings::stories(),
        waits::stories(),
    ]
    .concat()
}
