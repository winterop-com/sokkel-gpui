//! sokkel-ui's parts for sound and video, for gpui: timelines to look back at and to cut on,
//! cameras, what a finder sees in a picture, and players. Playing is the app's: a part is given
//! frames as images and the position as a number.

mod artwork;
mod camera_control;
mod camera_wall;
mod chapters;
mod clip_timeline;
mod controls;
mod detection_gallery;
mod detection_overlay;
mod detection_timeline;
mod lrc;
mod lyrics;
mod media_bar;
mod media_card;
mod picture;
mod playback_timeline;
mod queue;
mod sleep_timer;
mod tiles;
mod track_list;
mod video_follow;

pub use artwork::{Artwork, ArtworkCover, ArtworkHue, ArtworkMotif, cover_for};
pub use camera_control::{CameraControl, CameraMove, CameraPreset};
pub use camera_wall::{Camera, CameraFact, CameraState, CameraWall};
pub use chapters::{chapter_index, chapter_span, next_chapter_start, previous_chapter_start};
pub use clip_timeline::{
    CLIP_ZOOM_MAX, CLIP_ZOOM_MIN, ClipChange, ClipDelete, ClipDrop, ClipSplit, ClipTimeline, ClipTrackChange,
    ClipTrackKind, TimelineClip, TimelineTrack, TrackChange, clip_fit_zoom, clip_zoom_step, format_timecode,
    place_clip,
};
pub use controls::MEDIA_RATES;
pub use detection_gallery::{DetectionGallery, Sighting, TileMin};
pub use detection_overlay::{DetectionLook, DetectionOverlay};
pub use detection_timeline::{DetectionTimeline, TimelineSpan};
pub use lrc::{LyricLine, ParsedLyrics, lyric_line_at, parse_lyrics};
pub use lyrics::{Lyrics, LyricsSource};
pub use media_bar::{MediaBar, MediaBarLayout, MediaChange, rows_height_for};
pub use media_card::{MediaCard, MediaGrid};
pub use picture::{PictureRegion, VideoPicture};
pub use playback_timeline::PlaybackTimeline;
pub use queue::{Queue, QueueEntry, QueueOptions, QueueWhere, RepeatMode, Seed, ShuffleOptions};
pub use sleep_timer::{SLEEP_MINUTES, SleepState, SleepTimer, SleepTimerMenu};
pub use track_list::{Track, TrackList, TrackProgress};
pub use video_follow::{VideoFollow, follow_region};
// what a deck needs too stands in the core
pub use sokkel_gpui::seconds::{format_length, format_remaining};
pub use sokkel_gpui::{
    AudioScrubber, CAPTION_SIZES, CaptionBackground, CaptionChoice, CaptionColor, CaptionEdge, CaptionStyle,
    CaptionTrack, Captions, CaptionsMenu, MediaSlider, chosen_caption_track,
};
