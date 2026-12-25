//! The site's state: what the viewer keeps, the video that plays, and what each page has open.

use std::collections::HashMap;
use std::time::Duration;

use gpui::{App, Context, Entity, SharedString, Task, Window};
use serde::{Deserialize, Serialize};
use sokkel_gpui::{InputEvent, InputState, Toast, now};
use sokkel_gpui_sound::{SoundPlayer, play_aloud};
use tidevann_shared::{Demo, Frame};

use crate::catalog::{Channel, Video};
use crate::clips::{Rendition, Screen, Stills};
use crate::data::{self, Download, Keeps, Prefs, WATCH_LATER};
use crate::dialogs::Sharing;
use crate::pages::Open;
use crate::player::Playing;
use crate::sounds::Sounds;

pub type Hand = tidevann_shared::Hand<VideoSite>;

/// How long a download takes, how often it says how far it is, and the most it says before it is
/// there.
const FETCH: Duration = Duration::from_secs(2);
const TOLD_EVERY: Duration = Duration::from_millis(120);
const ALMOST: f32 = 0.95;

/// What is kept for the next start.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    prefs: Prefs,
    keeps: data::Kept,
}

/// A download on its way.
pub struct Fetch {
    pub share: f32,
    _task: Task<()>,
}

pub struct VideoSite {
    pub frame: Frame,
    pub keeps: Keeps,
    pub prefs: Prefs,
    pub playing: Option<Playing>,
    pub screen: Screen,
    pub stills: Stills,
    pub sounds: Sounds,
    /// What is heard.
    pub output: SoundPlayer,
    pub volume: f32,
    pub muted: bool,
    /// The downloads on their way, by their videos.
    pub fetching: HashMap<&'static str, Fetch>,
    /// What is typed in the top bar's search.
    pub query: Entity<InputState>,
    /// The video Save to is open for, and what Share is open for.
    pub saving: Option<&'static Video>,
    pub sharing: Option<Sharing>,
    /// The new playlist's name, in Save to.
    pub list_name: Entity<InputState>,
    /// What the pages have open.
    pub open: Open,
}

impl Demo for VideoSite {
    const NAME: &'static str = "video";
    const THEMES: &'static [&'static str] = &["tidevann", "paper", "contrast", "ocean"];
    type Kept = Kept;

    fn opened(cx: &mut App) {
        play_aloud(cx);
    }

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = Frame::input(window, cx);
        let open = Open::new(window, cx);
        for field in [&query, &open.search] {
            cx.subscribe(field, |app: &mut Self, field, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let words = field.read(cx).value();
                    app.search_for(&words);
                    cx.notify();
                }
            })
            .detach();
        }
        Self {
            frame: Frame::new("playback", window, cx),
            keeps: Keeps::new(now(cx)),
            prefs: Prefs::default(),
            playing: None,
            screen: Screen::default(),
            stills: Stills::default(),
            sounds: Sounds::default(),
            output: SoundPlayer::new(cx),
            volume: 1.0,
            muted: false,
            fetching: HashMap::new(),
            query,
            saving: None,
            sharing: None,
            list_name: Frame::input(window, cx),
            open,
        }
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn kept(&self) -> Kept {
        Kept {
            prefs: self.prefs.clone(),
            keeps: self.keeps.kept(),
        }
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, _: &mut Context<Self>) {
        self.prefs = kept.prefs;
        self.keeps.restore(kept.keeps);
    }

    fn go(&mut self, path: &str) {
        let was = self.frame.path.clone();
        match path.trim_matches('/') {
            "history/clear" => self.frame.go("history"),
            "home" => self.frame.go(""),
            path => self.frame.go(path),
        }
        let place = |path: &[String]| path.iter().take(2).cloned().collect::<Vec<_>>();
        if self.frame.page() == "search" && was.first() == self.frame.path.first() {
            self.open.ask();
        } else if place(&self.frame.path) != place(&was) {
            self.open.leave();
        }
        self.open_video();
        self.open.clearing |= path == "history/clear";
    }

    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut fresh = Self::start(window, cx);
        fresh.frame.rail_collapsed = self.frame.rail_collapsed;
        fresh.stills = self.stills.clone();
        let path = self.frame.path.join("/");
        *self = fresh;
        self.go(&path);
    }

    fn reset_section(&mut self, section: &str, cx: &mut Context<Self>) {
        let (fresh, prefs) = (Prefs::default(), &mut self.prefs);
        match section {
            "playback" => {
                *prefs = Prefs {
                    captions: prefs.captions.clone(),
                    history: prefs.history,
                    ..fresh
                }
            }
            "captions" => prefs.captions = fresh.captions,
            "history" => prefs.history = fresh.history,
            _ => {}
        }
        cx.notify();
    }
}

