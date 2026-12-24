//! What the watch holds: the person's preferences, the alerts raised, and the places home can be.

use gpui::SharedString;
use serde::{Deserialize, Serialize};
use sokkel_gpui_tracking::Position;
use tidevann_shared::backend::Row;

/// What the map's links and hosts are colored by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorBy {
    #[default]
    State,
    Process,
}

/// What the connections table gathers its rows under.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GroupBy {
    #[default]
    None,
    Process,
    Remote,
}

/// Which alerts are listed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Showing {
    #[default]
    Open,
    Acknowledged,
    All,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Reads the machine each second; off, every page holds still.
    pub live: bool,
    /// The city this machine stands in on the map.
    pub home: SharedString,
    pub color_by: ColorBy,
    pub group_by: GroupBy,
    /// How far back the traffic charts reach, in seconds.
    pub span: i64,
    pub alert_country: bool,
    pub alert_process: bool,
    pub alert_spike: bool,
    /// A process receiving faster than this, in megabytes a second, raises a spike.
    pub spike_in: f64,
    /// A process sending faster than this, in megabytes a second, raises a spike.
    pub spike_out: f64,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            live: true,
            home: HOMES[0].id.into(),
            color_by: ColorBy::default(),
            group_by: GroupBy::default(),
            span: 300,
            alert_country: true,
            alert_process: true,
            alert_spike: true,
            spike_in: 5.0,
            spike_out: 2.5,
        }
    }
}

/// How far back the traffic charts can reach, in seconds.
pub const SPANS: [(i64, &str); 3] = [(60, "1 min"), (300, "5 min"), (900, "15 min")];

/// A city this machine may stand in.
pub struct Home {
    pub id: &'static str,
    pub label: &'static str,
    pub at: Position,
}

pub const HOMES: [Home; 5] = [
    Home {
        id: "oslo",
        label: "Oslo",
        at: (59.91, 10.75),
    },
    Home {
        id: "amsterdam",
        label: "Amsterdam",
        at: (52.37, 4.9),
    },
    Home {
        id: "chicago",
        label: "Chicago",
        at: (41.88, -87.63),
    },
    Home {
        id: "singapore",
        label: "Singapore",
        at: (1.35, 103.82),
    },
    Home {
        id: "sydney",
        label: "Sydney",
        at: (-33.87, 151.21),
    },
];

pub fn home_of(id: &str) -> &'static Home {
    HOMES.iter().find(|home| home.id == id).unwrap_or(&HOMES[0])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AlertKind {
    Country,
    Process,
    Spike,
}

impl AlertKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Country => "New country",
            Self::Process => "New process",
            Self::Spike => "Rate spike",
        }
    }

    /// What a sort by kind reads.
    pub fn key(self) -> &'static str {
        match self {
            Self::Country => "country",
            Self::Process => "process",
            Self::Spike => "spike",
        }
    }

    /// The state its chip takes its color from.
    pub fn status(self) -> &'static str {
        match self {
            Self::Country => "waiting",
            Self::Process => "pending",
            Self::Spike => "failed",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Alert {
    pub id: String,
    pub kind: AlertKind,
    pub title: SharedString,
    pub detail: SharedString,
    pub at: i64,
    /// When it was acknowledged; none while it is open.
    pub acknowledged: Option<i64>,
    /// The remote host it is about, where there is one.
    pub address: Option<SharedString>,
}

impl Row for Alert {
    fn id(&self) -> &str {
        &self.id
    }
}

/// A few alerts from earlier, already acknowledged, so the list starts with a past.
pub fn seed_alerts(now: i64) -> Vec<Alert> {
    const MINUTE: i64 = 60_000;
    let earlier = |id: &str, title: &'static str, detail: &'static str, ago: i64, later: i64| Alert {
        id: id.to_owned(),
        kind: AlertKind::Spike,
        title: title.into(),
        detail: detail.into(),
        at: now - ago * MINUTE,
        acknowledged: Some(now - (ago - later) * MINUTE),
        address: None,
    };
    vec![
        earlier(
            "alert-seed-1",
            "updater received 6.4 MB/s",
            "Over the 5 MB/s limit for receiving, from one host.",
            95,
            5,
        ),
        earlier(
            "alert-seed-2",
            "backup sent 3.1 MB/s",
            "Over the 2.5 MB/s limit for sending, to one host.",
            180,
            4,
        ),
    ]
}
