//! The parts that came with the mail example.

use crate::Story;

mod files;
mod letters;
mod writing;

pub fn stories() -> Vec<Story> {
    [letters::stories(), files::stories(), writing::stories()].concat()
}
