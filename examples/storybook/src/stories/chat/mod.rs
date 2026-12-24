mod calls;
mod code_editor;
mod composers;
mod emoji;
mod markdown;

use crate::Story;

pub fn stories() -> Vec<Story> {
    [
        markdown::stories(),
        code_editor::stories(),
        emoji::stories(),
        calls::stories(),
        composers::stories(),
    ]
    .into_iter()
    .flatten()
    .collect()
}
