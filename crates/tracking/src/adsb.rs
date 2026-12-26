//! Aircraft as tracks, from the JSON answers of public flight-tracking services. The module reads
//! two shapes:
//!
//! - The shape of readsb (`ac` from the v2 APIs built on it, `aircraft` in the file that it
//!   writes). Its speeds are in knots and its altitudes are in feet.
//! - The shape of `/api/states/all` from OpenSky, which is already in SI units.
//!
//! The module ignores a row without a position.

use serde_json::Value;
use sokkel_gpui::TrackKind;

use crate::json::{number, text};
use crate::{FOOT, KNOT, Track};

/// Changes the aircraft of an answer with one of the two shapes into tracks. The `states` of
/// OpenSky shows which shape it is.
pub fn parse_flights(answer: &Value) -> Vec<Track> {
    match answer.get("states") {
        Some(_) => parse_opensky(answer),
        None => parse_readsb(answer),
    }
}

/// Changes the aircraft of an answer with the shape of readsb into tracks. Their `source` is
/// `adsb`.
pub fn parse_readsb(answer: &Value) -> Vec<Track> {
    // the v2 APIs give milliseconds, the file readsb writes gives seconds
    let now = number(&answer["now"]).map(|now| if now < 1e11 { now * 1000.0 } else { now });
    let rows = answer["ac"].as_array().or(answer["aircraft"].as_array());
    rows.into_iter()
        .flatten()
        .filter_map(|row| readsb_row(row, now))
        .collect()
}

fn readsb_row(row: &Value, now: Option<f64>) -> Option<Track> {
    let first = |names: [&str; 2]| names.into_iter().find_map(|name| number(&row[name]));
    let hex = row["hex"].as_str()?.to_lowercase();
    let position = (number(&row["lat"])?, number(&row["lon"])?);
    let on_ground = row["alt_baro"] == "ground";
    let callsign = text(&row["flight"]);
    let registration = text(&row["r"]);
    let mut track = Track::new(hex.clone(), TrackKind::Aircraft, position);
    track.label = Some(callsign.or(registration).unwrap_or(&hex).to_owned().into());
    track.source = Some("adsb".into());
    track.heading = first(["track", "true_heading"]);
    track.speed = number(&row["gs"]).map(|knots| knots * KNOT);
    track.altitude = match on_ground {
        true => Some(0.0),
        false => first(["alt_baro", "alt_geom"]).map(|feet| feet * FOOT),
    };
    let age = first(["seen_pos", "seen"]).unwrap_or(0.0);
    track.updated_at = now.map(|now| (now - age * 1000.0).round() as i64);
    track.keep("icao24", Some(hex));
    track.keep("callsign", callsign);
    track.keep("registration", registration);
    for (property, field) in [
        ("aircraftType", "t"),
        ("positionSource", "type"),
        ("squawk", "squawk"),
        ("emergency", "emergency"),
        ("category", "category"),
    ] {
        track.keep(property, text(&row[field]));
    }
    track.keep("onGround", Some(on_ground));
    let climb = first(["baro_rate", "geom_rate"]);
    track.keep("verticalRate", climb.map(|feet| feet * FOOT / 60.0));
    Some(track)
}

/// Changes the aircraft of an OpenSky `/api/states/all` answer into tracks. Their `source` is
/// `opensky`.
pub fn parse_opensky(answer: &Value) -> Vec<Track> {
    let rows = answer["states"].as_array();
    let time = number(&answer["time"]);
    rows.into_iter()
        .flatten()
        .filter_map(|row| opensky_row(row, time))
        .collect()
}

fn opensky_row(row: &Value, time: Option<f64>) -> Option<Track> {
    let id = row[0].as_str()?.to_lowercase();
    let position = (number(&row[6])?, number(&row[5])?);
    let callsign = text(&row[1]);
    let on_ground = row[8] == true;
    let mut track = Track::new(id.clone(), TrackKind::Aircraft, position);
    track.label = Some(callsign.unwrap_or(&id).to_owned().into());
    track.source = Some("opensky".into());
    track.heading = number(&row[10]);
    track.speed = number(&row[9]);
    let altitude = number(&row[7]).or(number(&row[13]));
    track.altitude = altitude.or(on_ground.then_some(0.0));
    let seen = number(&row[3]).or(number(&row[4])).or(time);
    track.updated_at = seen.map(|seconds| (seconds * 1000.0) as i64);
    track.keep("icao24", Some(id));
    track.keep("callsign", callsign);
    track.keep("originCountry", text(&row[2]));
    track.keep("squawk", text(&row[14]));
    track.keep("onGround", Some(on_ground));
    track.keep("verticalRate", number(&row[11]));
    track.keep("positionSource", number(&row[16]));
    track.keep("category", number(&row[17]));
    Some(track)
}

