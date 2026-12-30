//! Satellites as tracks, calculated from their orbits. CelesTrak and Space-Track publish the mean
//! elements of an orbit as OMM, in JSON or in CSV. SGP4 calculates from them the position of the
//! satellite at any time. Thus one request for the elements gives the positions of a satellite for
//! days.
//!
//! The position of a satellite is the point below it, with its height above the WGS84 ellipsoid.

use std::f64::consts::TAU;
use std::sync::Arc;
use std::time::Duration;

use gpui::SharedString;
use serde_json::{Map, Value};
use sokkel_gpui::TrackKind;

use crate::geo::wrapped;
use crate::json::{instant, number, text};
use crate::{EARTH_RADIUS, Position, Track, bearing, distance};

/// One satellite and its orbit, from its elements.
#[derive(Clone)]
pub struct Satellite {
    /// The NORAD catalog number.
    pub id: SharedString,
    pub name: SharedString,
    /// The international designator, such as `1998-067A`.
    pub designator: Option<SharedString>,
    /// The time of the elements. A position far from this time is less accurate.
    pub epoch: i64,
    /// The time of one revolution.
    pub period: Duration,
    /// The angle between the orbit and the equator, in degrees.
    pub inclination: f64,
    pub eccentricity: f64,
    /// The epoch to the microsecond, in milliseconds.
    exact_epoch: f64,
    /// None for elements SGP4 refuses.
    orbit: Option<Arc<sgp4::Constants>>,
}

/// The position of a satellite at one time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SatellitePosition {
    /// The point below the satellite.
    pub position: Position,
    /// The height above the WGS84 ellipsoid, in meters.
    pub altitude: f64,
    /// The speed along the orbit, in meters per second.
    pub velocity: f64,
}

/// A number written as one or as text, as Space-Track and a CSV write it.
fn numeric(value: &Value) -> Option<f64> {
    let read = number(value).or_else(|| text(value)?.parse().ok());
    read.filter(|read| read.is_finite())
}

/// Reads the satellites of an OMM answer, which is an array of records or one record. The function
/// ignores a record without a catalog number, an epoch or one of the elements that SGP4 needs.
pub fn parse_omm(answer: &Value) -> Vec<Satellite> {
    match answer {
        Value::Array(rows) => rows.iter().filter_map(satellite).collect(),
        row => satellite(row).into_iter().collect(),
    }
}

fn satellite(omm: &Value) -> Option<Satellite> {
    let element = |name: &str| numeric(&omm[name]);
    let id = element("NORAD_CAT_ID")?.to_string();
    let epoch = instant(&omm["EPOCH"])?;
    let motion = element("MEAN_MOTION").filter(|motion| *motion > 0.0)?;
    let (inclination, eccentricity) = (element("INCLINATION")?, element("ECCENTRICITY")?);
    // SGP4 has no use for the rates of the mean motion, but elements without them are cut short
    element("MEAN_MOTION_DOT").and(element("MEAN_MOTION_DDOT"))?;
    let exact_epoch = epoch.as_microsecond() as f64 / 1000.0;
    let gravity = sgp4::WGS72;
    let orbit = sgp4::Orbit::from_kozai_elements(
        &gravity,
        inclination.to_radians(),
        element("RA_OF_ASC_NODE")?.to_radians(),
        eccentricity,
        element("ARG_OF_PERICENTER")?.to_radians(),
        element("MEAN_ANOMALY")?.to_radians(),
        motion * TAU / 1440.0,
    );
    let years = days_since_2000(exact_epoch) / 365.25;
    let drag = element("BSTAR")?;
    let constants = orbit
        .ok()
        .and_then(|orbit| sgp4::Constants::new(gravity, sgp4::iau_epoch_to_sidereal_time, years, drag, orbit).ok());
    Some(Satellite {
        name: text(&omm["OBJECT_NAME"]).unwrap_or(&id).to_owned().into(),
        id: id.into(),
        designator: text(&omm["OBJECT_ID"]).map(|text| text.to_owned().into()),
        epoch: epoch.as_millisecond(),
        period: Duration::try_from_secs_f64(86_400.0 / motion).ok()?,
        inclination,
        eccentricity,
        exact_epoch,
        orbit: constants.map(Arc::new),
    })
}

