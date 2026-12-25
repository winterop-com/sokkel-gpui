//! The app's state: its settings, the feed, the flight followed, and what each page keeps while it
//! is shown.

use std::sync::Arc;

use gpui::http_client::HttpClient;
use gpui::{Context, Entity, SharedString, Task, Window};
use serde::{Deserialize, Serialize};
use sokkel_gpui::now;
use sokkel_gpui_maps::MapState;
use tidevann_shared::{Demo, Frame, http};

use crate::feed::Feed;
use crate::flights::Flight;
use crate::live::{self, View};
use crate::pages::flights::List;
use crate::pages::history::History;
use crate::prefs::Prefs;

pub type Hand = tidevann_shared::Hand<Flights>;

/// Which tab of the map's side panel shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PanelTab {
    #[default]
    Flight,
    InView,
}

/// What is kept for the next start.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    prefs: Prefs,
}

pub struct Flights {
    pub frame: Frame,
    pub prefs: Prefs,
    pub feed: Feed,
    /// The id of the flight the map keeps in its middle.
    pub followed: Option<SharedString>,
    pub(crate) tab: PanelTab,
    // each page's own, while it is shown: another visit begins anew
    pub(crate) map: Option<Entity<MapState>>,
    /// What the map showed a second ago.
    looked: Option<View>,
    pub list: Option<List>,
    pub history: Option<History>,
    /// The live read on its way.
    asking: Option<Task<()>>,
}

impl Demo for Flights {
    const NAME: &'static str = "flights";
    const THEMES: &'static [&'static str] = &["tidevann", "darkroom", "steel", "paper"];
    type Kept = Kept;

    fn title() -> String {
        "Flight watch".to_owned()
    }

    fn http_client() -> Option<Arc<dyn HttpClient>> {
        Some(http::client())
    }

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let prefs = Prefs::default();
        Self {
            frame: Frame::new("source", window, cx),
            feed: Feed::begin(&prefs, now(cx)),
            prefs,
            followed: None,
            tab: PanelTab::default(),
            map: None,
            looked: None,
            list: None,
            history: None,
            asking: None,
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
        }
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, cx: &mut Context<Self>) {
        self.set(|prefs| *prefs = kept.prefs, cx);
    }

    fn tick(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let now = now(cx);
        self.look(cx);
        let read = self.feed.tick(&self.prefs, now);
        let went_on = self.history.as_mut().is_some_and(|history| history.go_on(now));
        self.read_live(cx);
        if read || went_on {
            cx.notify();
        }
    }

    /// Every setting as the demo started, on the page shown.
    fn reset(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.prefs = Prefs::default();
        self.feed.restart(&self.prefs, now(cx));
        (self.asking, self.followed, self.tab) = (None, None, PanelTab::default());
        (self.map, self.list, self.history) = (None, None, None);
        self.frame.settings = None;
        self.frame.resetting = false;
    }

    fn reset_section(&mut self, section: &str, cx: &mut Context<Self>) {
        let fresh = Prefs::default();
        self.set(
            |prefs| match section {
                "source" => {
                    (prefs.source, prefs.interval, prefs.running) = (fresh.source, fresh.interval, fresh.running);
                }
                "map" => (prefs.color_by, prefs.trail, prefs.labels) = (fresh.color_by, fresh.trail, fresh.labels),
                "units" => {
                    (prefs.units, prefs.coordinates, prefs.times) = (fresh.units, fresh.coordinates, fresh.times);
                }
                _ => {}
            },
            cx,
        );
    }
}

impl Flights {
    /// Changes the settings, and has the feed follow them.
    pub fn set(&mut self, change: impl FnOnce(&mut Prefs), cx: &mut Context<Self>) {
        change(&mut self.prefs);
        self.feed.follow(&self.prefs, now(cx));
        self.read_live(cx);
    }

    /// Reads the live feed again now, or as soon as it may be asked.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        self.feed.retry(&self.prefs, now(cx));
        self.read_live(cx);
    }

    /// Asks the live feed where a read is due.
    fn read_live(&mut self, cx: &mut Context<Self>) {
        let at = now(cx);
        let Some(view) = self.feed.due(at) else { return };
        let answer = live::ask(&view, at, cx);
        self.asking = Some(cx.spawn(async move |app, cx| {
            let answer = answer.await;
            app.update(cx, |app, cx| {
                app.feed.answered(answer, &app.prefs, now(cx));
                cx.notify();
            })
            .ok();
        }));
    }

    /// Tells the feed what the map shows, once it has rested there for a second.
    fn look(&mut self, cx: &mut Context<Self>) {
        let view = self.map.as_ref().and_then(|map| View::of(map.read(cx)));
        let before = std::mem::replace(&mut self.looked, view);
        if let Some(view) = view.filter(|_| view == before) {
            self.feed.look(view, &self.prefs, now(cx));
        }
    }

    /// The id of the flight picked on the map, which its address names.
    pub fn picked(&self) -> Option<&str> {
        let on_map = self.frame.page() == "map";
        self.frame.path.get(1).filter(|_| on_map).map(String::as_str)
    }

    /// Goes to the map with a flight picked there, or none.
    pub fn pick(&mut self, id: Option<&str>) {
        self.frame.path = ["map"].into_iter().chain(id).map(str::to_owned).collect();
    }

    pub fn follows(&self, id: &str) -> bool {
        self.followed.as_deref() == Some(id)
    }

    /// Keeps the map on a flight, or lets go of it where it is followed already.
    pub fn turn_follow(&mut self, id: &SharedString) {
        self.followed = if self.follows(id) { None } else { Some(id.clone()) };
    }

    /// The flight followed, while the feed names it.
    pub fn followed_flight(&self) -> Option<&Flight> {
        self.feed.get(self.followed.as_ref()?)
    }
}
