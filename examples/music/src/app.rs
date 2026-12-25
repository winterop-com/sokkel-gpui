//! The player's state: the library, what plays, what each page has open, and the playhead, which
//! goes by what is heard.

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Context, Entity, SharedString, Task, Window};
use sokkel_gpui::{InputState, now};
use sokkel_gpui_media::{ParsedLyrics, parse_lyrics};
use sokkel_gpui_sound::{SoundEvent, SoundPlayer, play_aloud};
use tidevann_shared::{Demo, Frame, say_silent};

use crate::catalog::{Song, Station, album_by_id, songs_of_album};
use crate::data::{Library, MadeStation, PER_SONG, Settings, Source};
use crate::dialogs::Asked;
use crate::lyrics::lyrics_of;
use crate::pages::artists::ArtistOrder;
use crate::pages::tracks::TrackOrder;
use crate::player::{Placed, Player, Start};
use crate::sounds::Sounds;
use crate::synth::Seeded;

pub type Hand = tidevann_shared::Hand<Music>;

/// How often the playhead moves: with the picture of the sound or the words before the listener on
/// every frame, else as often as the eye follows the bar.
const FRAME: Duration = Duration::from_millis(16);
const BEAT: Duration = Duration::from_millis(100);

/// The tallest the bar is one line, in pixels.
const ONE_LINE: f64 = 96.0;

/// How many addresses the way back holds.
const VISITED: usize = 100;

/// The words typed into the pages' filters and the rail's.
pub struct Filters {
    pub albums: Entity<InputState>,
    pub artists: Entity<InputState>,
    pub tracks: Entity<InputState>,
    pub tree: Entity<InputState>,
}

/// The words of the song read last, if it has any.
type Words = (SharedString, Option<Rc<ParsedLyrics>>);

pub struct Music {
    pub frame: Frame,
    pub library: Library,
    pub player: Player,
    pub sounds: Sounds,
    /// What is heard.
    pub output: SoundPlayer,
    pub filters: Filters,
    pub artist_order: ArtistOrder,
    pub track_order: TrackOrder,
    /// The tab the queue's panel shows.
    pub panel_tab: SharedString,
    pub fullscreen: bool,
    pub asked: Option<Asked>,
    /// A song's row is being dragged.
    pub carrying: bool,
    /// What the window's title says.
    pub titled: SharedString,
    /// The addresses gone through before this one.
    visited: Vec<String>,
    words: Option<Words>,
    draws: Seeded,
    beating: Option<Task<()>>,
    coming: Option<Task<()>>,
}

impl Demo for Music {
    const NAME: &'static str = "music";
    const THEMES: &'static [&'static str] = &["tidevann", "paper", "contrast", "ocean", "vinyl", "neon"];
    type Kept = Library;

    fn opened(cx: &mut App) {
        play_aloud(cx);
    }

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // where the song stood as the window went, before the store reads it
        cx.on_release(|app, cx| app.player.keep(&mut app.library, now(cx)))
            .detach();
        let library = Library::default();
        let mut app = Self {
            frame: Frame::new("playback", window, cx),
            player: Player::new(&library, library.settings.resume),
            library,
            sounds: Sounds::default(),
            output: SoundPlayer::new(cx),
            filters: Filters {
                albums: Frame::input(window, cx),
                artists: Frame::input(window, cx),
                tracks: Frame::input(window, cx),
                tree: Frame::input(window, cx),
            },
            artist_order: ArtistOrder::default(),
            track_order: TrackOrder::default(),
            panel_tab: "queue".into(),
            fullscreen: false,
            asked: None,
            carrying: false,
            titled: SharedString::default(),
            visited: Vec::new(),
            words: None,
            draws: Seeded::new(now(cx) as u32),
            beating: None,
            coming: None,
        };
        app.follow(cx);
        app.download_on(cx);
        app
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn kept(&self) -> Library {
        self.library.clone()
    }

    fn restore(&mut self, kept: Library, _: &mut Window, cx: &mut Context<Self>) {
        self.library = kept;
        self.player = Player::new(&self.library, self.library.settings.resume);
        self.follow(cx);
        self.download_on(cx);
    }

    fn go(&mut self, path: &str) {
        let was = self.frame.path.join("/");
        self.frame.go(path);
        if self.frame.path.join("/") != was {
            self.visited.push(was);
            let over = self.visited.len().saturating_sub(VISITED);
            self.visited.drain(..over);
        }
    }

    fn reset_section(&mut self, section: &str, _: &mut Context<Self>) {
        let (fresh, now) = (Settings::default(), &mut self.library.settings);
        match section {
            "playback" => {
                *now = Settings {
                    crossfade: fresh.crossfade,
                    rate: fresh.rate,
                    volume: fresh.volume,
                    muted: fresh.muted,
                    resume: fresh.resume,
                    ..now.clone()
                }
            }
            "bar" => {
                *now = Settings {
                    layout: fresh.layout,
                    bar_size: fresh.bar_size,
                    bar_visualizer: fresh.bar_visualizer,
                    ..now.clone()
                }
            }
            "visualizer" => {
                *now = Settings {
                    look: fresh.look,
                    ramp: fresh.ramp,
                    effect: fresh.effect,
                    delay: fresh.delay,
                    lyrics: fresh.lyrics,
                    ..now.clone()
                }
            }
            _ => {}
        }
    }
}

