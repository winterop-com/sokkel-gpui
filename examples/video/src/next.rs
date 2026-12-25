//! What plays after a video, and the order the site's own page stands in.

use std::cmp::Reverse;

use crate::catalog::{VIDEOS, Video, seed_of, video_by_id};
use crate::data::Playlist;

/// What plays after `video`: its channel's first, then its topic's, then the rest, in the same order
/// every time.
pub fn up_next(video: &Video) -> Vec<&'static Video> {
    let mut next: Vec<_> = VIDEOS.iter().filter(|one| one.id != video.id).collect();
    next.sort_by_key(|one| {
        let near = 2 * u8::from(one.channel().id == video.channel().id) + u8::from(one.topic == video.topic);
        let stirred = seed_of(&format!("{}{}", one.id, video.id)) % 997;
        (Reverse(near), stirred)
    });
    next
}

/// The next video: a playlist's own while one plays, else the first of what plays next.
pub fn after(video: &Video, list: Option<&Playlist>) -> Option<&'static Video> {
    let Some(list) = list else {
        return up_next(video).first().copied();
    };
    let at = list.videos.iter().position(|id| id == video.id)?;
    video_by_id(list.videos.get(at + 1)?)
}

/// Every video for the viewer's home: newer first, stirred so that the channels mix.
pub fn picked() -> Vec<&'static Video> {
    let mut picked: Vec<_> = VIDEOS.iter().collect();
    picked.sort_by_key(|video| video.days + i64::from(seed_of(video.id) % 9) * 4);
    picked
}
