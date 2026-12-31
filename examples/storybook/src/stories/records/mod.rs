//! The parts that came with the records example.

use crate::Story;

mod builder;
mod fields;
mod hover_cards;
mod sheets;
mod words;

pub fn stories() -> Vec<Story> {
    [
        words::stories(),
        hover_cards::stories(),
        fields::stories(),
        sheets::stories(),
        builder::stories(),
    ]
    .concat()
}
