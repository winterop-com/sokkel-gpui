//! The video that plays: where it is, what the viewer asks of it, and what it leaves in the history.
//! The playhead goes by what is heard of its sound.

use std::time::Duration;

use gpui::{Context, SharedString, Task};
use sokkel_gpui::{CaptionChoice, now};
use sokkel_gpui_media::VideoChange;
use sokkel_gpui_sound::SoundEvent;
use tidevann_shared::say_silent;

use crate::app::VideoSite;
use crate::catalog::{Video, video_by_id};
use crate::clips::{FPS, Rendition};
use crate::next;

/// How often the viewer's place is kept while it plays, in seconds of the video.
const KEEP_EVERY: f64 = 4.0;

/// One video open on its page.
pub struct Playing {
    pub video: &'static Video,
    /// The playlist it plays in.
    pub list: Option<String>,
    /// The address it was opened by, whose change opens it anew.
    pub address: Vec<String>,
    pub on: bool,
    pub started: bool,
    pub ended: bool,
    pub position: f64,
    /// Its sound is yet to be put at the position.
    placed: bool,
    pub rate: f64,
    pub fullscreen: bool,
    /// Its view was counted.
    counted: bool,
    kept_at: f64,
    clock: Option<Task<()>>,
}

impl VideoSite {
    /// Opens the video the address names, or lets go of the one that was open.
    pub fn open_video(&mut self) {
        let path = &self.frame.path;
        if self.playing.as_ref().is_some_and(|playing| playing.address == *path) {
            return;
        }
        self.playing = None;
        self.output.clear();
        let mut parts = path.iter().map(String::as_str);
        let (Some("watch"), Some(id)) = (parts.next(), parts.next()) else {
            return;
        };
        let Some(video) = video_by_id(id) else { return };
        let (list, at) = match (parts.next(), parts.next()) {
            (Some("list"), list) => (list.map(str::to_owned), None),
            (Some("at"), at) => (None, at.and_then(|at| at.parse::<f64>().ok())),
            _ => (None, None),
        };
        let left = self
            .keeps
            .seen(video)
            .filter(|row| !row.finished)
            .map(|row| row.position);
        let left = left.filter(|at| (3.0..video.duration - 3.0).contains(at) && *at > 3.0);
        let position = at.or(left).unwrap_or(0.0).clamp(0.0, video.duration);
        self.playing = Some(Playing {
            video,
            list,
            address: path.clone(),
            on: true,
            started: true,
            ended: false,
            position,
            placed: true,
            rate: self.prefs.rate,
            fullscreen: false,
            counted: false,
            kept_at: -KEEP_EVERY,
            clock: None,
        });
        self.screen.count_anew();
    }

    /// Counts the view of what plays, and has it heard and move on, as it is drawn.
    pub fn keep_playing(&mut self, cx: &mut Context<Self>) {
        let Some(playing) = self.playing.as_mut().filter(|playing| playing.on) else {
            return;
        };
        if self.prefs.history && !std::mem::replace(&mut playing.counted, true) {
            let video = playing.video;
            self.keeps.watch(video, now(cx), |row| {
                row.times += 1;
                row.finished = false;
            });
        }
        let (video, starts) = (playing.video, playing.clock.is_none());
        if starts {
            // the one after it is made ahead
            for video in self.next_video().into_iter().chain([video]) {
                self.sounds.want(video, cx);
            }
        }
        self.sound_on();
        let Some(playing) = self.playing.as_mut().filter(|_| starts) else {
            return;
        };
        playing.clock = Some(cx.spawn(async move |app, cx| {
            loop {
                let Ok(wait) = app.read_with(cx, |app, _| app.next_picture()) else {
                    break;
                };
                cx.background_executor().timer(wait).await;
                let plays = app.update(cx, |app, cx| {
                    app.play_on(cx);
                    cx.notify();
                });
                if plays.is_err() {
                    break;
                }
            }
        }));
    }

    /// Has the output play what plays here, as loud and as fast. It waits at its place until its
    /// sound is made.
    fn sound_on(&mut self) {
        let Some(playing) = &mut self.playing else { return };
        self.output.set_volume(self.volume);
        self.output.set_muted(self.muted);
        self.output.set_speed(playing.rate);
        if playing.placed {
            match self.sounds.of(playing.video) {
                Some(sound) => self.output.cue(sound, playing.position),
                None => self.output.clear(),
            }
            playing.placed = !self.output.is_loaded();
        }
        self.output.set_playing(playing.on);
    }

    /// How long until the picture after the one shown is due, by the sound: each is shown once.
    fn next_picture(&self) -> Duration {
        let playing = self.playing.as_ref().filter(|playing| !playing.placed);
        let wait = playing.map_or(1.0 / FPS, |playing| {
            let next = ((playing.position * FPS).floor() + 1.0) / FPS;
            (next - playing.position) / playing.rate.max(0.25)
        });
        // a little after, for what the sound's own clock is off by
        Duration::from_secs_f64(wait + 0.001)
    }

