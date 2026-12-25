//! One frame of an edit, painted straight from the scenes: the preview and the export paint the
//! same.

use gpui::SharedString;
use image::RgbaImage;
use tidevann_shared::clips::canvas::{Canvas, Hand, color, white};

use crate::media::Source;
use crate::model::{Clip, Edit, TrackKind};

/// What a frame shows, so one that shows the same is not painted again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    /// The picture, at a second of its own source; black without.
    picture: Option<(&'static Source, f64)>,
    titles: Vec<SharedString>,
}

/// The clip whose picture shows at second `t`: the one there on the topmost shown track.
pub fn picture_at(edit: &Edit, t: f64) -> Option<&Clip> {
    let shown = |track: &&crate::model::Track| track.kind == TrackKind::Video && !track.hidden;
    let mut tracks = edit.tracks.iter().filter(shown);
    tracks.find_map(|track| edit.clip_at(&track.id, t))
}

/// The titles written over the picture at second `t`, on every shown track of them.
pub fn titles_at(edit: &Edit, t: f64) -> impl Iterator<Item = &Clip> {
    edit.clips.iter().filter(move |clip| {
        let track = edit.track(&clip.track);
        clip.plays_at(t) && track.is_some_and(|track| track.kind == TrackKind::Title && !track.hidden)
    })
}

/// What an edit shows at second `t`.
pub fn shown(edit: &Edit, t: f64) -> Shown {
    let picture = picture_at(edit, t).and_then(|clip| Some((clip.source()?, clip.in_point + t - clip.start)));
    let titles = titles_at(edit, t).filter_map(|clip| clip.text.clone());
    Shown {
        picture,
        titles: titles.filter(|text| !text.trim().is_empty()).collect(),
    }
}

impl Shown {
    pub fn paint(&self, size: (u32, u32)) -> RgbaImage {
        let mut canvas = match self.picture {
            Some((source, t)) => Canvas::over(source.paint(t, size)),
            None => Canvas::new(size.0, size.1),
        };
        for title in &self.titles {
            write_title(&mut canvas, title);
        }
        canvas.image()
    }
}

/// A title over the lower part of the picture, on a dark band, three lines at most.
fn write_title(c: &mut Canvas, text: &str) {
    let (w, h) = (c.w, c.h);
    let size = crate::model::round(h * 0.07);
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut lines = Hand::Sans.wrap(&words.join(" "), size, w * 0.8);
    lines.truncate(3);
    let tall = h * 0.09;
    let block = lines.len() as f64 * tall;
    let top = h * 0.78 - block;
    c.rect(0.0, top - h * 0.03, w, block + h * 0.06, color(0.0, 0.0, 0.0, 0.45));
    for (nth, line) in lines.iter().enumerate() {
        let at = (w * 0.08, top + (nth + 1) as f64 * tall - h * 0.02);
        c.text(at, line, Hand::Sans, size, white(1.0));
    }
}
