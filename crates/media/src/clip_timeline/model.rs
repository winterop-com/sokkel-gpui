//! The data of a clip timeline, and the calculations to draw and edit it. Every time is in seconds.

use std::sync::Arc;

use gpui::SharedString;
use sokkel_gpui::{Icon, KindColor, icons};

/// The kind of a track. It sets the icon, the default color of the clips, and which clips can move
/// to the track.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClipTrackKind {
    Video,
    Audio,
    Title,
}

impl ClipTrackKind {
    pub fn icon(self) -> Icon {
        match self {
            Self::Video => icons::FILM,
            Self::Audio => icons::AUDIO_LINES,
            Self::Title => icons::TYPE,
        }
    }

    pub fn default_color(self) -> KindColor {
        match self {
            Self::Video => KindColor::Blue,
            Self::Audio => KindColor::Green,
            Self::Title => KindColor::Violet,
        }
    }

    pub(super) fn word(self) -> &'static str {
        match self {
            Self::Video => "clipTimeline.kinds.video",
            Self::Audio => "clipTimeline.kinds.audio",
            Self::Title => "clipTimeline.kinds.title",
        }
    }
}

/// One row of the timeline.
#[derive(Clone, Debug, PartialEq)]
pub struct TimelineTrack {
    pub id: SharedString,
    pub name: SharedString,
    pub kind: ClipTrackKind,
    /// Whether the sound of the track is off. Its clips are then faint.
    pub muted: bool,
    /// Whether the track is locked. Its clips cannot change, and nothing can be dropped on it.
    pub locked: bool,
    /// Whether the track is not in the picture. Its clips are then faint.
    pub hidden: bool,
}

impl TimelineTrack {
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>, kind: ClipTrackKind) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind,
            muted: false,
            locked: false,
            hidden: false,
        }
    }

    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }

    pub fn locked(mut self, locked: bool) -> Self {
        self.locked = locked;
        self
    }

    pub fn hidden(mut self, hidden: bool) -> Self {
        self.hidden = hidden;
        self
    }
}

/// One clip on a track.
#[derive(Clone, Debug, PartialEq)]
pub struct TimelineClip {
    pub id: SharedString,
    /// The id of the track of the clip.
    pub track: SharedString,
    pub start: f64,
    pub duration: f64,
    /// The start of the clip in its source.
    pub in_point: f64,
    /// The length of the source. A trim never goes beyond its ends.
    pub source_duration: Option<f64>,
    pub label: SharedString,
    /// The color of the clip. The default is the color of the kind of its track.
    pub color: Option<KindColor>,
    /// The loudness of the full source, from 0 to 1.
    pub waveform: Option<Arc<[f32]>>,
}

impl TimelineClip {
    pub fn new(
        id: impl Into<SharedString>,
        track: impl Into<SharedString>,
        start: f64,
        duration: f64,
        label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            track: track.into(),
            start,
            duration,
            in_point: 0.0,
            source_duration: None,
            label: label.into(),
            color: None,
            waveform: None,
        }
    }

    pub fn in_point(mut self, at: f64) -> Self {
        self.in_point = at;
        self
    }

    pub fn source_duration(mut self, length: f64) -> Self {
        self.source_duration = Some(length);
        self
    }

    pub fn color(mut self, color: KindColor) -> Self {
        self.color = Some(color);
        self
    }

    pub fn waveform(mut self, peaks: impl Into<Arc<[f32]>>) -> Self {
        self.waveform = Some(peaks.into());
        self
    }

    pub fn end(&self) -> f64 {
        self.start + self.duration
    }

    /// The loudness of the part of its source it plays.
    pub(super) fn peaks(&self) -> &[f32] {
        let peaks = self.waveform.as_deref().unwrap_or_default();
        let source = self.source_duration.unwrap_or(self.in_point + self.duration);
        if source <= 0.0 {
            return &[];
        }
        let count = peaks.len() as f64;
        let from = (self.in_point / source * count).floor() as usize;
        let to = ((self.in_point + self.duration) / source * count).ceil() as usize;
        &peaks[from.min(peaks.len())..to.max(from + 2).min(peaks.len())]
    }
}

/// The changes of one clip after a move or a trim. Only the changed fields have a value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClipChange {
    pub id: SharedString,
    pub start: Option<f64>,
    pub duration: Option<f64>,
    pub in_point: Option<f64>,
    pub track: Option<SharedString>,
}

impl ClipChange {
    /// Applies the changes to the clip.
    pub fn apply(&self, clip: &mut TimelineClip) {
        clip.start = self.start.unwrap_or(clip.start);
        clip.duration = self.duration.unwrap_or(clip.duration);
        clip.in_point = self.in_point.unwrap_or(clip.in_point);
        if let Some(track) = &self.track {
            clip.track = track.clone();
        }
    }
}

/// The change from a toggle in a header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackChange {
    Muted(bool),
    Hidden(bool),
    Locked(bool),
}

/// The minimum and the maximum width of one second for a zoom from the timeline, in px.
pub const CLIP_ZOOM_MIN: f32 = 0.05;
pub const CLIP_ZOOM_MAX: f32 = 600.0;
/// The fit's floor: a second at least this wide, unless the length would then outgrow
/// [`FIT_ROOM`], to which it is fitted instead.
const FIT_FLOOR: f32 = 16.0;
const FIT_ROOM: f32 = 960.0;
/// The least room a labeled tick takes, in px.
const TICK_ROOM: f64 = 88.0;
/// Two times nearer than this are one.
pub(super) const NEAR: f64 = 1e-6;