/// The fields of one CSV line: a field in quotes may hold commas, and a quote inside it is written twice.
fn csv_fields(line: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut quoted = false;
    let mut letters = line.chars().peekable();
    while let Some(letter) = letters.next() {
        let field = fields.last_mut().expect("a field");
        match letter {
            '"' if quoted && letters.next_if_eq(&'"').is_some() => field.push('"'),
            '"' => quoted = !quoted,
            ',' if !quoted => fields.push(String::new()),
            _ => field.push(letter),
        }
    }
    fields
}

/// Reads the satellites of an OMM answer in CSV: a line of field names, then a line for each satellite. The CSV has
/// the same data as the JSON at one third of the size, and CelesTrak asks its users to use it.
pub fn parse_omm_csv(csv: &str) -> Vec<Satellite> {
    let mut lines = csv.lines().filter(|line| !line.trim().is_empty()).map(csv_fields);
    let Some(names) = lines.next() else {
        return Vec::new();
    };
    let record = |fields: Vec<String>| {
        let named = names.iter().map(|name| name.trim().to_owned());
        Value::Object(named.zip(fields.into_iter().map(Value::from)).collect::<Map<_, _>>())
    };
    lines.filter_map(|fields| satellite(&record(fields))).collect()
}

/// The days from noon on 1 January 2000.
fn days_since_2000(at: f64) -> f64 {
    (at - 946_728_000_000.0) / 86_400_000.0
}

/// How far the Earth has turned under the stars, in radians.
fn sidereal(at: f64) -> f64 {
    let t = days_since_2000(at) / 36525.0;
    let seconds =
        -6.2e-6 * t.powi(3) + 0.093_104 * t.powi(2) + (876_600.0 * 3600.0 + 8_640_184.812_866) * t + 67_310.548_41;
    (seconds.to_radians() / 240.0).rem_euclid(TAU)
}

/// The position of a satellite at a time, in milliseconds since 1970. It is `None` when SGP4 gives
/// no position, for example for an orbit that has decayed.
pub fn satellite_position(satellite: &Satellite, at: i64) -> Option<SatellitePosition> {
    let minutes = (at as f64 - satellite.exact_epoch) / 60_000.0;
    let state = satellite
        .orbit
        .as_ref()?
        .propagate(sgp4::MinutesSinceEpoch(minutes))
        .ok()?;
    let [x, y, z] = state.position;
    // the ellipsoid's height and latitude, by going round until they agree
    let (axis, flattening) = (6378.137, 1.0 / 298.257_223_563);
    let squared = flattening * (2.0 - flattening);
    let out = x.hypot(y);
    let mut lat = z.atan2(out);
    let mut curve = 1.0;
    for _ in 0..20 {
        curve = 1.0 / (1.0 - squared * lat.sin().powi(2)).sqrt();
        lat = (z + axis * curve * squared * lat.sin()).atan2(out);
    }
    let altitude = (out / lat.cos() - axis * curve) * 1000.0;
    let lon = wrapped((y.atan2(x) - sidereal(at as f64)).to_degrees());
    let velocity = state.velocity.iter().map(|each| each * each).sum::<f64>().sqrt() * 1000.0;
    let known = [lat, lon, altitude, velocity].iter().all(|each| each.is_finite());
    known.then_some(SatellitePosition {
        position: (lat.to_degrees(), lon),
        altitude,
        velocity,
    })
}

/// How far ahead a satellite is placed again, in milliseconds, to read which way the point under it moves.
const AHEAD: i64 = 1000;

/// The satellites as tracks of the source `omm` at a time. The function ignores a satellite for
/// which SGP4 gives no position. The heading and the speed of a track are those of the point below
/// the satellite, over the ground. The speed along the orbit is the property `velocity`.
pub fn satellite_tracks(satellites: &[Satellite], at: i64) -> Vec<Track> {
    satellites
        .iter()
        .filter_map(|satellite| satellite_track(satellite, at))
        .collect()
}

fn satellite_track(satellite: &Satellite, at: i64) -> Option<Track> {
    let here = satellite_position(satellite, at)?;
    let mut track = Track::new(satellite.id.clone(), TrackKind::Satellite, here.position);
    track.label = Some(satellite.name.clone());
    track.source = Some("omm".into());
    track.altitude = Some(here.altitude);
    track.updated_at = Some(at);
    if let Some(next) = satellite_position(satellite, at + AHEAD) {
        let moved = distance(here.position, next.position);
        track.speed = Some(moved / (AHEAD as f64 / 1000.0));
        // a point that stands still, as under a geostationary satellite, heads nowhere
        track.heading = (moved > 1.0).then(|| bearing(here.position, next.position));
    }
    track.keep("catalogNumber", satellite.id.parse::<u64>().ok());
    track.keep("designator", satellite.designator.as_deref());
    track.keep("period", Some(satellite.period.as_secs_f64()));
    track.keep("inclination", Some(satellite.inclination));
    track.keep("eccentricity", Some(satellite.eccentricity));
    track.keep("epoch", Some(satellite.epoch));
    track.keep("velocity", Some(here.velocity));
    Some(track)
}

