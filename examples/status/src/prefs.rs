//! What the board keeps between starts: how it reads and tells, what the status page shows, and
//! how the person arranged it.

use gpui::SharedString;
use serde::{Deserialize, Serialize};
use sokkel_gpui_charts::DashboardItem;

/// How often the simulation makes something go wrong.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weather {
    Calm,
    #[default]
    Normal,
    Stormy,
}

impl Weather {
    /// How long, on average, between two things going wrong, in milliseconds.
    pub fn every(self) -> i64 {
        match self {
            Self::Calm => 120_000,
            Self::Normal => 45_000,
            Self::Stormy => 15_000,
        }
    }

    pub fn at_once(self) -> usize {
        match self {
            Self::Calm => 1,
            Self::Normal => 2,
            Self::Stormy => 3,
        }
    }
}

/// Which changes of state a notice tells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Notify {
    #[default]
    All,
    Outages,
    Off,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// How often the board takes a reading, in milliseconds.
    pub interval: i64,
    /// Whether the readings keep coming; off holds the board still.
    pub live: bool,
    pub weather: Weather,
    /// Whether a service going wrong opens an incident by itself.
    pub auto_incidents: bool,
    /// Whether the on-call person's updates move an incident the board opened along, until a
    /// person posts.
    pub responder: bool,
    pub notify: Notify,
    pub twelve_hour: bool,
    pub page_title: String,
    /// Whether the status page shows each service's last ninety days.
    pub show_uptime: bool,
    /// How many days of past incidents the status page lists.
    pub history_days: i32,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            interval: 2000,
            live: true,
            weather: Weather::default(),
            auto_incidents: true,
            responder: true,
            notify: Notify::default(),
            twelve_hour: false,
            page_title: "Tidevann status".into(),
            show_uptime: true,
            history_days: 7,
        }
    }
}

/// How the person arranged the board, each `None` while it is as it comes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Arranged {
    pub overview: Option<Vec<DashboardItem>>,
    pub services: Option<Vec<SharedString>>,
    /// How much of the regions' page the map takes.
    pub map_share: Option<f32>,
}
