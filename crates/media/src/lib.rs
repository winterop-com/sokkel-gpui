//! The parts of sokkel-ui for sound and video, for gpui. There are timelines for playback and for
//! editing, cameras, detections in a picture, and players. The app plays the media: it gives a part
//! the frames as images, and the position as a number.

mod artwork;
mod audio_player;
mod camera_control;
mod camera_wall;
mod channel_row;
mod chapter_list;
mod chapters;
mod clip_timeline;
mod controls;
mod detection_gallery;
mod detection_overlay;
mod detection_timeline;
mod follow;
mod lrc;
mod lyrics;
mod media_actions;
mod media_bar;
mod media_card;
mod picture;
mod playback_timeline;
mod queue;
mod sleep_timer;
mod sound;
mod sound_visualizer;
mod speak_button;
#[cfg(target_os = "macos")]
mod surface;
mod tiles;
mod track_list;
mod transcript;
mod up_next;
mod video_follow;
mod video_player;
mod video_stats_overlay;
mod watch_layout;
mod waveform;

pub use artwork::{Artwork, ArtworkCover, ArtworkHue, ArtworkMotif, cover_for, seed_hash};
pub use audio_player::{AudioChange, AudioPlayer};
pub use camera_control::{CameraControl, CameraMove, CameraPreset};
pub use camera_wall::{Camera, CameraFact, CameraState, CameraWall};
pub use channel_row::ChannelRow;
pub use chapter_list::{ChapterList, MediaChapter, chapter_starts};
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
pub use media_actions::{MediaActions, MediaRating};
pub use media_bar::{MediaBar, MediaBarLayout, MediaChange, rows_height_for};
pub use media_card::{MediaCard, MediaGrid};
pub use picture::{PictureRegion, VideoPicture};
pub use playback_timeline::PlaybackTimeline;
pub use queue::{Queue, QueueEntry, QueueOptions, QueueWhere, RepeatMode, Seed, ShuffleOptions};
pub use sleep_timer::{SLEEP_MINUTES, SleepState, SleepTimer, SleepTimerMenu};
pub use sound::{MUSIC_RANGE, SoundKind, SoundMeter, SoundRange, VOICE_RANGE, band_levels, frequency_bytes};
pub use sound_visualizer::{SoundEffect, SoundRamp, SoundRampBy, SoundVisualizer};
pub use speak_button::{SpeakButton, SpeakPress, SpeakState};
#[cfg(target_os = "macos")]
pub use surface::VideoSurface;
pub use track_list::{Track, TrackList, TrackProgress};
pub use transcript::{Transcript, TranscriptLine, transcript_line_at};
pub use up_next::UpNext;
pub use video_follow::{VideoFollow, follow_region};
pub use video_player::{VideoChange, VideoPlayer, VideoQuality, VideoSoundTrack, VideoTrouble};
pub use video_stats_overlay::{
    VideoStats, VideoStatsOverlay, VideoStatsTone, format_bitrate, format_bitrate_in, format_resolution,
};
pub use watch_layout::WatchLayout;
pub use waveform::Waveform;
// what a deck needs too stands in the core
pub use sokkel_gpui::seconds::{format_length, format_remaining};
pub use sokkel_gpui::{
    AudioScrubber, CAPTION_SIZES, CaptionBackground, CaptionChoice, CaptionColor, CaptionEdge, CaptionStyle,
    CaptionTrack, Captions, CaptionsMenu, MediaSlider, chosen_caption_track,
};