impl Music {
    /// Back to the page before this one, or to the albums where there is none.
    pub fn back(&mut self) {
        let to = self.visited.pop().unwrap_or_default();
        self.frame.go(&to);
    }

    /// Has the player do something, then goes on with what it plays.
    pub fn play(&mut self, cx: &mut Context<Self>, act: impl FnOnce(&mut Player, &mut Library, i64)) {
        act(&mut self.player, &mut self.library, now(cx));
        self.follow(cx);
    }

    /// Plays songs of a list, a page or an album, which it all came from.
    pub fn play_songs(&mut self, songs: &[SharedString], source: Source, start: Start, cx: &mut Context<Self>) {
        let random = || self.draws.next_f64();
        self.player
            .play_songs(&mut self.library, songs, source, start, now(cx), random);
        self.follow(cx);
    }

    pub fn play_album(&mut self, album: &str, start: Start, cx: &mut Context<Self>) {
        let Some(of) = album_by_id(album) else { return };
        let songs: Vec<_> = songs_of_album(album).iter().map(|song| song.id.clone()).collect();
        let source = Source::new(&of.title, format!("albums/{album}"));
        self.play_songs(&songs, source, start, cx);
    }

    pub fn play_station(&mut self, station: &Station, cx: &mut Context<Self>) {
        self.play(cx, |player, library, now| player.play_station(library, station, now));
    }

    /// Starts a station from a song, an album or an artist, and plays it.
    pub fn start_radio(&mut self, kind: crate::catalog::StationKind, of: &str, cx: &mut Context<Self>) {
        if let Some(station) = self.library.start_station(kind, of, now(cx)) {
            self.play_station(&station, cx);
        }
    }

    pub fn set_playing(&mut self, on: bool, cx: &mut Context<Self>) {
        self.play(cx, |player, library, now| player.set_playing(library, on, now));
    }

    pub fn shuffle(&mut self, on: bool, cx: &mut Context<Self>) {
        let random = || self.draws.next_f64();
        self.player.shuffle(&mut self.library, on, now(cx), random);
        self.follow(cx);
    }

    /// The song playing or paused.
    pub fn song(&self) -> Option<Song> {
        self.player.song(&self.library)
    }

    pub fn made(&self) -> &[MadeStation] {
        &self.library.stations
    }

    /// The words of a song, read once.
    pub fn words_of(&mut self, song: &Song) -> Option<Rc<ParsedLyrics>> {
        if self.words.as_ref().is_none_or(|(id, _)| *id != song.id) {
            let words = lyrics_of(song, self.made()).map(|text| Rc::new(parse_lyrics(&text)));
            self.words = Some((song.id.clone(), words));
        }
        self.words.as_ref()?.1.clone()
    }

    /// Whether the bar stands on its one line.
    pub fn one_line(&self) -> bool {
        self.library.settings.bar_size.is_none_or(|size| size <= ONE_LINE)
    }

