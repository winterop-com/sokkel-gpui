use crate::Story;

mod cameras;
mod clips;
mod detections;
mod library;
mod players;
mod street;
mod timelines;

pub fn stories() -> Vec<Story> {
    [
        timelines::stories(),
        clips::stories(),
        cameras::stories(),
        detections::stories(),
        library::stories(),
        players::stories(),
    ]
    .concat()
}
