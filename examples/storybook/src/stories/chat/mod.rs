mod answers;
mod calls;
mod code_editor;
mod comments;
mod composers;
mod diff_view;
mod emoji;
mod markdown;
mod questions;
mod replies;
mod team;

use crate::Story;

pub fn stories() -> Vec<Story> {
    [
        markdown::stories(),
        code_editor::stories(),
        diff_view::stories(),
        emoji::stories(),
        calls::stories(),
        composers::stories(),
        team::stories(),
        answers::stories(),
        replies::stories(),
        questions::stories(),
        comments::stories(),
    ]
    .into_iter()
    .flatten()
    .collect()
}
