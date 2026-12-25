//! An edit: tracks of clips laid along one time axis in seconds. A picture or a sound plays its
//! source from `in_point` for `duration` seconds, starting at `start`; a title writes its text over
//! the picture for its time. Every change makes the next edit from the one before, so undo and redo
//! hold whole edits. The sums are the web's `model.ts`, in its order, so a time lands on its frame.

use std::sync::Arc;

use gpui::SharedString;
use serde::{Deserialize, Serialize};
use sokkel_gpui_media::{ClipChange, ClipTrackKind, TrackChange, format_timecode};
use tidevann_shared::backend::Row;

use crate::media::{Source, source_of};

/// What a track holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrackKind {
    Video,
    Audio,
    Title,
}

impl TrackKind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Title => "title",
        }
    }

    pub fn on_timeline(self) -> ClipTrackKind {
        match self {
            Self::Video => ClipTrackKind::Video,
            Self::Audio => ClipTrackKind::Audio,
            Self::Title => ClipTrackKind::Title,
        }
    }
}

fn off(on: &bool) -> bool {
    !on
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: SharedString,
    pub name: SharedString,
    pub kind: TrackKind,
    #[serde(default, skip_serializing_if = "off")]
    pub muted: bool,
    #[serde(default, skip_serializing_if = "off")]
    pub locked: bool,
    #[serde(default, skip_serializing_if = "off")]
    pub hidden: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: SharedString,
    pub track: SharedString,
    pub start: f64,
    pub duration: f64,
    /// Where in its source it starts; 0 for a title.
    pub in_point: f64,
    /// The bin's source it plays; none for a title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<SharedString>,
    /// Its own name; the source's without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<SharedString>,
    /// The words a title writes over the picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<SharedString>,
    /// How loud a sound plays, from 0 to 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<f64>,
}

impl Clip {
    /// One of nothing, to be given its source or its words.
    pub fn new(id: impl Into<SharedString>, track: impl Into<SharedString>, start: f64, duration: f64) -> Self {
        Self {
            id: id.into(),
            track: track.into(),
            start,
            duration,
            in_point: 0.0,
            source: None,
            name: None,
            text: None,
            volume: None,
        }
    }

    pub fn source(&self) -> Option<&'static Source> {
        source_of(self.source.as_deref()?)
    }

    pub fn end(&self) -> f64 {
        self.start + self.duration
    }

    /// Whether it plays at second `t`.
    pub fn plays_at(&self, t: f64) -> bool {
        self.start <= t + NEAR && t < self.end() - NEAR
    }

    /// Whether second `t` cuts it in two.
    pub fn holds(&self, t: f64) -> bool {
        self.start < t && t < self.end()
    }

    /// Its own name, a title's words, or its source's name.
    pub fn title(&self) -> SharedString {
        let given = self.name.clone().filter(|name| !name.is_empty());
        given.unwrap_or_else(|| match &self.text {
            Some(text) if text.is_empty() => "Title".into(),
            Some(text) => text.clone(),
            None => self.source().map_or("Clip", |source| source.name).into(),
        })
    }

    /// Holds it to its source and to the frames.
    fn hold(&mut self) {
        let source = self.source().map(|source| source.duration);
        self.start = on_frame(self.start);
        self.in_point = source.map_or(0.0, |length| on_frame(self.in_point).min(length - FRAME));
        let most = source.map_or(f64::INFINITY, |length| length - self.in_point);
        self.duration = FRAME.max(on_frame(self.duration).min(most));
    }
}

/// What undo and redo step between.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Edit {
    pub tracks: Vec<Track>,
    pub clips: Vec<Clip>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: SharedString,
    /// Who made it.
    pub owner: SharedString,
    /// Milliseconds since 1970.
    pub created: i64,
    pub updated: i64,
    #[serde(flatten)]
    pub edit: Arc<Edit>,
}

impl Row for Project {
    fn id(&self) -> &str {
        &self.id
    }
}

/// Frames a second.
pub const FPS: f64 = 30.0;

pub const FRAME: f64 = 1.0 / FPS;

/// Two times nearer than this are one.
const NEAR: f64 = 1e-6;

