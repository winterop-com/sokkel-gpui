//! The app's state: the podcasts, what each page has open, and the playhead, which goes by what is
//! heard.

use std::time::Duration;

use gpui::{App, Context, Entity, SharedString, Task, Window, prelude::*};
use serde::{Deserialize, Serialize};
use sokkel_gpui::{InputEvent, InputState, Toast, now, zone};
use sokkel_gpui_sound::{Sound, SoundEvent, SoundPlayer, play_aloud};
use tidevann_shared::{Demo, Frame, say_silent};

use crate::backend::{EpisodeState, Listen, Player, Prefs, ShowState};
use crate::pages::Page;
use crate::pages::show::Shown;
use crate::sounds::{Sounds, summary_sound};
use crate::state::{Podcasts, Told};

pub type Hand = tidevann_shared::Hand<Podcast>;

/// How often the playhead moves: with the picture of the sound before the listener on every frame,
/// else as often as the eye follows the bar.
const FRAME: Duration = Duration::from_millis(16);
const BEAT: Duration = Duration::from_millis(100);

/// The tallest the bar is one line, in pixels.
const ONE_LINE: f32 = 96.0;

/// The question over the page.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    ClearQueue,
    /// Unfollow the show whose page it is.
    Unfollow,
    RemoveDownloads,
    ClearStats,
}

/// The summary read out on an episode's page: made first, then heard for as long as it lasts.
pub struct Speaking {
    pub episode: SharedString,
    /// Its sound as it plays, once it is made; silent as soon as this is let go.
    voice: Option<SoundPlayer>,
    _done: Task<()>,
}

impl Speaking {
    /// Whether it is heard, and no longer made.
    pub fn heard(&self) -> bool {
        self.voice.is_some()
    }
}

/// Every row the listener's podcasts are kept in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rows {
    shows: Vec<ShowState>,
    episodes: Vec<EpisodeState>,
    player: Player,
    prefs: Prefs,
    listens: Vec<Listen>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    podcasts: Option<Rows>,
}

pub struct Podcast {
    pub frame: Frame,
    pub podcasts: Podcasts,
    pub sounds: Sounds,
    /// What is heard of the episodes.
    pub output: SoundPlayer,
    /// The words in Discover's field, which its address holds as well.
    pub query: Entity<InputState>,
    /// The filter on a show's page, and the show it was set on.
    pub shown: (SharedString, Shown),
    pub asked: Option<Asked>,
    pub fullscreen: bool,
    pub bar_size: f32,
    pub speaking: Option<Speaking>,
    beating: Option<Task<()>>,
}

impl Demo for Podcast {
    const NAME: &'static str = "podcast";
    const THEMES: &'static [&'static str] = &["tidevann", "paper", "contrast", "ocean"];
    type Kept = Kept;

    fn title() -> String {
        "Podcasts".to_owned()
    }

    fn opened(cx: &mut App) {
        play_aloud(cx);
    }

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // the place and the time listened as the window goes, before the store reads them
        cx.on_release(|app, _| app.podcasts.away()).detach();
        let query = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(&query, |app, query, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let words = query.read(cx).value().to_string();
                app.frame.path = vec![
                    "discover".to_owned(),
                    app.category().to_owned(),
                    words.trim().to_owned(),
                ];
                cx.notify();
            }
        })
        .detach();
        Self {
            frame: Frame::new("playback", window, cx),
            podcasts: Podcasts::new(now(cx), zone(cx)),
            sounds: Sounds::default(),
            output: SoundPlayer::new(cx),
            query,
            shown: Default::default(),
            asked: None,
            fullscreen: false,
            bar_size: 0.0,
            speaking: None,
            beating: None,
        }
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn kept(&self) -> Kept {
        let podcasts = &self.podcasts;
        Kept {
            podcasts: Some(Rows {
                shows: podcasts.shows.clone(),
                episodes: podcasts.episodes.clone(),
                player: podcasts.player.clone(),
                prefs: podcasts.prefs.clone(),
                listens: podcasts.listens.clone(),
            }),
        }
    }

    fn restore(&mut self, kept: Kept, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(rows) = kept.podcasts {
            self.podcasts
                .restore(rows.shows, rows.episodes, rows.player, rows.prefs, rows.listens);
            self.follow(window, cx);
        }
    }

    fn reset_section(&mut self, section: &str, _: &mut Context<Self>) {
        let (fresh, prefs) = (Prefs::default(), &mut self.podcasts.prefs);
        match section {
            "playback" => {
                (prefs.speed, prefs.skip, prefs.continue_queue) = (fresh.speed, fresh.skip, fresh.continue_queue);
            }
            "episodes" => {
                (prefs.inbox, prefs.auto_download, prefs.archive_played) =
                    (fresh.inbox, fresh.auto_download, fresh.archive_played);
            }
            _ => {}
        }
    }
}

