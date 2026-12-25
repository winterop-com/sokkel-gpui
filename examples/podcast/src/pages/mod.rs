//! The app's pages, by the address that shows each.

mod discover;
mod downloads;
mod episode;
mod home;
mod inbox;
mod queue;
pub mod show;
mod shows;
mod starred;
mod stats;

use gpui::{AnyElement, App, SharedString, Window};

pub use downloads::kept;

use crate::app::{Hand, Podcast};
use crate::catalog::{Episode, episode_by_id, episodes, show_by_id};
use crate::state::Podcasts;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Inbox,
    Queue,
    Discover,
    Shows,
    Show(SharedString),
    Episode(SharedString),
    Starred,
    Downloads,
    Stats,
    Missing,
}

impl Page {
    pub fn of(path: &[String]) -> Self {
        let id = path.get(1).cloned().unwrap_or_default().into();
        match path.first().map(String::as_str) {
            None | Some("home") => Self::Home,
            Some("inbox") => Self::Inbox,
            Some("queue") => Self::Queue,
            Some("discover") => Self::Discover,
            Some("shows") => Self::Shows,
            Some("show") => Self::Show(id),
            Some("episode") => Self::Episode(id),
            Some("starred") => Self::Starred,
            Some("downloads") => Self::Downloads,
            Some("stats") => Self::Stats,
            Some(_) => Self::Missing,
        }
    }

    pub fn title(&self) -> &'static str {
        let title = match self {
            Self::Home => Some("Listen now"),
            Self::Inbox => Some("New"),
            Self::Queue => Some("Queue"),
            Self::Discover => Some("Discover"),
            Self::Shows => Some("Shows"),
            Self::Show(id) => show_by_id(id).map(|show| show.title),
            Self::Episode(id) => episode_by_id(id).map(|episode| episode.title),
            Self::Starred => Some("Starred"),
            Self::Downloads => Some("Downloads"),
            Self::Stats => Some("Stats"),
            Self::Missing => None,
        };
        title.unwrap_or("Not found")
    }
}

/// The page's sections, or what is missing where its address leads nowhere.
pub fn draw(
    app: &Podcast,
    page: &Page,
    hand: &Hand,
    window: &Window,
    cx: &App,
) -> Result<Vec<AnyElement>, &'static str> {
    Ok(match page {
        Page::Home => home::draw(app, hand),
        Page::Inbox => inbox::draw(app, hand),
        Page::Queue => queue::draw(app, hand),
        Page::Discover => discover::draw(app, hand),
        Page::Shows => shows::draw(app, hand),
        Page::Show(id) => show::draw(app, show_by_id(id).ok_or("show")?, hand, window, cx),
        Page::Episode(id) => episode::draw(app, episode_by_id(id).ok_or("episode")?, hand, window, cx),
        Page::Starred => starred::draw(app, hand),
        Page::Downloads => downloads::draw(app, hand),
        Page::Stats => stats::draw(app),
        Page::Missing => return Err("page"),
    })
}

/// The episodes that `wanted` holds for, the newest first.
fn newest(podcasts: &Podcasts, wanted: impl Fn(&crate::backend::EpisodeState) -> bool) -> Vec<&'static Episode> {
    let rows = episodes().iter().filter_map(|episode| {
        let row = podcasts.episode(&episode.id)?;
        wanted(row).then_some((row.out_at, episode))
    });
    let mut rows: Vec<_> = rows.collect();
    rows.sort_by_key(|(out_at, _)| std::cmp::Reverse(*out_at));
    rows.into_iter().map(|(_, episode)| episode).collect()
}