/// Says a thing in the corner.
pub fn say(title: impl Into<SharedString>, window: &mut Window, cx: &mut gpui::App) {
    Toast::new(title).show(window, cx);
}

impl VideoSite {
    /// Goes to the page of what `words` find. They are put in the address as they are, whatever
    /// slashes they hold.
    pub fn search_for(&mut self, words: &str) {
        let words = words.trim();
        if !words.is_empty() {
            self.go("search");
            self.frame.path.push(words.to_owned());
            self.open.ask();
        }
    }

    /// What the search page answers.
    pub fn asked(&self) -> &str {
        match self.frame.path.as_slice() {
            [page, words, ..] if page == "search" => words,
            _ => "",
        }
    }

    pub fn follow(&mut self, channel: &Channel, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.keeps.follow(channel, on, now(cx));
        let words = if on { "Following" } else { "Stopped following" };
        say(format!("{words} {}", channel.name), window, cx);
    }

    /// Puts a video in a playlist or takes it out, and says so.
    pub fn put_in(&mut self, list: &str, video: &Video, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.keeps.put_in(list, video, on, now(cx));
        let name = self.keeps.playlists.get(list).map_or("", |list| list.name.as_str());
        let words = if on { "Saved to" } else { "Removed from" };
        say(format!("{words} {name}"), window, cx);
    }

    pub fn toggle_later(&mut self, video: &Video, window: &mut Window, cx: &mut Context<Self>) {
        let on = !self.keeps.later().is_some_and(|list| list.holds(video));
        self.put_in(WATCH_LATER, video, on, window, cx);
    }

    pub fn delete_list(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.keeps.playlists.get(id).map(|list| list.name.clone()) else {
            return;
        };
        self.keeps.playlists.remove(id).ok();
        say(format!("{name} deleted"), window, cx);
    }

    /// Keeps a video on this device, once the time a fetch of it takes has gone by.
    pub fn download(
        &mut self,
        video: &'static Video,
        rendition: Rendition,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.fetching.contains_key(video.id) || self.keeps.downloads.get(video.id).is_some() {
            return;
        }
        let task = cx.spawn_in(window, async move |app, cx| {
            let began = cx.background_executor().now();
            loop {
                cx.background_executor().timer(TOLD_EVERY).await;
                let gone = cx.background_executor().now().duration_since(began);
                let share = (gone.as_secs_f32() / FETCH.as_secs_f32()).min(ALMOST);
                let told = app.update_in(cx, |app, window, cx| {
                    cx.notify();
                    if gone >= FETCH {
                        app.downloaded(video, rendition, window, cx);
                    } else if let Some(fetch) = app.fetching.get_mut(video.id) {
                        fetch.share = share;
                    }
                });
                if told.is_err() || gone >= FETCH {
                    break;
                }
            }
        });
        self.fetching.insert(
            video.id,
            Fetch {
                share: 0.0,
                _task: task,
            },
        );
    }

    fn downloaded(&mut self, video: &'static Video, rendition: Rendition, window: &mut Window, cx: &mut Context<Self>) {
        let row = Download {
            id: video.id.to_owned(),
            rendition,
            bytes: rendition.bytes(video),
            at: now(cx),
        };
        self.keeps.downloads.upsert(row).ok();
        Toast::new("Downloaded")
            .description(format!("{}, kept on this device", video.title))
            .show(window, cx);
        // the task that calls this ends with it
        self.fetching.remove(video.id);
    }

    pub fn cancel_download(&mut self, video: &Video, window: &mut Window, cx: &mut Context<Self>) {
        self.fetching.remove(video.id);
        say("Download cancelled", window, cx);
    }

    pub fn remove_download(&mut self, video: &Video, window: &mut Window, cx: &mut Context<Self>) {
        self.keeps.downloads.remove(video.id).ok();
        say("Download removed", window, cx);
    }
}
