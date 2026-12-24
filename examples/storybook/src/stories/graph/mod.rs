//! Node graphs: a pipeline's steps, a run of them, one being edited, and a network of notes.

mod data;
mod editor;
mod kinds;
mod mini;
mod network;
mod pipeline;
mod run;

use crate::Story;

pub fn stories() -> Vec<Story> {
    let all = [
        pipeline::stories(),
        run::stories(),
        editor::stories(),
        network::stories(),
        kinds::stories(),
        mini::stories(),
    ];
    all.concat()
}