/// The tracks a new project starts with, from the top: a title over the picture, the picture, and
/// two of sound.
pub fn default_tracks() -> Vec<Track> {
    [
        ("T1", "Titles", TrackKind::Title),
        ("V1", "Picture", TrackKind::Video),
        ("A1", "Sound 1", TrackKind::Audio),
        ("A2", "Sound 2", TrackKind::Audio),
    ]
    .into_iter()
    .map(|(id, name, kind)| Track {
        id: id.into(),
        name: name.into(),
        kind,
        muted: false,
        locked: false,
        hidden: false,
    })
    .collect()
}

/// To the nearest whole number, a half up, as `Math.round` does.
pub fn round(value: f64) -> f64 {
    let whole = value.floor();
    if value - whole >= 0.5 { whole + 1.0 } else { whole }
}

/// A time on the nearest frame, where every change lands.
pub fn on_frame(seconds: f64) -> f64 {
    (round(seconds * FPS) / FPS).max(0.0)
}

pub fn timecode(seconds: f64) -> String {
    format_timecode(seconds, FPS)
}

/// Reads a time typed as a timecode (00:04:12), as minutes and seconds (0:04) or as seconds (4.4).
pub fn parse_time(text: &str) -> Option<f64> {
    let number = |part: &str| {
        let (whole, rest) = part.split_once('.').unwrap_or((part, "0"));
        let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
        (digits(whole) && digits(rest))
            .then(|| part.parse::<f64>().ok())
            .flatten()
    };
    let parts: Option<Vec<f64>> = text.trim().split(':').map(number).collect();
    match parts?.as_slice() {
        [seconds] => Some(*seconds),
        [minutes, seconds] => Some(minutes * 60.0 + seconds),
        [minutes, seconds, frames] => Some(minutes * 60.0 + seconds + frames / FPS),
        [hours, minutes, seconds, frames] => Some(hours * 3600.0 + minutes * 60.0 + seconds + frames / FPS),
        _ => None,
    }
}

/// A length as a person reads it: 1:24, or 0:08.
pub fn length_text(seconds: f64) -> String {
    let whole = round(seconds) as i64;
    format!("{}:{:02}", whole.div_euclid(60), whole % 60)
}

/// Makes new clips' ids: the moment, and a count that runs on.
#[derive(Clone, Debug, Default)]
pub struct ClipIds {
    made: u64,
    pub now: i64,
}

impl ClipIds {
    fn next(&mut self) -> SharedString {
        self.made += 1;
        let mut digits = Vec::new();
        let mut rest = self.now.unsigned_abs();
        while rest > 0 {
            digits.push(char::from_digit((rest % 36) as u32, 36).unwrap_or('0'));
            rest /= 36;
        }
        let moment: String = digits.iter().rev().collect();
        format!("clip-{moment}-{}", self.made).into()
    }
}

/// How long a source's clip runs as it is placed: a picture up to 8 seconds, a sound up to 16.
pub fn placed_length(source: &Source) -> f64 {
    let most = if source.kind == TrackKind::Video { 8.0 } else { 16.0 };
    source.duration.min(most)
}

fn source_clip(source: &Source, track: &str, start: f64, ids: &mut ClipIds) -> Clip {
    Clip {
        source: Some(source.id.into()),
        volume: (source.kind == TrackKind::Audio).then_some(0.8),
        ..Clip::new(ids.next(), track.to_owned(), on_frame(start), placed_length(source))
    }
}

/// An edit with a clip more, and that clip's id.
type Placed = (Edit, SharedString);

impl Edit {
    /// To the end of its last clip.
    pub fn length(&self) -> f64 {
        self.clips.iter().map(Clip::end).fold(0.0, f64::max)
    }

    pub fn track(&self, id: &str) -> Option<&Track> {
        self.tracks.iter().find(|track| track.id == id)
    }

    pub fn clip(&self, id: &str) -> Option<&Clip> {
        self.clips.iter().find(|clip| clip.id == id)
    }

    /// Whether what stands on a track stays as it is.
    pub fn is_locked(&self, track: &str) -> bool {
        self.track(track).is_some_and(|track| track.locked)
    }

    /// The first unlocked track of a kind, where a clip goes when no track is named.
    pub fn first_track(&self, kind: TrackKind) -> Option<&Track> {
        self.tracks.iter().find(|track| track.kind == kind && !track.locked)
    }

