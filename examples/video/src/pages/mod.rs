//! The site's pages, and what each has open while it is shown.

use gpui::{Context, Entity, Window};
use sokkel_gpui::InputState;
use tidevann_shared::Frame;

use crate::app::VideoSite;
use crate::search::Order;

pub mod channel;
pub mod downloads;
pub mod history;
pub mod home;
pub mod library;
pub mod liked;
pub mod playlist;
pub mod playlists;
pub mod search;
pub mod subscriptions;
pub mod watch;

/// What the page shown has open and chosen; another page starts afresh.
pub struct Open {
    pub chip: home::Chip,
    /// The channel Subscriptions is narrowed to.
    pub channel: Option<&'static str>,
    /// The channels to follow are listed over Subscriptions.
    pub managing: bool,
    /// The question before the history is cleared stands.
    pub clearing: bool,
    /// The question before a playlist is deleted stands.
    pub deleting: bool,
    pub sort: channel::Sort,
    pub kind: search::Kind,
    pub order: Order,
    pub newest: bool,
    pub filter: watch::Filter,
    pub history: Entity<InputState>,
    pub search: Entity<InputState>,
    pub new_list: Entity<InputState>,
    /// The page was just gone to, and its fields hold another's words.
    fresh: bool,
}

impl Open {
    pub fn new(window: &mut Window, cx: &mut Context<VideoSite>) -> Self {
        Self::with([(); 3].map(|()| Frame::input(window, cx)))
    }

    fn with([history, search, new_list]: [Entity<InputState>; 3]) -> Self {
        Self {
            chip: home::Chip::default(),
            channel: None,
            managing: false,
            clearing: false,
            deleting: false,
            sort: channel::Sort::default(),
            kind: search::Kind::default(),
            order: Order::default(),
            newest: false,
            filter: watch::Filter::default(),
            history,
            search,
            new_list,
            fresh: true,
        }
    }

    /// Starts afresh, as another page is gone to.
    pub fn leave(&mut self) {
        let fields = [&self.history, &self.search, &self.new_list].map(Entity::clone);
        *self = Self::with(fields);
    }

    /// The search page is asked something else, its kind and order kept.
    pub fn ask(&mut self) {
        self.fresh = true;
    }
}

impl VideoSite {
    /// Empties the fields of a page just gone to, and puts what is searched for in the search's.
    pub fn tidy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.open.fresh) {
            return;
        }
        let asked = self.asked().to_owned();
        let mut put = |field: &Entity<InputState>, words: &str| {
            if field.read(cx).value() != words {
                field.update(cx, |field, cx| field.set_value(words.to_owned(), window, cx));
            }
        };
        put(&self.open.history, "");
        put(&self.open.new_list, "");
        put(&self.open.search, &asked);
        if self.frame.page() == "search" {
            put(&self.query, &asked);
        }
    }
}