    /// Goes on to what is heard now.
    fn play_on(&mut self, cx: &mut Context<Self>) {
        let told = self.output.tick();
        if told.contains(&SoundEvent::NoOutput) {
            say_silent(cx);
        }
        let Some(playing) = &mut self.playing else { return };
        if playing.placed {
            self.sounds.want(playing.video, cx);
            return;
        }
        playing.position = self.output.position();
        let (video, position) = (playing.video, playing.position);
        if told.contains(&SoundEvent::Ended) {
            playing.position = video.duration;
            (playing.on, playing.ended) = (false, true);
            playing.clock = None;
            self.output.set_playing(false);
            if self.prefs.history {
                self.keeps.watch(video, now(cx), |row| {
                    (row.position, row.finished) = (0.0, true);
                });
            }
        } else if self.prefs.history && (position - playing.kept_at).abs() >= KEEP_EVERY {
            playing.kept_at = position;
            self.keeps.watch(video, now(cx), |row| {
                (row.position, row.finished) = (position, false);
            });
        }
    }

    /// Plays or pauses; from its end it plays from the start.
    pub fn play(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(playing) = &mut self.playing else { return };
        if playing.on == on {
            return;
        }
        playing.on = on;
        if on {
            playing.ended = false;
            if playing.position >= playing.video.duration {
                (playing.position, playing.placed) = (0.0, true);
            }
            return;
        }
        self.output.set_playing(false);
        playing.clock = None;
        let (video, position) = (playing.video, playing.position);
        if self.prefs.history && position > 0.0 && position < video.duration - 0.5 {
            self.keeps.watch(video, now(cx), |row| row.position = position);
        }
    }

    pub fn toggle_play(&mut self, cx: &mut Context<Self>) {
        let on = self.playing.as_ref().is_some_and(|playing| playing.on);
        self.play(!on, cx);
    }

    pub fn seek(&mut self, to: f64) {
        if let Some(playing) = &mut self.playing {
            playing.position = to.clamp(0.0, playing.video.duration);
            playing.placed = true;
        }
    }

    pub fn seek_by(&mut self, seconds: f64) {
        let at = self.playing.as_ref().map(|playing| playing.position);
        if let Some(at) = at {
            self.seek(at + seconds);
        }
    }

    /// The video after the one that plays.
    pub fn next_video(&self) -> Option<&'static Video> {
        let playing = self.playing.as_ref()?;
        let list = playing.list.as_ref().and_then(|id| self.keeps.playlists.get(id));
        next::after(playing.video, list)
    }

    /// Goes to the next video, in the playlist where one plays.
    pub fn play_next(&mut self) {
        let list = self.playing.as_ref().and_then(|playing| {
            let id = playing.list.as_ref()?;
            self.keeps.playlists.get(id).map(|list| list.id.clone())
        });
        if let Some(next) = self.next_video() {
            self.watch(next, list.as_deref());
        }
    }

    /// Opens a video's page, inside a playlist where one is given.
    pub fn watch(&mut self, video: &Video, list: Option<&str>) {
        let list = list.map_or(String::new(), |list| format!("/list/{list}"));
        tidevann_shared::Demo::go(self, &format!("watch/{}{list}", video.id));
    }

    /// What the viewer asked the player for.
    pub fn answer(&mut self, change: &VideoChange, cx: &mut Context<Self>) {
        match change {
            VideoChange::Playing(on) => self.play(*on, cx),
            VideoChange::Seek(to) => self.seek(*to),
            VideoChange::Volume(volume) => {
                self.volume = *volume;
                self.muted = false;
            }
            VideoChange::Muted(muted) => self.muted = *muted,
            VideoChange::Rate(rate) => {
                self.prefs.rate = *rate;
                if let Some(playing) = &mut self.playing {
                    playing.rate = *rate;
                }
            }
            VideoChange::Quality(quality) => self.choose_quality(quality),
            VideoChange::Captions(choice) => self.prefs.captions.on = *choice != CaptionChoice::Off,
            VideoChange::CaptionStyle(style) => self.prefs.captions.restyle(*style),
            VideoChange::Fullscreen(open) => {
                if let Some(playing) = &mut self.playing {
                    playing.fullscreen = *open;
                }
            }
            VideoChange::Next => self.play_next(),
            // its films have one sound track, and the player shows no steps
            VideoChange::SoundTrack(_) | VideoChange::Previous | VideoChange::Retry => {}
        }
    }

    /// Takes a size by its key; any other word is Auto.
    pub fn choose_quality(&mut self, key: &SharedString) {
        self.prefs.quality = Rendition::of_key(key);
    }
}
