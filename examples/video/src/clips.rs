//! Each video's clip: the sizes it plays at, its captions, and its pictures, painted from its scene
//! away from the window's own thread.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{App, Context, ImageSource, RenderImage, Task, Window};
use serde::{Deserialize, Serialize};
use tidevann_shared::clips;

use crate::app::VideoSite;
use crate::catalog::Video;

/// How many pictures a second a clip has.
pub const FPS: f64 = 24.0;

/// One size a clip plays at, and the bitrate a stream of it would have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Rendition {
    #[serde(rename = "720")]
    P720,
    #[serde(rename = "480")]
    P480,
    #[serde(rename = "360")]
    P360,
    #[serde(rename = "240")]
    P240,
}

impl Rendition {
    /// Best first.
    pub const ALL: [Self; 4] = [Self::P720, Self::P480, Self::P360, Self::P240];

    pub fn key(self) -> &'static str {
        match self {
            Self::P720 => "720",
            Self::P480 => "480",
            Self::P360 => "360",
            Self::P240 => "240",
        }
    }

    pub fn of_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.key() == key)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::P720 => "720p",
            Self::P480 => "480p",
            Self::P360 => "360p",
            Self::P240 => "240p",
        }
    }

    pub fn size(self) -> (u32, u32) {
        match self {
            Self::P720 => (1280, 720),
            Self::P480 => (854, 480),
            Self::P360 => (640, 360),
            Self::P240 => (426, 240),
        }
    }

    /// Bits a second.
    pub fn bitrate(self) -> u32 {
        match self {
            Self::P720 => 1_600_000,
            Self::P480 => 850_000,
            Self::P360 => 450_000,
            Self::P240 => 220_000,
        }
    }

    /// Its place among the sizes and how many there are, from the lowest, as a stream counts them.
    pub fn level(self) -> (usize, usize) {
        let under = Self::ALL.iter().filter(|one| one.bitrate() < self.bitrate()).count();
        (under, Self::ALL.len())
    }

    /// How large the clip of `video` is, in bytes.
    pub fn bytes(self, video: &Video) -> u64 {
        (f64::from(self.bitrate()) * video.duration / 8.0).round() as u64
    }
}

/// What the link carries, in bits a second: it wanders slowly about 24 Mbps.
pub fn bandwidth_at(seconds: f64) -> f64 {
    (24e6 + 4e6 * (seconds / 9.0).sin() + 1.5e6 * (seconds / 2.3).sin()).round()
}

/// Words said over the picture, from one second to another.
#[derive(Debug, PartialEq)]
pub struct Cue {
    pub from: f64,
    pub to: f64,
    pub words: &'static str,
}

/// The video's captions, spread evenly after the seconds of its title card.
pub fn cues_of(video: &Video) -> impl Iterator<Item = Cue> {
    const START: f64 = 3.0;
    let each = (video.duration - START - 1.0) / video.captions.len() as f64;
    video.captions.iter().enumerate().map(move |(nth, words)| Cue {
        from: START + nth as f64 * each,
        to: START + (nth + 1) as f64 * each - 0.4,
        words,
    })
}

/// What is said at a second.
pub fn cue_at(video: &Video, second: f64) -> Option<&'static str> {
    let said = cues_of(video).find(|cue| (cue.from..cue.to).contains(&second));
    said.map(|cue| cue.words)
}

/// One picture of a clip: whose, how large and the how manieth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub video: &'static str,
    pub rendition: Rendition,
    pub nth: u64,
}

impl Frame {
    pub fn at(video: &Video, rendition: Rendition, second: f64) -> Self {
        Self {
            video: video.id,
            rendition,
            nth: (second * FPS) as u64,
        }
    }
}

/// The moving picture of what plays: one painted at a time, and only the last kept.
#[derive(Default)]
pub struct Screen {
    shown: Option<(Frame, Arc<RenderImage>)>,
    asked: Option<Frame>,
    painting: Option<Task<()>>,
    /// How many pictures were due, and how many of them came up while another was still painted.
    pub due: u32,
    pub dropped: u32,
}

impl Screen {
    /// The latest picture there is of `video`.
    pub fn picture(&self, video: &Video) -> Option<Arc<RenderImage>> {
        let (of, picture) = self.shown.as_ref()?;
        (of.video == video.id).then(|| picture.clone())
    }

    /// Asks for a picture, which is painted beside the window and shown once it is there.
    pub fn ask(&mut self, video: &'static Video, frame: Frame, window: &mut Window, cx: &mut Context<VideoSite>) {
        let waits = self.painting.is_some();
        if self.asked.replace(frame) != Some(frame) {
            self.due += 1;
            self.dropped += u32::from(waits);
        }
        if waits || self.shown.as_ref().is_some_and(|(of, _)| *of == frame) {
            return;
        }
        let (scene, second) = (video.scene(), frame.nth as f64 / FPS);
        let size = frame.rendition.size();
        let painted = cx
            .background_executor()
            .spawn(async move { clips::frame(&scene, second, size, true) });
        self.painting = Some(cx.spawn_in(window, async move |app, cx| {
            let picture = painted.await;
            app.update_in(cx, |app, window, cx| {
                let screen = &mut app.screen;
                screen.painting = None;
                if let Some((_, old)) = screen.shown.replace((frame, picture)) {
                    cx.drop_image(old, Some(window));
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Counts anew, as another video starts.
    pub fn count_anew(&mut self) {
        (self.due, self.dropped) = (0, 0);
    }
}

/// How large a video's still is painted, and how far into the video it is taken.
const STILL: (u32, u32) = (480, 270);
const STILL_AT: f64 = 0.35;

/// The videos' stills, each painted once it shows and then kept: at most one for each video there
/// is, half a megabyte apiece.
#[derive(Clone, Default)]
pub struct Stills(Rc<RefCell<HashMap<&'static str, Option<Arc<RenderImage>>>>>);

impl Stills {
    pub fn of(&self, video: &'static Video) -> ImageSource {
        let stills = self.0.clone();
        let still = move |window: &mut Window, cx: &mut App| {
            if let Some(still) = stills.borrow().get(video.id) {
                return still.clone().map(Ok);
            }
            stills.borrow_mut().insert(video.id, None);
            let scene = video.scene();
            let painted = cx
                .background_executor()
                .spawn(async move { clips::frame(&scene, scene.duration * STILL_AT, STILL, false) });
            let stills = stills.clone();
            window
                .spawn(cx, async move |cx| {
                    let still = painted.await;
                    stills.borrow_mut().insert(video.id, Some(still));
                    cx.update(|window, _| window.refresh()).ok();
                })
                .detach();
            None
        };
        still.into()
    }

    /// How many are kept, and the bytes they take.
    pub fn kept(&self) -> (usize, u64) {
        let count = self.0.borrow().values().flatten().count();
        (count, count as u64 * u64::from(STILL.0 * STILL.1 * 4))
    }

    /// Lets every still go; one that shows is painted again.
    pub fn clear(&self, window: &mut Window, cx: &mut App) {
        for still in self.0.borrow_mut().drain().filter_map(|(_, still)| still) {
            cx.drop_image(still, Some(window));
        }
    }
}