    /// The clip on `track` that plays at second `t`.
    pub fn clip_at(&self, track: &str, t: f64) -> Option<&Clip> {
        self.clips.iter().find(|clip| clip.track == track && clip.plays_at(t))
    }

    fn on_track(&self, track: &str) -> impl Iterator<Item = &Clip> {
        self.clips.iter().filter(move |clip| clip.track == track)
    }

    /// Where the last clip on a track ends.
    pub fn track_end(&self, track: &str) -> f64 {
        self.on_track(track).map(Clip::end).fold(0.0, f64::max)
    }

    /// Where on `track` a clip of `duration` can start at or after `at` without covering another.
    pub fn free_start(&self, track: &str, at: f64, duration: f64, but: Option<&str>) -> f64 {
        let mut others: Vec<&Clip> = self
            .on_track(track)
            .filter(|clip| Some(clip.id.as_ref()) != but)
            .collect();
        others.sort_by(|a, b| a.start.total_cmp(&b.start));
        let mut start = on_frame(at);
        for clip in others {
            if start + duration <= clip.start + NEAR {
                break;
            }
            if start < clip.end() - NEAR {
                start = on_frame(clip.end());
            }
        }
        start
    }

    fn with(&self, clip: Clip) -> Placed {
        let id = clip.id.clone();
        let mut next = self.clone();
        next.clips.push(clip);
        (next, id)
    }

    /// Places a source on `track` at `at`, where a drop found it room; none on a track that is
    /// locked or of another kind.
    pub fn drop_source(&self, source: &Source, track: &str, at: f64, ids: &mut ClipIds) -> Option<Placed> {
        let target = self.track(track)?;
        (target.kind == source.kind && !target.locked).then(|| self.with(source_clip(source, track, at, ids)))
    }

    /// Places a source on its kind's first track at `at`, or after what is there.
    pub fn add_source(&self, source: &Source, at: f64, ids: &mut ClipIds) -> Option<Placed> {
        let track = &self.first_track(source.kind)?.id;
        let start = self.free_start(track, at, placed_length(source), None);
        Some(self.with(source_clip(source, track, start, ids)))
    }

    /// Places a title on the first track of titles.
    pub fn add_title(&self, at: f64, text: &str, duration: f64, ids: &mut ClipIds) -> Option<Placed> {
        let track = &self.first_track(TrackKind::Title)?.id;
        let start = self.free_start(track, at, duration, None);
        Some(self.with(Clip {
            text: Some(text.to_owned().into()),
            ..Clip::new(ids.next(), track.clone(), start, duration)
        }))
    }

    /// Changes one clip, held to its source and to the frames.
    pub fn patch(&self, id: &str, change: impl FnOnce(&mut Clip)) -> Self {
        let mut next = self.clone();
        if let Some(clip) = next.clips.iter_mut().find(|clip| clip.id == id) {
            change(clip);
            clip.hold();
        }
        next
    }

    /// Cuts a clip in two; none where `at` is not inside it. The id is the new tail's.
    pub fn split(&self, id: &str, at: f64, ids: &mut ClipIds) -> Option<Placed> {
        let place = self.clips.iter().position(|clip| clip.id == id)?;
        let clip = &self.clips[place];
        let cut = on_frame(at);
        if cut <= clip.start + FRAME / 2.0 || cut >= clip.end() - FRAME / 2.0 {
            return None;
        }
        let head = cut - clip.start;
        let tail = Clip {
            id: ids.next(),
            start: cut,
            duration: on_frame(clip.duration - head),
            in_point: match clip.source {
                Some(_) => on_frame(clip.in_point + head),
                None => 0.0,
            },
            ..clip.clone()
        };
        let id = tail.id.clone();
        let mut next = self.clone();
        next.clips[place].duration = on_frame(head);
        next.clips.insert(place + 1, tail);
        Some((next, id))
    }

    /// Cuts every clip under `at` on an unlocked track, or those of `only` when it names any; none
    /// where nothing was cut.
    pub fn split_all(&self, at: f64, only: &[SharedString], ids: &mut ClipIds) -> Option<Self> {
        let mut next: Option<Self> = None;
        for clip in &self.clips {
            if (only.is_empty() || only.contains(&clip.id)) && !self.is_locked(&clip.track) {
                let cut = next.as_ref().unwrap_or(self).split(&clip.id, at, ids);
                next = cut.map(|(edit, _)| edit).or(next);
            }
        }
        next
    }

