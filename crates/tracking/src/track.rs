//! One object that a tracking console follows. Every reader in this crate gives tracks in this
//! shape. Thus a map, a list and a filter can use all of them in the same way.

use gpui::SharedString;
use serde_json::{Map, Value};
use sokkel_gpui::{TrackAffiliation, TrackKind};

/// A latitude and a longitude, in degrees.
pub type Position = (f64, f64);

/// One knot in meters per second.
pub const KNOT: f64 = 1852.0 / 3600.0;

/// One foot in meters.
pub const FOOT: f64 = 0.3048;

/// One object that a console follows. The units are SI: meters, meters per second, degrees,
/// milliseconds since 1970.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// The id of the track. It does not change between updates: the same aircraft, vessel or host
    /// keeps its id.
    pub id: SharedString,
    pub position: Position,
    /// The direction of the object, in degrees from true north, clockwise.
    pub heading: Option<f64>,
    /// The speed over ground, in meters per second.
    pub speed: Option<f64>,
    /// The altitude in meters.
    pub altitude: Option<f64>,
    pub affiliation: TrackAffiliation,
    pub kind: TrackKind,
    /// The text beside the track on a map or in a list: a callsign, the name of a vessel, a host.
    pub label: Option<SharedString>,
    /// The past positions, oldest first.
    pub trail: Vec<Position>,
    /// The time of the last report of the position.
    pub updated_at: Option<i64>,
    /// The feed that contained the track.
    pub source: Option<SharedString>,
    /// The other data of the feed about the object, with the names of sokkel-ui: `callsign`,
    /// `onGround`, `mmsi`.
    pub properties: Map<String, Value>,
}

impl Track {
    /// A track with an unknown affiliation.
    pub fn new(id: impl Into<SharedString>, kind: TrackKind, position: Position) -> Self {
        Self {
            id: id.into(),
            position,
            heading: None,
            speed: None,
            altitude: None,
            affiliation: TrackAffiliation::Unknown,
            kind,
            label: None,
            trail: Vec::new(),
            updated_at: None,
            source: None,
            properties: Map::new(),
        }
    }

    /// The value of a property that is text.
    pub fn text(&self, property: &str) -> Option<&str> {
        self.properties.get(property)?.as_str()
    }

    /// The value of a property that is a number.
    pub fn number(&self, property: &str) -> Option<f64> {
        self.properties.get(property)?.as_f64()
    }

    /// Whether a property is present and true.
    pub fn is(&self, property: &str) -> bool {
        self.properties.get(property) == Some(&Value::Bool(true))
    }

    /// Keeps a property a feed gave, and nothing where it gave none.
    pub(crate) fn keep(&mut self, property: &str, value: Option<impl Into<Value>>) {
        if let Some(value) = value {
            self.properties.insert(property.into(), value.into());
        }
    }
}
