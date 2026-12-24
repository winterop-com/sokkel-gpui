//! The parts that came with the casework example.

use crate::Story;

mod files;
mod marks;
mod words;

pub fn stories() -> Vec<Story> {
    [files::stories(), marks::stories(), words::stories()].concat()
}