/// The altitude band of an aircraft.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AltitudeBand {
    Ground,
    /// Below 10,000 feet.
    Low,
    /// Up to 25,000 feet.
    Medium,
    High,
}

impl AltitudeBand {
    /// Every band, from the ground up.
    pub const ALL: [Self; 4] = [Self::Ground, Self::Low, Self::Medium, Self::High];

    /// The altitudes at which the medium and the high band start, in meters.
    pub const BREAKS: [f64; 2] = [10_000.0 * FOOT, 25_000.0 * FOOT];

    /// The band of a track. It is the ground when the feed gives that, and `None` when the altitude is not known.
    pub fn of(track: &Track) -> Option<Self> {
        if track.is("onGround") {
            return Some(Self::Ground);
        }
        let altitude = track.altitude?;
        let [medium, high] = Self::BREAKS;
        Some(match altitude {
            _ if altitude <= 0.0 => Self::Ground,
            _ if altitude < medium => Self::Low,
            _ if altitude < high => Self::Medium,
            _ => Self::High,
        })
    }
}

/// Whether an aircraft climbs, stays level or descends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VerticalTrend {
    Climbing,
    Level,
    Descending,
}

impl VerticalTrend {
    /// The vertical rate, in meters per second, above which an aircraft climbs or descends. It is 300 feet per
    /// minute.
    pub const LEVEL_RATE: f64 = 300.0 * FOOT / 60.0;

