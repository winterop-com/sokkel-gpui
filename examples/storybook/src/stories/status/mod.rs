//! The parts that came with the status example.

use crate::Story;

mod figures;
mod moments;
mod rows;

pub fn stories() -> Vec<Story> {
    [figures::stories(), rows::stories(), moments::stories()].concat()
}