    /// Whether a picture of the sound is before the listener.
    fn sound_shown(&self) -> bool {
        self.fullscreen || (self.library.settings.bar_visualizer && !self.one_line())
    }

    /// Has the sound of what plays and of the song after it made and heard, and the playhead run
    /// while something plays.
    pub fn follow(&mut self, cx: &mut Context<Self>) {
        let ahead = self.player.playing.then(|| self.player.next_song(&self.library));
        for song in ahead.flatten().iter().chain(&self.song()) {
            self.sounds.want(song, cx);
        }
        self.sound_on();
        if self.player.playing && self.beating.is_none() {
            self.beating = Some(Self::beat(cx));
        }
    }

    /// Has the output play what the player does, as loud and as fast. A song waits at its place
    /// until its sound is made.
    fn sound_on(&mut self) {
        let settings = &self.library.settings;
        self.output.set_volume(settings.volume as f32);
        self.output.set_muted(settings.muted);
        self.output.set_speed(settings.rate);
        if let Some(placed) = self.player.placed {
            let song = self.player.queue.item().map(|entry| entry.song.clone());
            match (song.and_then(|song| self.sounds.of(&song)), placed) {
                (Some(sound), Placed::There) => self.output.cue(sound, self.player.position),
                (Some(sound), Placed::Fading(over)) => self.output.fade_to(sound, over),
                (None, _) => self.output.clear(),
            }
            self.player.placed.take_if(|_| self.output.is_loaded());
        }
        self.output.set_playing(self.player.playing);
    }

    fn beat(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |app, cx| {
            let clock = cx.background_executor().clone();
            let mut last = clock.now();
            loop {
                let Ok(wait) = app.read_with(cx, |app, _| if app.sound_shown() { FRAME } else { BEAT }) else {
                    return;
                };
                clock.timer(wait).await;
                let elapsed = clock.now() - last;
                last += elapsed;
                let moves = app.update(cx, |app, cx| {
                    cx.notify();
                    let moves = app.play_on(elapsed, cx);
                    if !moves {
                        app.beating = None;
                    }
                    moves
                });
                if !moves.unwrap_or(false) {
                    return;
                }
            }
        })
    }

    /// Goes on to what is heard now, `elapsed` after the last time. Says whether anything still moves.
    fn play_on(&mut self, elapsed: Duration, cx: &mut Context<Self>) -> bool {
        let told = self.output.tick();
        if told.contains(&SoundEvent::NoOutput) {
            say_silent(cx);
        }
        // until its sound is made a song stands
        if self.player.placed.is_none() {
            // a song that is not made yet has nothing to come up with
            let crossfade = Some(self.library.settings.crossfade).filter(|over| {
                let next = (*over > 0.0).then(|| self.player.next_song(&self.library));
                next.flatten().is_some_and(|next| self.sounds.of(&next.id).is_some())
            });
            let (at, ended) = (self.output.position(), told.contains(&SoundEvent::Ended));
            self.player
                .played_to(&mut self.library, at, ended, crossfade.unwrap_or(0.0), now(cx));
        }
        if self.player.placed.is_some() {
            self.follow(cx);
        } else {
            self.sound_on();
        }
        let playing = self.player.playing;
        if !self.sound_shown() {
            return playing;
        }
        let delay = Duration::from_secs_f64(self.library.settings.delay.max(0.0) / 1000.0);
        let heard = if playing { self.output.heard(delay) } else { Vec::new() };
        let rate = self.output.heard_rate();
        self.sounds.meter.hear(&heard, rate, elapsed) || playing
    }

    /// Lets the downloads come in, a song at a time.
    pub fn download_on(&mut self, cx: &mut Context<Self>) {
        if self.coming.is_some() || self.library.coming_in() == 0 {
            return;
        }
        self.coming = Some(cx.spawn(async move |app, cx| {
            loop {
                cx.background_executor().timer(PER_SONG).await;
                let more = app.update(cx, |app, cx| {
                    app.library.download_on(now(cx));
                    cx.notify();
                    let more = app.library.coming_in() > 0;
                    if !more {
                        app.coming = None;
                    }
                    more
                });
                if !more.unwrap_or(false) {
                    return;
                }
            }
        }));
    }
}
