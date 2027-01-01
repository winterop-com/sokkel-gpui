use crate::Story;

mod cameras;
mod clips;
mod detections;
mod library;
mod players;
pub(super) mod recordings;
mod sound;
mod street;
mod timelines;
mod video;
mod watch;

pub fn stories() -> Vec<Story> {
    [
        timelines::stories(),
        clips::stories(),
        cameras::stories(),
        detections::stories(),
        library::stories(),
        players::stories(),
        recordings::stories(),
        sound::stories(),
        watch::stories(),
        video::stories(),
    ]
    .concat()
}
