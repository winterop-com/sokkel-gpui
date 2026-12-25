//! Aircraft as the watch reads and writes them: whose they are, their altitude bands, and their
//! values in the units chosen.

use gpui::SharedString;
use serde_json::Value;
use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::{TrackAffiliation, Zone, dates};
use sokkel_gpui_maps as maps;
use sokkel_gpui_tracking::{AltitudeBand, FOOT, KNOT, Position, Track, VerticalTrend, parse_readsb};

use crate::prefs::{ColorBy, Prefs, Units};

/// One aircraft: a track read from the feed.
pub type Flight = Track;

/// Where a simulated aircraft and one of the live feed say they come from.
pub const SIMULATED: &str = "simulated";
pub const ADSB_LOL: &str = "adsb.lol";

/// The aircraft in a readsb answer. Tidevann's own are friends, one that gives no callsign is
/// unknown, and everyone else is neutral.
pub fn read_flights(answer: &Value, source: &'static str) -> Vec<Flight> {
    let mut flights = parse_readsb(answer);
    for flight in &mut flights {
        flight.source = Some(source.into());
        flight.affiliation = match flight.text("callsign") {
            None => TrackAffiliation::Unknown,
            Some(callsign) if callsign.starts_with("TDV") => TrackAffiliation::Friend,
            Some(_) => TrackAffiliation::Neutral,
        };
    }
    flights
}

/// Its callsign, or its address where it gives none.
pub fn name_of(flight: &Flight) -> SharedString {
    match flight.text("callsign") {
        Some(callsign) => callsign.to_owned().into(),
        None => flight.id.to_uppercase().into(),
    }
}

pub fn is_simulated(flight: &Flight) -> bool {
    flight.source.as_deref() == Some(SIMULATED)
}

pub fn on_ground(flight: &Flight) -> bool {
    AltitudeBand::of(flight) == Some(AltitudeBand::Ground)
}

/// What a filter and the map call a band.
pub fn band_key(band: AltitudeBand) -> &'static str {
    match band {
        AltitudeBand::Ground => "ground",
        AltitudeBand::Low => "low",
        AltitudeBand::Medium => "medium",
        AltitudeBand::High => "high",
    }
}

/// A band's color on the map, by its token.
pub fn band_color(band: AltitudeBand) -> &'static str {
    match band {
        AltitudeBand::Ground => "muted-foreground",
        AltitudeBand::Low => "chart-3",
        AltitudeBand::Medium => "chart-2",
        AltitudeBand::High => "chart-4",
    }
}

pub fn band_name(band: AltitudeBand, units: Units) -> String {
    let (medium, high) = match units {
        Units::Aviation => ("10,000 ft", "25,000 ft"),
        Units::Metric => ("3,000 m", "7,600 m"),
    };
    match band {
        AltitudeBand::Ground => "On the ground".to_owned(),
        AltitudeBand::Low => format!("Below {medium}"),
        AltitudeBand::Medium => format!("{medium} to {high}"),
        AltitudeBand::High => format!("Above {high}"),
    }
}

/// What an aircraft is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Phase {
    Ground,
    Climbing,
    Level,
    Descending,
}

impl Phase {
    pub const ALL: [Self; 4] = [Self::Ground, Self::Climbing, Self::Level, Self::Descending];

    pub fn of(flight: &Flight) -> Option<Self> {
        if on_ground(flight) {
            return Some(Self::Ground);
        }
        VerticalTrend::of(flight).map(|trend| match trend {
            VerticalTrend::Climbing => Self::Climbing,
            VerticalTrend::Level => Self::Level,
            VerticalTrend::Descending => Self::Descending,
        })
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Ground => "ground",
            Self::Climbing => "climbing",
            Self::Level => "level",
            Self::Descending => "descending",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Ground => "On the ground",
            Self::Climbing => "Climbing",
            Self::Level => "Cruising",
            Self::Descending => "Descending",
        }
    }
}

/// Rounds a half up, as JavaScript's `Math.round` does.
fn rounded(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// Its altitude, or that it is on the ground; empty where the feed does not say.
pub fn altitude(flight: &Flight, units: Units) -> String {
    if on_ground(flight) {
        return "Ground".to_owned();
    }
    flight.altitude.map_or_else(String::new, |meters| match units {
        Units::Aviation => format!("{} ft", locale_number(rounded(meters / FOOT / 25.0) * 25.0)),
        Units::Metric => format!("{} m", locale_number(meters.round())),
    })
}

pub fn speed(flight: &Flight, units: Units) -> String {
    flight.speed.map_or_else(String::new, |speed| match units {
        Units::Aviation => format!("{} kn", locale_number((speed / KNOT).round())),
        Units::Metric => format!("{} km/h", locale_number((speed * 3.6).round())),
    })
}

/// How fast it climbs or descends, signed; empty on the ground.
pub fn rate(flight: &Flight, units: Units) -> String {
    let Some(rate) = flight.number("verticalRate").filter(|_| !on_ground(flight)) else {
        return String::new();
    };
    let (value, unit) = match units {
        Units::Aviation => (rounded(rate / FOOT * 60.0), "ft/min"),
        Units::Metric => (rounded(rate * 10.0) / 10.0, "m/s"),
    };
    let sign = match value {
        _ if value > 0.0 => "+",
        _ if value < 0.0 => "\u{2212}",
        _ => "",
    };
    format!("{sign}{} {unit}", locale_number(value.abs()))
}

/// Its heading as three digits and a degree sign.
pub fn heading(flight: &Flight) -> String {
    flight
        .heading
        .map_or_else(String::new, |heading| format!("{:03}°", rounded(heading) as i64 % 360))
}

/// Speed, heading and altitude as one quiet line.
pub fn motion(flight: &Flight, units: Units) -> String {
    let parts = [speed(flight, units), heading(flight), altitude(flight, units)];
    let parts: Vec<String> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    parts.join(" · ")
}

/// An aircraft as the map draws it, painted by its altitude band or by its side.
pub fn map_track(flight: &Flight, trail: Vec<Position>, prefs: &Prefs) -> maps::Track {
    let track = maps::Track::new(flight.id.clone(), flight.position, flight.affiliation, flight.kind);
    let mut track = track.label(name_of(flight)).trail(trail);
    if let Some(heading) = flight.heading {
        track = track.heading(heading as f32);
    }
    match AltitudeBand::of(flight).filter(|_| prefs.color_by == ColorBy::Altitude) {
        Some(band) => track.band(band_key(band)),
        None => track,
    }
}

/// Whether its callsign or its address holds what is searched for.
pub fn matches(flight: &Flight, query: &str) -> bool {
    let words = format!("{} {}", flight.text("callsign").unwrap_or_default(), flight.id);
    words.to_lowercase().contains(&query.trim().to_lowercase())
}

/// A time of day with its seconds, and the zone's name where that is UTC.
pub fn clock(at: i64, prefs: &Prefs, here: &Zone) -> String {
    let zone = prefs.zone(here);
    let second = (at + zone.offset_at(at)).div_euclid(1000).rem_euclid(60);
    let time = format!("{}:{second:02}", dates::clock_time(at, &zone));
    match prefs.times {
        crate::prefs::Times::Utc => format!("{time} UTC"),
        crate::prefs::Times::Local => time,
    }
}
