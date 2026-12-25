mod data;
mod fleet;
mod globes;
mod glyphs;
mod grounds;
mod layers;
mod panel;
mod rosters;
mod scene;
mod tools;

use crate::Story;

pub fn stories() -> Vec<Story> {
    [
        grounds::stories(),
        globes::stories(),
        data::stories(),
        layers::stories(),
        panel::stories(),
        tools::stories(),
        glyphs::stories(),
        rosters::stories(),
    ]
    .into_iter()
    .flatten()
    .collect()
}
