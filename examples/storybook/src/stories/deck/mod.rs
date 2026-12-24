use crate::Story;

mod decks;
mod harbor;
mod overlays;
mod slides;
mod talk;
mod zones;

pub fn stories() -> Vec<Story> {
    [
        slides::stories(),
        overlays::stories(),
        decks::stories(),
        zones::stories(),
    ]
    .concat()
}