    /// Takes clips out; with `ripple`, what follows each on its track moves up by the gap it left.
    /// A clip on a locked track stays.
    pub fn delete(&self, ids: &[SharedString], ripple: bool) -> Self {
        let goes = |clip: &&Clip| ids.contains(&clip.id) && !self.is_locked(&clip.track);
        let mut gone: Vec<&Clip> = self.clips.iter().filter(goes).collect();
        let mut next = self.clone();
        next.clips.retain(|clip| !goes(&clip));
        if ripple {
            // the latest first, so each gap is measured on the track as it stood
            gone.sort_by(|a, b| b.start.total_cmp(&a.start));
            for gone in gone {
                for clip in &mut next.clips {
                    if clip.track == gone.track && clip.start >= gone.end() - NEAR {
                        clip.start = on_frame(clip.start - gone.duration);
                    }
                }
            }
        }
        next
    }

    /// Moves and trims clips as a timeline hands them over; one only moves onto an unlocked track of
    /// its own kind. None where no change names a clip.
    pub fn apply(&self, changes: &[ClipChange]) -> Option<Self> {
        let mut next: Option<Self> = None;
        for change in changes {
            let now = next.as_ref().unwrap_or(self);
            let Some(clip) = now.clip(&change.id) else { continue };
            let from = now.track(&clip.track).map(|track| track.kind);
            let track = change.track.clone().filter(|to| {
                let to = now.track(to);
                to.is_some_and(|to| Some(to.kind) == from && !to.locked)
            });
            next = Some(now.patch(&change.id, |clip| {
                clip.track = track.unwrap_or_else(|| clip.track.clone());
                clip.start = change.start.unwrap_or(clip.start);
                clip.duration = change.duration.unwrap_or(clip.duration);
                clip.in_point = change.in_point.unwrap_or(clip.in_point);
            }));
        }
        next
    }

    pub fn turn_track(&self, id: &str, change: TrackChange) -> Self {
        let mut next = self.clone();
        if let Some(track) = next.tracks.iter_mut().find(|track| track.id == id) {
            match change {
                TrackChange::Muted(on) => track.muted = on,
                TrackChange::Hidden(on) => track.hidden = on,
                TrackChange::Locked(on) => track.locked = on,
            }
        }
        next
    }

    /// The same under new ids, for a duplicated project.
    pub fn copy(&self, ids: &mut ClipIds) -> Self {
        let mut next = self.clone();
        for clip in &mut next.clips {
            clip.id = ids.next();
        }
        next
    }
}

/// How large an export is made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportSize {
    #[serde(rename = "720")]
    P720,
    #[default]
    #[serde(rename = "480")]
    P480,
    #[serde(rename = "360")]
    P360,
}

impl ExportSize {
    pub const ALL: [Self; 3] = [Self::P720, Self::P480, Self::P360];

    pub fn key(self) -> &'static str {
        match self {
            Self::P720 => "720",
            Self::P480 => "480",
            Self::P360 => "360",
        }
    }

    pub fn of(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|size| size.key() == key)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::P720 => "720p",
            Self::P480 => "480p",
            Self::P360 => "360p",
        }
    }

    pub fn pixels(self) -> (u32, u32) {
        match self {
            Self::P720 => (1280, 720),
            Self::P480 => (854, 480),
            Self::P360 => (640, 360),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Prefs {
    /// A clip dragged snaps to the others' edges and to the playhead.
    pub snap: bool,
    /// Plays from the start again at the end.
    #[serde(rename = "loop")]
    pub looping: bool,
    /// How long a new title runs, in seconds.
    pub title_length: f64,
    pub export_size: ExportSize,
    /// The preview is drawn at half its size.
    pub light_preview: bool,
    /// Delete closes the gap a clip leaves.
    pub ripple_by_default: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            snap: true,
            looping: false,
            title_length: 4.0,
            export_size: ExportSize::P480,
            light_preview: false,
            ripple_by_default: false,
        }
    }
}
