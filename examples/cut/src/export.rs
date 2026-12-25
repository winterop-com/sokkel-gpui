//! The export: every frame of the edit painted as the preview paints it and packed as a JPEG, and
//! the mixed sound beside them, in a QuickTime movie.

use std::sync::Arc;

use gpui::SharedString;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageResult};
use tidevann_shared::clips::SOUND_RATE;

use crate::model::{Edit, ExportSize, FPS, round};
use crate::movie::Movie;
use crate::render::shown;
use crate::sound::mixdown;

/// How good the pictures are, of 100.
const QUALITY: u8 = 88;

/// How many frames are painted between two words of how far it has come.
const TOLD: usize = 10;

/// The share of the work the frames are; the sound and the file are the rest.
const FRAMES: f64 = 0.9;

/// How far an export has come: the share done, from 0 to 1, and the frames painted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Progress {
    pub share: f64,
    pub frames: usize,
}

/// An export under way, handed from one stretch of work to the next.
pub struct Exporter {
    edit: Arc<Edit>,
    size: (u32, u32),
    pub total: usize,
    pictures: Vec<Vec<u8>>,
}

/// What is told once the frame `nth` of `total` is painted, where anything is.
pub fn told_at(nth: usize, total: usize) -> Option<Progress> {
    nth.is_multiple_of(TOLD).then_some(Progress {
        share: nth as f64 / total as f64 * FRAMES,
        frames: nth,
    })
}

/// How many frames an edit is; one at least.
pub fn frames_of(edit: &Edit) -> usize {
    round(edit.length() * FPS).max(1.0) as usize
}

impl Exporter {
    pub fn new(edit: Arc<Edit>, size: ExportSize) -> Self {
        Self {
            total: frames_of(&edit),
            edit,
            size: size.pixels(),
            pictures: Vec::new(),
        }
    }

    pub fn painted(&self) -> bool {
        self.pictures.len() >= self.total
    }

    /// Paints until there is something to tell, and tells it.
    pub fn paint_on(&mut self) -> ImageResult<Progress> {
        while !self.painted() {
            let nth = self.pictures.len();
            self.pictures.push(self.frame(nth)?);
            if let Some(told) = told_at(nth, self.total) {
                return Ok(told);
            }
        }
        Ok(Progress {
            share: 0.93,
            frames: self.total,
        })
    }

    fn frame(&self, nth: usize) -> ImageResult<Vec<u8>> {
        let picture = shown(&self.edit, nth as f64 / FPS).paint(self.size);
        let mut packed = Vec::new();
        let picture = DynamicImage::ImageRgba8(picture).into_rgb8();
        JpegEncoder::new_with_quality(&mut packed, QUALITY).encode_image(&picture)?;
        Ok(packed)
    }

    /// Mixes the sound and writes the file; none for one too large.
    pub fn finish(self) -> Option<Vec<u8>> {
        let movie = Movie {
            size: self.size,
            fps: FPS as u32,
            pictures: self.pictures,
            rate: SOUND_RATE,
            sound: mixdown(&self.edit),
        };
        movie.write()
    }
}

/// A file's name from a title: its letters and digits in lowercase, one dash for the rest between.
pub fn file_name(title: &str) -> String {
    let lower = title.to_lowercase();
    let words = lower.split(|letter: char| !letter.is_alphanumeric());
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    let name = if words.is_empty() {
        "edit".to_owned()
    } else {
        words.join("-")
    };
    format!("{name}.mov")
}

/// The file's name as it was typed, with its ending.
pub fn named(typed: &str) -> SharedString {
    let typed = typed.trim();
    match typed.ends_with(".mov") {
        true => typed.to_owned().into(),
        false => format!("{typed}.mov").into(),
    }
}

/// Why it cannot start, where it cannot.
pub fn why_not(edit: &Edit, file: &str) -> Option<&'static str> {
    match () {
        () if edit.clips.is_empty() => Some(NOTHING),
        () if file.trim().is_empty() => Some("The file needs a name."),
        () => None,
    }
}

pub const NOTHING: &str = "The edit has nothing in it to export.";

/// What it is doing, under the bar.
pub fn stage(at: Progress, total: usize) -> String {
    if at.share >= FRAMES && at.frames >= total {
        "Mixing the sound and writing the file".to_owned()
    } else {
        format!("Frame {} of {total}", at.frames)
    }
}

/// What was made: the frames, the file's bytes and how many seconds it took.
pub fn done(frames: usize, size: ExportSize, bytes: usize, seconds: f64) -> String {
    let megabytes = bytes as f64 / 1_000_000.0;
    format!(
        "{frames} frames at {}, {megabytes:.1} MB, in {seconds:.1} s.",
        size.label()
    )
}
