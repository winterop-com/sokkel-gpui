//! The app's state: the watch and the moment looked back at, the preferences, the alerts and what is
//! known, and the host picked on the map.

use gpui::{Context, Entity, SharedString, Window};
use serde::{Deserialize, Serialize};
use sokkel_gpui::now;
use sokkel_gpui_maps::MapState;
use tidevann_shared::backend::Collection;
use tidevann_shared::{Demo, Frame};

use crate::alerts::{Known, Spikes, raise};
use crate::model::{Alert, Prefs, Showing, seed_alerts};
use crate::watch::{Snapshot, Watch};

pub type Hand = tidevann_shared::Hand<Network>;

/// A question that stands over the page or the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Whether the acknowledged alerts go.
    Clear,
    /// Whether what is known is forgotten.
    Forget,
    /// Whether everything goes back to how the demo started.
    Reset,
}

/// What is kept for the next start; no alerts while they are as the demo started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    prefs: Prefs,
    alerts: Option<Vec<Alert>>,
    known: Known,
    showing: Showing,
}

pub struct Network {
    pub frame: Frame,
    pub prefs: Prefs,
    pub alerts: Collection<Alert>,
    /// Which alerts the page lists.
    pub showing: Showing,
    pub watch: Watch,
    /// The time looked back at; none while live.
    pub shown_at: Option<i64>,
    /// The address of the host picked.
    pub picked: Option<SharedString>,
    /// The alerts whose boxes are checked.
    pub checked: Vec<SharedString>,
    pub asked: Option<Asked>,
    /// The map, while its page is shown: another visit opens it at home again.
    pub(crate) map: Option<Entity<MapState>>,
    known: Known,
    spikes: Spikes,
}

impl Demo for Network {
    const NAME: &'static str = "network";
    const THEMES: &'static [&'static str] = &["tidevann", "darkroom", "steel", "contrast"];
    type Kept = Kept;

    fn title() -> String {
        "Network watch".to_owned()
    }

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let now = now(cx);
        let mut known = Known::default();
        Self {
            frame: Frame::new("watch", window, cx),
            prefs: Prefs::default(),
            alerts: Collection::new("alert", seed_alerts(now)),
            showing: Showing::default(),
            watch: Watch::begin(now, |reading| known.learn(reading)),
            shown_at: None,
            picked: None,
            checked: Vec::new(),
            asked: None,
            map: None,
            known,
            spikes: Spikes::default(),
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
            alerts: self.alerts.kept(),
            known: self.known.clone(),
            showing: self.showing,
        }
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, _: &mut Context<Self>) {
        self.prefs = kept.prefs;
        self.alerts.restore(kept.alerts);
        self.showing = kept.showing;
        self.known.processes.extend(kept.known.processes);
        self.known.countries.extend(kept.known.countries);
    }

    /// Reads the machine up to now, whether or not anyone can see it, so no alert is missed.
    fn tick(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.read(cx);
    }

    /// Everything as the demo started, on its first page, and the machine from its start.
    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fresh = Self::start(window, cx);
        let was = std::mem::replace(self, fresh);
        self.frame.rail_collapsed = was.frame.rail_collapsed;
    }

    fn reset_section(&mut self, section: &str, cx: &mut Context<Self>) {
        let (fresh, prefs) = (Prefs::default(), &mut self.prefs);
        match section {
            "watch" => {
                (prefs.color_by, prefs.group_by, prefs.span) = (fresh.color_by, fresh.group_by, fresh.span);
                prefs.home = fresh.home;
                self.set_live(fresh.live, cx);
            }
            "alerts" => {
                (prefs.alert_country, prefs.alert_process) = (fresh.alert_country, fresh.alert_process);
                (prefs.alert_spike, prefs.spike_in, prefs.spike_out) =
                    (fresh.alert_spike, fresh.spike_in, fresh.spike_out);
            }
            _ => {}
        }
    }
}

impl Network {
    /// Follows the machine or holds every page still. Following again reads what was missed.
    pub fn set_live(&mut self, live: bool, cx: &mut Context<Self>) {
        self.prefs.live = live;
        self.read(cx);
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        if !self.prefs.live {
            return;
        }
        let mut raised = Vec::new();
        let (known, spikes, prefs) = (&mut self.known, &mut self.spikes, &self.prefs);
        let moved = self
            .watch
            .catch_up(now(cx), |reading| raised.extend(raise(known, spikes, prefs, reading)));
        for alert in raised {
            let answer = self.alerts.create(|id| Alert { id, ..alert });
            self.frame.follow(answer, cx);
        }
        if moved {
            cx.notify();
        }
    }

    /// What the pages show: the latest reading, or the one looked back at.
    pub fn shown(&self) -> &Snapshot {
        self.watch.snapshot(self.shown_at)
    }

    pub fn open_alerts(&self) -> usize {
        self.alerts
            .rows()
            .iter()
            .filter(|alert| alert.acknowledged.is_none())
            .count()
    }

    /// Changes some alerts, as one press does.
    pub fn change_alerts<'a>(
        &mut self,
        ids: impl IntoIterator<Item = &'a str>,
        change: impl Fn(&mut Alert),
        cx: &mut Context<Self>,
    ) {
        for id in ids {
            let answer = self.alerts.update(id, &change);
            self.frame.follow(answer, cx);
        }
    }

    pub fn acknowledge<'a>(&mut self, ids: impl IntoIterator<Item = &'a str>, cx: &mut Context<Self>) {
        let at = now(cx);
        self.change_alerts(ids, |alert| alert.acknowledged = Some(at), cx);
    }

    pub fn remove_alerts<'a>(&mut self, ids: impl IntoIterator<Item = &'a str>, cx: &mut Context<Self>) {
        for id in ids {
            let answer = self.alerts.remove(id);
            self.frame.follow(answer, cx);
        }
    }

    /// Forgets the processes and countries seen, so each raises an alert again.
    pub fn forget(&mut self) {
        self.known.forget();
    }

    /// Goes to the map with a host picked there.
    pub fn show_on_map(&mut self, address: SharedString) {
        self.picked = Some(address);
        self.go("map");
    }
}
