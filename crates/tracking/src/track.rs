//! One thing a tracking console follows. Every reader of this crate gives tracks in this shape, so a
//! map, a list and a filter take any of them alike.

use gpui::SharedString;
use serde_json::{Map, Value};
use sokkel_gpui::{TrackAffiliation, TrackKind};

/// A latitude and a longitude, in degrees.
pub type Position = (f64, f64);

/// Knots in meters a second.
pub const KNOT: f64 = 1852.0 / 3600.0;

/// Feet in meters.
pub const FOOT: f64 = 0.3048;

/// One thing followed. Units are SI: meters, meters a second, degrees, milliseconds since 1970.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// Stable across updates: the same aircraft, vessel or host keeps its id.
    pub id: SharedString,
    pub position: Position,
    /// Where it points, in degrees from true north, clockwise.
    pub heading: Option<f64>,
    /// Speed over ground, in meters a second.
    pub speed: Option<f64>,
    /// In meters.
    pub altitude: Option<f64>,
    pub affiliation: TrackAffiliation,
    pub kind: TrackKind,
    /// What a map or a list writes beside it: a callsign, a vessel's name, a host.
    pub label: Option<SharedString>,
    /// Where it has been, oldest first.
    pub trail: Vec<Position>,
    /// When its position was last reported.
    pub updated_at: Option<i64>,
    /// Which feed it came from.
    pub source: Option<SharedString>,
    /// What else the feed says of it, under sokkel-ui's names: `callsign`, `onGround`, `mmsi`.
    pub properties: Map<String, Value>,
}

impl Track {
    /// A track of unknown affiliation.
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

    /// A property that is text.
    pub fn text(&self, property: &str) -> Option<&str> {
        self.properties.get(property)?.as_str()
    }

    /// A property that is a number.
    pub fn number(&self, property: &str) -> Option<f64> {
        self.properties.get(property)?.as_f64()
    }

    /// Whether a property is there and true.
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
