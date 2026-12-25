//! A window of the site: the page it shows, the layers it leaves out, its maps, and the site's one
//! state behind it, which every other window shares.

use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use gpui::http_client::HttpClient;
use gpui::{App, AppContext as _, Context, Entity, SharedString, Subscription, Window};
use serde::{Deserialize, Serialize};
use sokkel_gpui::{InputState, StatusColor, StatusLook, now, set_statuses};
use sokkel_gpui_maps::MapState;
use tidevann_shared::{Demo, Frame, http, open_beside};

use crate::live;
use crate::pages::wall::Round;
use crate::site::{Options, Site};

pub type Hand = tidevann_shared::Hand<Control>;

/// What is kept for the next start.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    options: Options,
    /// The satellites' elements as last read live, which are downloaded once for each update.
    elements: Option<live::Copy>,
}

impl Kept {
    fn of(site: &Site) -> Self {
        Self {
            options: site.options.clone(),
            elements: site.lines.satellites.copy(),
        }
    }
}

pub struct Control {
    pub frame: Frame,
    pub site: Entity<Site>,
    /// The site's settings as they are to be written down.
    kept: Kept,
    /// The layers the operator's map leaves out, in this window.
    pub hidden: BTreeSet<&'static str>,
    /// The tab the operator's side panel shows.
    pub tab: SharedString,
    // each page's own, while it is shown: another visit begins anew
    pub(crate) map: Option<Entity<MapState>>,
    pub(crate) wall: Option<Round>,
    pub(crate) username: Entity<InputState>,
    pub(crate) password: Option<SharedString>,
    _heard: Subscription,
}

impl Demo for Control {
    const NAME: &'static str = "control";
    const THEMES: &'static [&'static str] = &["tidevann", "darkroom", "steel", "paper"];
    type Kept = Kept;

    fn title() -> String {
        "Control site".to_owned()
    }

    /// The states the site's chips and dots say: how a source stands, and how grave an incident is.
    fn init(cx: &mut App) {
        let looks = [
            ("up", StatusColor::Good),
            ("degraded", StatusColor::Warning),
            ("down", StatusColor::Critical),
            ("unknown", StatusColor::Neutral),
            ("minor", StatusColor::Neutral),
            ("moderate", StatusColor::Info),
            ("severe", StatusColor::Warning),
            ("extreme", StatusColor::Critical),
        ];
        let looks = looks.map(|(name, color)| {
            let mut look = StatusLook::new(name, color);
            look.live = name == "down";
            (name, look)
        });
        set_statuses(cx, looks);
    }

    fn http_client() -> Option<Arc<dyn HttpClient>> {
        Some(http::client())
    }

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let site = cx.new(|cx| Site::new(Rc::default(), cx));
        Self::on(site, window, cx)
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn kept(&self) -> Kept {
        self.kept.clone()
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, cx: &mut Context<Self>) {
        self.site.update(cx, |site, cx| {
            if let Some(elements) = kept.elements {
                site.lines.satellites.put_back(elements, now(cx));
            }
            site.restore(kept.options, cx);
        });
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let visible = window.is_visible();
        self.site.update(cx, |site, cx| site.tick(visible, cx));
        if let Some(round) = &mut self.wall {
            round.go_on(self.site.read(cx), now(cx));
        }
    }

    /// Everything as the demo started, in every window, each on the page it shows.
    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.site.update(cx, |site, cx| site.reset(cx));
        let fresh = Self::on(self.site.clone(), window, cx);
        let was = std::mem::replace(self, fresh);
        self.frame.path = was.frame.path;
        self.frame.rail_collapsed = was.frame.rail_collapsed;
    }

    fn reset_section(&mut self, section: &str, cx: &mut Context<Self>) {
        let fresh = Options::default();
        self.site.update(cx, |site, cx| {
            site.set(
                |options| match section {
                    "sources" => options.sources = fresh.sources,
                    "wall" => (options.cycle, options.dwell, options.globe) = (fresh.cycle, fresh.dwell, fresh.globe),
                    "map" => (options.labels, options.trails) = (fresh.labels, fresh.trails),
                    "time" => options.zone = fresh.zone,
                    _ => {}
                },
                cx,
            );
        });
    }
}

impl Control {
    /// A window on a site that runs already, or has just begun.
    pub fn on(site: Entity<Site>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let heard = cx.observe(&site, |app, site, cx| {
            app.kept = Kept::of(site.read(cx));
            cx.notify();
        });
        Self {
            frame: Frame::new("sources", window, cx),
            kept: Kept::of(site.read(cx)),
            site,
            hidden: BTreeSet::new(),
            tab: "pick".into(),
            map: None,
            wall: None,
            username: Frame::input(window, cx),
            password: None,
            _heard: heard,
        }
    }

    /// Opens the wall in a window of its own, over the same site.
    pub fn open_wall(&mut self, cx: &mut Context<Self>) {
        let (site, collapsed) = (self.site.clone(), self.frame.rail_collapsed);
        // once this window is done with what was pressed in it
        cx.defer(move |cx| {
            open_beside::<Self>(cx, move |window, cx| {
                let mut beside = Self::on(site, window, cx);
                beside.frame.rail_collapsed = collapsed;
                beside.go("wall");
                beside
            });
        });
    }

    /// Selects something, in every window.
    pub fn select(&mut self, key: Option<SharedString>, cx: &mut Context<Self>) {
        self.site.update(cx, |site, cx| site.select(key, cx));
    }

    /// Selects something from a list, and shows what it is.
    pub fn pick(&mut self, key: SharedString, cx: &mut Context<Self>) {
        self.select(Some(key), cx);
        self.tab = "pick".into();
    }

    /// Keeps a map on what is selected, whichever window it was selected in, and hears what is
    /// pressed on it.
    pub(crate) fn follow_selection(&self, map: &Entity<MapState>, cx: &mut Context<Self>) {
        let selected = self.site.read(cx).selected.clone();
        if map.read(cx).selected() != selected.as_ref() {
            map.update(cx, |map, cx| map.select(selected, cx));
        }
    }
}