    /// The trend from the `verticalRate` that a reader keeps. It is `None` on the ground, or
    /// without a rate.
    pub fn of(track: &Track) -> Option<Self> {
        let rate = track.number("verticalRate").filter(|_| !track.is("onGround"))?;
        Some(match rate {
            _ if rate > Self::LEVEL_RATE => Self::Climbing,
            _ if rate < -Self::LEVEL_RATE => Self::Descending,
            _ => Self::Level,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const NOW: i64 = 1_763_640_000_000;

    /// Shaped as readsb's v2 APIs answer, with fictional aircraft.
    fn point() -> Value {
        json!({
            "ac": [
                {
                    "hex": "ABC123", "type": "adsb_icao", "flight": "TDV101  ", "r": "LN-TDV", "t": "B738",
                    "alt_baro": 36000, "alt_geom": 36725, "gs": 451.3, "track": 213.47, "baro_rate": -64,
                    "squawk": "2312", "emergency": "none", "category": "A3", "lat": 59.912345, "lon": 10.745678,
                    "seen_pos": 0.4, "seen": 0.1,
                },
                {
                    "hex": "~2a0b1c", "type": "tisb_other", "alt_baro": "ground", "gs": 12, "true_heading": 92.5,
                    "lat": 59.2, "lon": 10.9, "seen_pos": 2, "seen": 1,
                },
                { "hex": "abc456", "type": "mode_s", "flight": "TDV202  ", "alt_baro": 12000, "seen": 3.2 },
            ],
            "now": NOW,
        })
    }

    #[test]
    fn a_readsb_aircraft_is_read_into_si_units() {
        let tracks = parse_readsb(&point());
        assert_eq!(tracks.len(), 2, "one has no position");
        let track = &tracks[0];
        assert_eq!((track.id.as_ref(), track.position), ("abc123", (59.912345, 10.745678)));
        assert_eq!(track.label.as_deref(), Some("TDV101"));
        assert_eq!((track.heading, track.speed), (Some(213.47), Some(451.3 * KNOT)));
        assert_eq!(track.altitude, Some(36000.0 * FOOT));
        assert_eq!(track.updated_at, Some(NOW - 400));
        assert_eq!(
            Value::Object(track.properties.clone()),
            json!({
                "icao24": "abc123", "callsign": "TDV101", "registration": "LN-TDV", "aircraftType": "B738",
                "positionSource": "adsb_icao", "squawk": "2312", "emergency": "none", "category": "A3",
                "onGround": false, "verticalRate": -64.0 * FOOT / 60.0,
            })
        );
        let ground = &tracks[1];
        assert_eq!((ground.altitude, ground.heading), (Some(0.0), Some(92.5)));
        assert_eq!(ground.label.as_deref(), Some("~2a0b1c"));
        assert!(ground.is("onGround"));
    }

    #[test]
    fn the_file_readsb_writes_gives_its_time_in_seconds() {
        let tracks = parse_flights(&json!({
            "now": 1_763_640_000.5,
            "aircraft": [{ "hex": "abc789", "r": "LN-ABC", "flight": "   ", "alt_geom": 1000, "lat": 60.1, "lon": 11.1, "seen_pos": 1.5 }],
        }));
        assert_eq!(tracks[0].label.as_deref(), Some("LN-ABC"));
        assert_eq!(tracks[0].altitude, Some(1000.0 * FOOT));
        assert_eq!(tracks[0].updated_at, Some(NOW - 1000));
        for empty in [json!({ "ac": [], "now": 0 }), json!({ "ac": null }), json!({})] {
            assert!(parse_flights(&empty).is_empty());
        }
    }

    #[test]
    fn an_opensky_state_is_a_track() {
        let tracks = parse_flights(&json!({
            "time": 1_763_640_000,
            "states": [
                ["abc123", "TDV101  ", "Norway", 1_763_639_998, 1_763_639_999, 10.7457, 59.9123, 10972.8, false, 232.17,
                    213.47, -0.33, null, 11193.78, "2312", false, 0],
                ["abc456", "TDV202  ", "Norway", null, 1_763_639_990, null, null, 3657.6, false, 150.1, 90, 0, null, null, null, false, 0],
                ["abc789", "", "Sweden", null, 1_763_639_951, 18.06, 59.33, null, true, 5.2, 180, null, null, null, null, false, 0, 17],
            ],
        }));
        assert_eq!(tracks.len(), 2, "one has no position");
        assert_eq!(tracks[0].source.as_deref(), Some("opensky"));
        assert_eq!((tracks[0].altitude, tracks[0].speed), (Some(10972.8), Some(232.17)));
        assert_eq!(tracks[0].updated_at, Some(NOW - 2000));
        assert_eq!(tracks[0].text("originCountry"), Some("Norway"));
        // it stands, has no callsign and was placed when it was last heard
        assert_eq!(
            (tracks[1].altitude, tracks[1].label.as_deref()),
            (Some(0.0), Some("abc789"))
        );
        assert_eq!(
            (tracks[1].updated_at, tracks[1].number("category")),
            (Some(NOW - 49_000), Some(17.0))
        );
        assert!(parse_flights(&json!({ "time": 0, "states": null })).is_empty());
    }

    #[test]
    fn an_altitude_is_in_a_band_and_a_rate_is_a_trend() {
        let track = |altitude: Option<f64>, properties: Value| Track {
            altitude: altitude.map(|feet| feet * FOOT),
            properties: properties.as_object().expect("an object").clone(),
            ..Track::new("a", TrackKind::Aircraft, (0.0, 0.0))
        };
        for (feet, band) in [
            (Some(36_000.0), Some(AltitudeBand::High)),
            (Some(25_000.0), Some(AltitudeBand::High)),
            (Some(12_000.0), Some(AltitudeBand::Medium)),
            (Some(3_000.0), Some(AltitudeBand::Low)),
            (Some(0.0), Some(AltitudeBand::Ground)),
            (None, None),
        ] {
            assert_eq!(AltitudeBand::of(&track(feet, json!({}))), band);
        }
        assert_eq!(
            AltitudeBand::of(&track(Some(900.0), json!({ "onGround": true }))),
            Some(AltitudeBand::Ground)
        );
        for (properties, trend) in [
            (json!({ "verticalRate": 8 }), Some(VerticalTrend::Climbing)),
            (json!({ "verticalRate": -6 }), Some(VerticalTrend::Descending)),
            (json!({ "verticalRate": -0.3 }), Some(VerticalTrend::Level)),
            (json!({ "verticalRate": 8, "onGround": true }), None),
            (json!({}), None),
        ] {
            assert_eq!(VerticalTrend::of(&track(None, properties)), trend);
        }
    }
}