impl Podcast {
    /// Has the podcasts do something, then goes on with what follows from it.
    pub fn act(&mut self, window: &mut Window, cx: &mut Context<Self>, act: impl FnOnce(&mut Podcasts)) {
        self.catch_up(cx);
        act(&mut self.podcasts);
        self.follow(window, cx);
    }

    /// Moves the podcasts' clock to now where nothing else does.
    pub fn catch_up(&mut self, cx: &Context<Self>) {
        if self.beating.is_none() {
            self.podcasts.now = self.podcasts.now.max(now(cx));
        }
    }

    /// The category of the address, on Discover.
    pub fn category(&self) -> &str {
        match self.frame.path.get(1) {
            Some(category) if self.frame.page() == "discover" => category,
            _ => "all",
        }
    }

    /// Goes to Discover for the shows of a category that a search finds.
    pub fn discover(&mut self, category: &str, words: &str) {
        self.go("discover");
        self.frame.path = vec!["discover".to_owned(), category.to_owned(), words.trim().to_owned()];
    }

    /// Puts the address's words in Discover's field, unless they were typed there.
    pub fn read_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let words = match self.frame.page() {
            "discover" => self.frame.path.get(2).cloned().unwrap_or_default(),
            _ => String::new(),
        };
        if self.query.read(cx).value().trim() != words {
            self.query.update(cx, |query, cx| query.set_value(words, window, cx));
        }
    }

    /// Stops the summary once its page is left.
    pub fn leave_summary(&mut self, page: &Page) {
        let there = |speaking: &mut Speaking| !matches!(page, Page::Episode(id) if *id == speaking.episode);
        self.speaking.take_if(there);
    }

    /// Has a summary's sound made, then hears it to its end. One sound at a time: the episode
    /// pauses for it.
    pub fn speak(&mut self, episode: &'static crate::catalog::Episode, window: &Window, cx: &mut Context<Self>) {
        let sound = cx.background_executor().spawn(async move { summary_sound(episode) });
        let done = cx.spawn_in(window, async move |app, cx| {
            let sound = sound.await;
            let begun = app.update_in(cx, |app, window, cx| {
                app.act(window, cx, |podcasts| podcasts.set_playing(false));
                app.hear_summary(&sound, cx);
            });
            let mut speaks = begun.is_ok();
            while speaks {
                cx.background_executor().timer(BEAT).await;
                speaks = app.update(cx, |app, cx| app.speak_on(cx)).unwrap_or(false);
            }
        });
        self.speaking = Some(Speaking {
            episode: episode.id.clone(),
            voice: None,
            _done: done,
        });
    }

    fn hear_summary(&mut self, sound: &Sound, cx: &mut Context<Self>) {
        if let Some(speaking) = &mut self.speaking {
            let voice = speaking.voice.insert(SoundPlayer::new(cx));
            voice.cue(sound, 0.0);
            voice.set_playing(true);
        }
        cx.notify();
    }

    /// Says whether the summary goes on, and lets go of it at its end.
    fn speak_on(&mut self, cx: &mut Context<Self>) -> bool {
        let voice = self.speaking.as_mut().and_then(|speaking| speaking.voice.as_mut());
        let told = voice.map(SoundPlayer::tick).unwrap_or_default();
        if told.contains(&SoundEvent::NoOutput) {
            say_silent(cx);
        }
        let ended = told.contains(&SoundEvent::Ended);
        if ended {
            self.speaking = None;
            cx.notify();
        }
        !ended
    }

    /// Whether a picture of the sound is before the listener.
    pub fn sound_shown(&self) -> bool {
        self.fullscreen || self.bar_size > ONE_LINE
    }

    /// Tells what the podcasts have to tell, has the sound of what plays made and heard, and keeps
    /// the clock going while it changes anything.
    pub fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for told in std::mem::take(&mut self.podcasts.told) {
            self.tell(told, window, cx);
        }
        if self.podcasts.playing {
            self.speaking.take_if(|speaking| speaking.heard());
        }
        if let Some(id) = self.podcasts.current().filter(|_| self.podcasts.sounds()).cloned() {
            self.sounds.want(&id, window, cx);
        }
        self.sound_on();
        if self.podcasts.moves() && self.beating.is_none() {
            self.beating = Some(Self::beat(window, cx));
        }
    }

    /// Has the output play what the podcasts do, as loud and as fast. An episode waits at its place
    /// until its sound is made.
    fn sound_on(&mut self) {
        let podcasts = &mut self.podcasts;
        let player = &podcasts.player;
        self.output.set_volume(player.volume as f32);
        self.output.set_muted(player.muted);
        self.output.set_speed(player.rate);
        if podcasts.placed {
            match podcasts.current().and_then(|id| self.sounds.of(id)) {
                Some(sound) => self.output.cue(sound, podcasts.position()),
                None => self.output.clear(),
            }
            podcasts.placed = !self.output.is_loaded();
        }
        self.output.set_playing(podcasts.playing);
    }

    fn tell(&mut self, told: Told, window: &mut Window, cx: &mut Context<Self>) {
        let toast = match told {
            Told::Toast(title, detail) => Toast::new(title).description(detail),
            Told::Checked { page: false, .. } => return,
            Told::Checked { count: 0, .. } => {
                Toast::new("No new episodes").description("Every show you follow is up to date.")
            }
            Told::Checked { count, .. } => {
                let toast = Toast::new(format!(
                    "{count} new {}",
                    if count == 1 { "episode" } else { "episodes" }
                ));
                match self.podcasts.prefs.auto_download {
                    true => toast.description("They are downloading now."),
                    false => toast,
                }
            }
            Told::StatsCleared => {
                self.asked.take_if(|asked| *asked == Asked::ClearStats);
                Toast::new("Stats cleared")
            }
        };
        toast.show(window, cx);
    }

    fn beat(window: &Window, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |app, cx| {
            let clock = cx.background_executor().clone();
            let mut last = clock.now();
            loop {
                let Ok(wait) = app.read_with(cx, |app, _| if app.sound_shown() { FRAME } else { BEAT }) else {
                    return;
                };
                clock.timer(wait).await;
                let elapsed = Duration::from_millis((clock.now() - last).as_millis() as u64);
                last += elapsed;
                let moves = app.update_in(cx, |app, window, cx| {
                    cx.notify();
                    app.play_on(elapsed, cx);
                    app.follow(window, cx);
                    let moves = app.hear(elapsed) || app.podcasts.moves();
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

    /// Has the podcasts' clock go on by `elapsed`, and the playhead to what is heard now.
    fn play_on(&mut self, elapsed: Duration, cx: &mut Context<Self>) {
        let told = self.output.tick();
        if told.contains(&SoundEvent::NoOutput) {
            say_silent(cx);
        }
        let podcasts = &mut self.podcasts;
        podcasts.advance(podcasts.now + elapsed.as_millis() as i64);
        // until its sound is made an episode stands
        if !podcasts.playing || podcasts.placed {
            return;
        }
        if told.contains(&SoundEvent::Ended) {
            podcasts.ended();
        } else {
            podcasts.played_to(self.output.position());
        }
    }

    /// Has the picture of the sound hear what is heard. Says whether it still moves.
    fn hear(&mut self, elapsed: Duration) -> bool {
        if !self.sound_shown() {
            return false;
        }
        let heard = match self.podcasts.playing {
            true => self.output.heard(Duration::ZERO),
            false => Vec::new(),
        };
        self.sounds.meter.hear(&heard, self.output.heard_rate(), elapsed)
    }
}
