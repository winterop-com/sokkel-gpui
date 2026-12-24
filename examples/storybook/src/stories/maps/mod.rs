mod fleet;
mod glyphs;
mod grounds;
mod layers;
mod rosters;
mod scene;
mod tools;

use crate::Story;

pub fn stories() -> Vec<Story> {
    [
        grounds::stories(),
        layers::stories(),
        tools::stories(),
        glyphs::stories(),
        rosters::stories(),
    ]
    .into_iter()
    .flatten()
    .collect()
}
