//! The chapters of a book, a podcast or a long work, in order.

use std::rc::Rc;

use gpui::{App, ElementId, ScrollHandle, SharedString, Window, prelude::*};
use sokkel_gpui::seconds::format_length;

use crate::chapters::{chapter_index, chapter_span};
use crate::track_list::{Track, TrackList, TrackProgress};

/// A chapter, with its title and its start in seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaChapter {
    pub title: SharedString,
    pub start: f64,
}

impl MediaChapter {
    pub fn new(title: impl Into<SharedString>, start: f64) -> Self {
        Self {
            title: title.into(),
            start,
        }
    }
}

/// The start of each chapter in seconds, for [`MediaBar::chapters`](crate::MediaBar::chapters).
pub fn chapter_starts(chapters: &[MediaChapter]) -> Vec<f64> {
    chapters.iter().map(|chapter| chapter.start).collect()
}

type Seek = Rc<dyn Fn(&f64, &mut Window, &mut App)>;

/// The chapters in order. Each row has the number of the chapter, its title above its start time,
/// and its length. The last chapter continues to the end. The current chapter has the same mark as
/// the current row in a [`TrackList`].
#[derive(IntoElement)]
pub struct ChapterList {
    id: ElementId,
    chapters: Rc<[MediaChapter]>,
    duration: f64,
    position: Option<f64>,
    playing: bool,
    progress: Option<TrackProgress>,
    plain: bool,
    scroll: Option<ScrollHandle>,
    seek: Option<Seek>,
}

impl ChapterList {
    /// A list of chapters. `duration` is the length of the full work in seconds.
    pub fn new(id: impl Into<ElementId>, chapters: impl Into<Rc<[MediaChapter]>>, duration: f64) -> Self {
        Self {
            id: id.into(),
            chapters: chapters.into(),
            duration,
            position: None,
            playing: false,
            progress: None,
            plain: false,
            scroll: None,
            seek: None,
        }
    }

    /// The number of seconds from the start of the full work.
    pub fn position(mut self, seconds: impl Into<Option<f64>>) -> Self {
        self.position = seconds.into();
        self
    }

    pub fn playing(mut self, playing: bool) -> Self {
        self.playing = playing;
        self
    }

    /// Shows how much of the current chapter has played.
    pub fn progress(mut self, progress: TrackProgress) -> Self {
        self.progress = Some(progress);
        self
    }

    /// Draws the list on the background around it, and not on its own surface.
    pub fn plain(mut self) -> Self {
        self.plain = true;
        self
    }

    /// Scrolls the current chapter into view when it changes, in the area of `scroll`.
    pub fn follow(mut self, scroll: &ScrollHandle) -> Self {
        self.scroll = Some(scroll.clone());
        self
    }

    /// Called with the start of a chapter on a press on it.
    pub fn on_seek(mut self, seek: impl Fn(&f64, &mut Window, &mut App) + 'static) -> Self {
        self.seek = Some(Rc::new(seek));
        self
    }
}

impl RenderOnce for ChapterList {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let starts = chapter_starts(&self.chapters);
        let now = self
            .position
            .and_then(|at| Some((chapter_index(&starts, at)?, at)))
            .map(|(nth, at)| (nth, at - starts[nth]));
        let tracks: Vec<Track> = self
            .chapters
            .iter()
            .enumerate()
            .map(|(nth, chapter)| {
                let (start, end) = chapter_span(&starts, nth, self.duration);
                Track::new(nth.to_string(), chapter.title.clone(), end - start)
                    .number(nth + 1)
                    .subtitle(format_length(chapter.start))
            })
            .collect();
        let list = TrackList::new(self.id, tracks)
            .timed()
            .current(now.map(|(nth, _)| SharedString::from(nth.to_string())))
            .playing(self.playing);
        let list = match (self.progress, now) {
            (Some(progress), Some((_, into))) => list.progress(progress, into),
            _ => list,
        };
        let list = match self.scroll {
            Some(scroll) => list.follow(&scroll),
            None => list,
        };
        let list = if self.plain { list.plain() } else { list };
        match self.seek {
            Some(seek) => list.on_play(move |id, window, cx| {
                let start = id.parse::<usize>().ok().and_then(|nth| starts.get(nth));
                if let Some(start) = start {
                    seek(start, window, cx)
                }
            }),
            None => list,
        }
    }
}
