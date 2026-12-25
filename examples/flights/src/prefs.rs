//! What the watch keeps between starts: the feed, how the map paints, and the units it writes.

use serde::{Deserialize, Serialize};
use sokkel_gpui::Zone;
use sokkel_gpui_maps::{CoordinateFormat, DistanceUnit};

/// Where the aircraft come from: the simulation, or adsb.lol's public API.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    #[default]
    Simulated,
    Live,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorBy {
    #[default]
    Altitude,
    Affiliation,
}

impl ColorBy {
    pub fn other(self) -> Self {
        match self {
            Self::Altitude => Self::Affiliation,
            Self::Affiliation => Self::Altitude,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Units {
    /// Feet, knots and nautical miles.
    #[default]
    Aviation,
    /// Meters, kilometers an hour and kilometers.
    Metric,
}

impl Units {
    pub fn distance(self) -> DistanceUnit {
        match self {
            Self::Aviation => DistanceUnit::Nmi,
            Self::Metric => DistanceUnit::Km,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Coordinates {
    #[default]
    Decimal,
    Dms,
}

impl From<Coordinates> for CoordinateFormat {
    fn from(coordinates: Coordinates) -> Self {
        match coordinates {
            Coordinates::Decimal => Self::Decimal,
            Coordinates::Dms => Self::Dms,
        }
    }
}

/// The zone times are written in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Times {
    #[default]
    Utc,
    Local,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Prefs {
    pub source: Source,
    /// Seconds between two reads of the live feed.
    pub interval: u32,
    /// Whether the feed keeps coming; off holds the watch still.
    pub running: bool,
    pub color_by: ColorBy,
    /// Minutes of trail behind each aircraft; 0 draws none.
    pub trail: u32,
    pub labels: bool,
    pub units: Units,
    pub coordinates: Coordinates,
    pub times: Times,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            source: Source::default(),
            interval: 30,
            running: true,
            color_by: ColorBy::default(),
            trail: 5,
            labels: true,
            units: Units::default(),
            coordinates: Coordinates::default(),
            times: Times::default(),
        }
    }
}

impl Prefs {
    /// The zone times are written in, `here` being the machine's.
    pub fn zone(&self, here: &Zone) -> Zone {
        match self.times {
            Times::Utc => Zone::utc(),
            Times::Local => here.clone(),
        }
    }
}