/// The steps ticks are placed at past the frame steps.
const SECOND_STEPS: [f64; 13] = [
    1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1800.0, 3600.0,
];

/// The zoom, in px per second, at which `length` seconds fit in lanes with a width of `room` px. It
/// has a minimum, so that the clips stay visible as separate clips.
pub fn clip_fit_zoom(room: f32, length: f64) -> f32 {
    let span = length.max(1.0) as f32;
    (room / span).max(FIT_FLOOR.min(FIT_ROOM / span))
}

/// The next zoom for a button. Each of `steps` is a quarter larger, or smaller for a number below
/// zero. The zoom stays in its limits.
pub fn clip_zoom_step(pixels_per_second: f32, steps: i32) -> f32 {
    (pixels_per_second * 1.25f32.powi(steps)).clamp(CLIP_ZOOM_MIN, CLIP_ZOOM_MAX)
}

/// The step between labeled ticks: the first of 1, 2, 5 and 10 frames, then 1 s to 1 h, with room
/// for its label.
pub(super) fn tick_step(pixels_per_second: f32, fps: f64) -> f64 {
    let frame = 1.0 / fps.round().max(1.0);
    [frame, 2.0 * frame, 5.0 * frame, 10.0 * frame]
        .into_iter()
        .chain(SECOND_STEPS)
        .find(|step| step * f64::from(pixels_per_second) >= TICK_ROOM)
        .unwrap_or(SECOND_STEPS[SECOND_STEPS.len() - 1])
}

/// A time as timecode, `HH:MM:SS:FF`, at `fps` frames per second.
pub fn format_timecode(seconds: f64, fps: f64) -> String {
    let rate = fps.round().max(1.0) as u64;
    let frames = (seconds.max(0.0) * rate as f64).round() as u64;
    let whole = frames / rate;
    let width = (rate - 1).to_string().len().max(2);
    let (hour, minute, second) = (whole / 3600, whole / 60 % 60, whole % 60);
    format!("{hour:02}:{minute:02}:{second:02}:{:0width$}", frames % rate)
}

/// The target nearest `time` within `reach` seconds.
pub(super) fn nearest(time: f64, targets: &[f64], reach: f64) -> Option<f64> {
    let away = |target: &f64| (target - time).abs();
    let near = targets.iter().copied().filter(|target| away(target) <= reach);
    near.min_by(|a, b| away(a).total_cmp(&away(b)))
}

/// The position of a clip of `duration` with the requested position `start`, among `others` (start,
/// duration) on its track. It never overlaps another clip.
///
/// It is the requested position when that is free. Otherwise it is the nearest free position beside
/// a clip in the way. It is `None` when no such position is within the length of the clip from the
/// requested one.
pub fn place_clip(start: f64, duration: f64, others: &[(f64, f64)]) -> Option<f64> {
    let asked = start.max(0.0);
    let clear = |at: f64, (start, length): &(f64, f64)| at + duration <= start + NEAR || at >= start + length - NEAR;
    let free = |at: &f64| *at >= -NEAR && others.iter().all(|other| clear(*at, other));
    if free(&asked) {
        return Some(asked);
    }
    let away = |at: &f64| (at - asked).abs();
    others
        .iter()
        .flat_map(|(start, length)| [start + length, start - duration])
        .filter(free)
        .min_by(|a, b| away(a).total_cmp(&away(b)))
        .filter(|at| away(at) <= duration)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timecode_counts_frames_and_steps_leave_room_for_labels() {
        assert_eq!(format_timecode(61.5, 30.0), "00:01:01:15");
        assert_eq!(format_timecode(3600.0, 120.0), "01:00:00:000");
        assert_eq!(tick_step(40.0, 30.0), 5.0);
        assert_eq!(tick_step(600.0, 30.0), 5.0 / 30.0);
        assert_eq!(tick_step(0.001, 30.0), 3600.0);
    }

    #[test]
    fn the_fit_never_grows_too_tight() {
        assert_eq!(clip_fit_zoom(900.0, 30.0), 30.0);
        assert_eq!(clip_fit_zoom(300.0, 30.0), 16.0);
        // an hour at the floor would be far too wide: it is fitted to 960
        assert_eq!(clip_fit_zoom(300.0, 3600.0), 960.0 / 3600.0);
        assert_eq!(clip_zoom_step(500.0, 9), CLIP_ZOOM_MAX);
    }

    #[test]
    fn a_clip_lands_beside_what_is_in_its_way() {
        let others = [(4.0, 4.0), (10.0, 2.0)];
        assert_eq!(place_clip(1.0, 3.0, &others), Some(1.0));
        assert_eq!(place_clip(3.0, 3.0, &others), Some(1.0));
        assert_eq!(place_clip(7.5, 2.0, &others), Some(8.0));
        // too long for the gap between them, and the ends are too far
        assert_eq!(place_clip(5.0, 5.0, &[(0.0, 20.0)]), None);
    }

    #[test]
    fn only_the_played_part_of_a_sound_is_drawn() {
        let peaks: Vec<f32> = (0..10).map(|n| n as f32 / 10.0).collect();
        let clip = TimelineClip::new("a", "A1", 0.0, 3.0, "Surf")
            .in_point(2.0)
            .source_duration(10.0)
            .waveform(peaks);
        assert_eq!(clip.peaks(), [0.2, 0.3, 0.4]);
    }
}