/// A path as lines that never cross the antimeridian. When two positions in sequence are more than
/// half the world apart in longitude, the line ends on one side. The next line starts on the other
/// side at the same latitude. Thus a map does not draw a line back across the full world.
pub fn split_at_antimeridian(path: &[Position]) -> Vec<Vec<Position>> {
    let mut lines = Vec::new();
    let mut line = Vec::<Position>::new();
    for &(lat, lon) in path {
        if let Some(&(last_lat, last_lon)) = line.last()
            && (lon - last_lon).abs() > 180.0
        {
            let side = if last_lon > 0.0 { 1.0 } else { -1.0 };
            // the position carried past the edge, so the crossing is found between the two
            let across = lon + side * 360.0 - last_lon;
            let share = if across == 0.0 {
                0.0
            } else {
                (side * 180.0 - last_lon) / across
            };
            let edge = last_lat + share * (lat - last_lat);
            line.push((edge, side * 180.0));
            lines.push(std::mem::replace(&mut line, vec![(edge, side * -180.0)]));
        }
        line.push((lat, lon));
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// The path over the ground of the point below a satellite, before and after a time, as lines split
/// at the antimeridian. The two paths meet at the position of the satellite at that time.
#[derive(Clone, Debug, PartialEq)]
pub struct GroundTrack {
    /// The past path, oldest first.
    pub past: Vec<Vec<Position>>,
    /// The future path.
    pub future: Vec<Vec<Position>>,
}

/// The ground track of a satellite around a time, with one revolution in each direction.
pub fn ground_track(satellite: &Satellite, at: i64) -> GroundTrack {
    ground_track_within(satellite, at, satellite.period, satellite.period)
}

/// The ground track of a satellite, for the time `before` and the time `after`, in steps of 1/180
/// of a revolution.
pub fn ground_track_within(satellite: &Satellite, at: i64, before: Duration, after: Duration) -> GroundTrack {
    let millis = |span: Duration| span.as_secs_f64() * 1000.0;
    let step = (millis(satellite.period) / 180.0).max(1000.0);
    let path = |from: f64, to: f64| {
        if to <= from {
            return Vec::new();
        }
        // a step that falls short of the end by a rounding error is the last one, not one before it
        let steps = ((to - from) / step - 1e-9).ceil().max(1.0) as usize;
        let times = (0..steps).map(|index| from + index as f64 * step).chain([to]);
        let places = times.filter_map(|time| satellite_position(satellite, time.round() as i64));
        split_at_antimeridian(&places.map(|place| place.position).collect::<Vec<_>>())
    };
    let at = at as f64;
    GroundTrack {
        past: path(at - millis(before), at),
        future: path(at, at + millis(after)),
    }
}

/// The distance along the ground from which a satellite at an altitude is in view, in meters from
/// the point below it. The limit is the place where the satellite is `elevation` degrees above the
/// horizon, and 0 is the horizon itself.
pub fn horizon_range(altitude: f64, elevation: f64) -> f64 {
    if !altitude.is_finite() || altitude <= 0.0 {
        return 0.0;
    }
    let tilt = elevation.clamp(0.0, 90.0).to_radians();
    let angle = (EARTH_RADIUS * tilt.cos() / (EARTH_RADIUS + altitude)).acos() - tilt;
    angle.max(0.0) * EARTH_RADIUS
}

/// The radius of the circle on the ground from which the satellite of a track is in view, in meters
/// from the point below it. The limit is the place where the satellite is `elevation` degrees above
/// the horizon. It is `None` for a track without a height.
pub fn footprint(track: &Track, elevation: f64) -> Option<f64> {
    let altitude = track.altitude.filter(|altitude| *altitude > 0.0)?;
    Some(horizon_range(altitude, elevation))
}

/// The catalog number of the International Space Station.
pub const STATION_ID: &str = "25544";

/// The position of the International Space Station as a track, from the answer of wheretheiss.at
/// (`/v1/satellites/25544`) or Open Notify (`/iss-now.json`). The first also gives the height and
/// the speed along the orbit. The second gives only the point.
pub fn parse_station_position(answer: &Value) -> Option<Track> {
    let (point, source) = match answer.get("iss_position") {
        Some(point) => (point, "open-notify"),
        None => (answer, "wheretheiss"),
    };
    let position = (numeric(&point["latitude"])?, numeric(&point["longitude"])?);
    if position.0.abs() > 90.0 || position.1.abs() > 180.0 {
        return None;
    }
    let unit = match text(&answer["units"]).unwrap_or("kilometers") {
        "kilometers" => Some(1000.0),
        "miles" => Some(1609.344),
        _ => None,
    };
    let measured = |name: &str| Some(number(&answer[name])? * unit?);
    let id = answer["id"].as_u64().map_or(STATION_ID.into(), |id| id.to_string());
    let catalog_number = id.parse::<u64>().ok();
    let mut track = Track::new(id, TrackKind::Satellite, position);
    track.label = Some("ISS".into());
    track.source = Some(source.into());
    track.altitude = measured("altitude");
    track.updated_at = number(&answer["timestamp"]).map(|seconds| (seconds * 1000.0) as i64);
    track.keep("catalogNumber", catalog_number);
    track.keep("velocity", measured("velocity").map(|hourly| hourly / 3600.0));
    track.keep("visibility", text(&answer["visibility"]));
    Some(track)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// 20 November 2026, 18:40 UTC.
    const AT: i64 = 1_795_200_000_000;

    /// The International Space Station's elements of 19 November 2026, as CelesTrak writes OMM in JSON.
    fn station() -> Value {
        json!({
            "OBJECT_NAME": "ISS (ZARYA)", "OBJECT_ID": "1998-067A", "EPOCH": "2026-11-19T20:23:51.209664",
            "MEAN_MOTION": 15.49496274, "ECCENTRICITY": 0.0007427, "INCLINATION": 51.6318, "RA_OF_ASC_NODE": 249.7702,
            "ARG_OF_PERICENTER": 44.2199, "MEAN_ANOMALY": 315.9382, "NORAD_CAT_ID": 25544, "BSTAR": 0.00021862,
            "MEAN_MOTION_DOT": 0.0001183, "MEAN_MOTION_DDOT": 0,
        })
    }

    /// An invented one on a sun-synchronous orbit, its numbers as text, as Space-Track writes them.
    fn polar() -> Value {
        json!({
            "OBJECT_NAME": "TIDEVANN 1", "OBJECT_ID": "2026-001A", "EPOCH": "2026-11-20T00:00:00.000000",
            "MEAN_MOTION": "14.19552000", "ECCENTRICITY": "0.0001200", "INCLINATION": "98.7400",
            "RA_OF_ASC_NODE": "30.0000", "ARG_OF_PERICENTER": "90.0000", "MEAN_ANOMALY": "270.0000",
            "NORAD_CAT_ID": "99001", "BSTAR": "0.00010000", "MEAN_MOTION_DOT": "0.00000100", "MEAN_MOTION_DDOT": "0",
        })
    }

    /// An invented geostationary one.
    fn stationary() -> Value {
        json!({
            "OBJECT_NAME": "TIDEVANN GEO", "EPOCH": "2026-11-20T00:00:00.000000", "MEAN_MOTION": 1.00273791,
            "ECCENTRICITY": 0.0002, "INCLINATION": 0.03, "RA_OF_ASC_NODE": 80, "ARG_OF_PERICENTER": 10,
            "MEAN_ANOMALY": 200, "NORAD_CAT_ID": 99002, "BSTAR": 0, "MEAN_MOTION_DOT": 0, "MEAN_MOTION_DDOT": 0,
        })
    }

    fn one(omm: Value) -> Satellite {
        parse_omm(&omm).pop().expect("a satellite")
    }

    fn with(field: &str, value: Value) -> Value {
        let mut omm = station();
        omm[field] = value;
        omm
    }

    #[track_caller]
    fn near(is: f64, wanted: f64, within: f64) {
        assert!((is - wanted).abs() <= within, "too far off");
    }

    #[test]
    fn elements_are_read_as_numbers_or_text() {
        let satellites = parse_omm(&json!([station(), polar()]));
        let [iss, polar] = &satellites[..] else {
            panic!("two satellites")
        };
        assert_eq!((iss.id.as_ref(), iss.name.as_ref()), ("25544", "ISS (ZARYA)"));
        assert_eq!(
            (iss.designator.as_deref(), iss.epoch),
            (Some("1998-067A"), 1_795_119_831_209)
        );
        near(iss.period.as_secs_f64(), 86_400.0 / 15.49496274, 1e-6);
        assert_eq!(
            (polar.id.as_ref(), polar.inclination, polar.eccentricity),
            ("99001", 98.74, 0.00012)
        );
        for broken in [
            with("NORAD_CAT_ID", Value::Null),
            with("BSTAR", Value::Null),
            with("MEAN_MOTION_DOT", Value::Null),
            with("EPOCH", "yesterday".into()),
            with("MEAN_MOTION", 0.into()),
            with("MEAN_MOTION", 1e-20.into()),
            with("INCLINATION", "steep".into()),
            Value::Null,
            "ISS".into(),
        ] {
            assert!(parse_omm(&json!([broken])).is_empty(), "{broken}");
        }
    }

    #[test]
    fn a_csv_holds_what_the_json_holds() {
        const HEAD: &str = "OBJECT_NAME,OBJECT_ID,EPOCH,MEAN_MOTION,ECCENTRICITY,INCLINATION,RA_OF_ASC_NODE,ARG_OF_PERICENTER,MEAN_ANOMALY,EPHEMERIS_TYPE,CLASSIFICATION_TYPE,NORAD_CAT_ID,ELEMENT_SET_NO,REV_AT_EPOCH,BSTAR,MEAN_MOTION_DOT,MEAN_MOTION_DDOT";
        const REST: &str = "1998-067A,2026-11-19T20:23:51.209664,15.49496274,.0007427,51.6318,249.7702,44.2199,315.9382,0,U,25544,999,59588,.21862E-3,.1183E-3,0";
        let csv =
            format!("{HEAD}\r\n\"TIDEVANN, \"\"ONE\"\"\",{REST}\r\n\r\nTIDEVANN 2,2026-003A,2026-11-20T00:00:00\r\n");
        let read = parse_omm_csv(&csv);
        assert_eq!(read.len(), 1, "one line is short");
        assert_eq!(read[0].name, "TIDEVANN, \"ONE\"");
        assert_eq!(
            satellite_position(&read[0], AT),
            satellite_position(&one(station()), AT)
        );
        assert!(parse_omm_csv("").is_empty() && parse_omm_csv(HEAD).is_empty());
    }

    #[test]
    fn the_station_is_where_a_public_service_placed_it() {
        let iss = one(station());
        for (seconds, lat, lon, kilometers) in [
            (1_795_200_000, 30.648077634711, 57.575888571708, 419.94096921863),
            (1_795_201_800, -49.624987879677, 145.56026369161, 439.50925252096),
            (1_795_203_600, 9.3908367864496, -102.38380480833, 414.04256320259),
            (1_795_207_200, -45.298695406309, 107.59385854695, 438.13647582832),
        ] {
            let place = satellite_position(&iss, seconds * 1000).expect("a place");
            near(place.position.0, lat, 5e-4);
            near(place.position.1, lon, 5e-4);
            near(place.altitude / 1000.0, kilometers, 0.05);
        }
        let speed = |omm| satellite_position(&one(omm), AT).expect("a place").velocity;
        near(speed(station()), 7663.35, 0.05);
        near(speed(stationary()), 3074.4, 0.5);
        // an epoch may name its zone
        for epoch in [
            "2026-11-19T20:23:51.209664z",
            "2026-11-19T21:23:51.209664+01:00",
            " 2026-11-19T20:23:51.209664 ",
        ] {
            let same = satellite_position(&one(with("EPOCH", epoch.into())), AT);
            assert_eq!(same, satellite_position(&iss, AT));
        }
        assert_eq!(satellite_position(&one(with("ECCENTRICITY", 1.5.into())), AT), None);
    }

    #[test]
    fn a_track_heads_the_way_the_point_under_it_moves() {
        let tracks = satellite_tracks(&[station(), polar(), stationary()].map(one), AT);
        let [iss, polar, still] = &tracks[..] else {
            panic!("three tracks")
        };
        // south-east, on the way down from 30 degrees north to 50 south half an hour later
        near(iss.heading.expect("a heading"), 136.4, 0.5);
        near(iss.speed.expect("a speed"), 6910.6, 0.5);
        near(iss.number("velocity").expect("a velocity"), 7663.35, 0.05);
        assert_eq!(
            (iss.kind, iss.number("catalogNumber")),
            (TrackKind::Satellite, Some(25544.0))
        );
        // against the Earth's turn: north by west on its way up
        near(polar.heading.expect("a heading"), 347.3, 0.5);
        assert_eq!(still.heading, None);
        assert!(still.speed.expect("a speed") < 1.0 && still.position.0.abs() < 0.05);
        near(still.altitude.expect("a height"), 35_790_000.0, 50_000.0);
    }

    #[test]
    fn a_path_is_split_where_it_crosses_the_antimeridian() {
        let crossing = 16.0 + 40.0 / 11.0;
        assert_eq!(
            split_at_antimeridian(&[
                (10.0, 170.0),
                (12.0, 178.0),
                (14.0, -178.0),
                (16.0, -170.0),
                (20.0, 179.0)
            ]),
            [
                vec![(10.0, 170.0), (12.0, 178.0), (13.0, 180.0)],
                vec![(13.0, -180.0), (14.0, -178.0), (16.0, -170.0), (crossing, -180.0)],
                vec![(crossing, 180.0), (20.0, 179.0)],
            ]
        );
        assert!(split_at_antimeridian(&[]).is_empty());
    }

    #[test]
    fn a_ground_track_is_a_revolution_each_way() {
        let iss = one(station());
        let track = ground_track(&iss, AT);
        let here = satellite_position(&iss, AT).expect("a place").position;
        assert_eq!(track.past.last().and_then(|line| line.last()), Some(&here));
        assert_eq!(track.future[0][0], here);
        // steps of a 180th, and the two ends a crossing adds
        for lines in [&track.past, &track.future] {
            assert_eq!(lines.concat().len(), 181 + 2 * (lines.len() - 1));
            let ends = lines
                .windows(2)
                .map(|pair| (pair[0].last().expect("an end").1, pair[1][0].1));
            assert!(ends.clone().all(|(end, start)| end.abs() == 180.0 && end == -start));
        }
        let short = ground_track_within(&iss, AT, Duration::ZERO, Duration::from_secs(70));
        assert!(short.past.is_empty());
        let end = satellite_position(&iss, AT + 70_000).expect("a place").position;
        assert_eq!((short.future.concat().len(), short.future[0].last()), (4, Some(&end)));
    }

    #[test]
    fn a_footprint_reaches_the_horizon() {
        // the service that placed the station gave its footprint as 4507 km across
        near(2.0 * horizon_range(419_940.0, 0.0), 4_507_163.0, 5000.0);
        assert!(horizon_range(419_940.0, 10.0) < horizon_range(419_940.0, 0.0));
        assert_eq!((horizon_range(419_940.0, 90.0), horizon_range(0.0, 0.0)), (0.0, 0.0));
        let track = &satellite_tracks(&[one(station())], AT)[0];
        near(footprint(track, 0.0).expect("a circle"), 2_253_600.0, 5000.0);
        assert_eq!(footprint(&Track::new("a", TrackKind::Satellite, (0.0, 0.0)), 0.0), None);
    }

    #[test]
    fn the_station_is_read_from_either_service() {
        let track = parse_station_position(&json!({
            "name": "iss", "id": 25544, "latitude": 30.6, "longitude": 57.5, "altitude": 420.0, "velocity": 27600.0,
            "visibility": "daylight", "timestamp": 1_795_200_000, "units": "kilometers",
        }))
        .expect("a position");
        assert_eq!((track.position, track.altitude), ((30.6, 57.5), Some(420_000.0)));
        near(track.number("velocity").expect("a velocity"), 7666.67, 0.01);
        assert_eq!(
            (track.updated_at, track.source.as_deref()),
            (Some(AT), Some("wheretheiss"))
        );
        let track = parse_station_position(&json!({
            "message": "success", "timestamp": 1_795_200_000, "iss_position": { "latitude": "30.6", "longitude": "57.5" },
        }))
        .expect("a position");
        assert_eq!(
            (track.id.as_ref(), track.altitude, track.source.as_deref()),
            ("25544", None, Some("open-notify"))
        );
        let far = json!({ "latitude": 91, "longitude": 0 });
        assert!(parse_station_position(&far).is_none() && parse_station_position(&json!({})).is_none());
    }
}
