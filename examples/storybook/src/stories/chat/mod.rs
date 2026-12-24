mod calls;
mod code_editor;
mod composers;
mod emoji;
mod markdown;
mod team;

use crate::Story;

pub fn stories() -> Vec<Story> {
    [
        markdown::stories(),
        code_editor::stories(),
        emoji::stories(),
        calls::stories(),
        composers::stories(),
        team::stories(),
    ]
    .into_iter()
    .flatten()
    .collect()
}
