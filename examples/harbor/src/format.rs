//! How the watch writes moments, positions, speeds and areas, and reads a position.

use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::{TrackKind, Zone, dates};
use sokkel_gpui_maps::{
    CoordinateFormat, DistanceUnit, Hemispheres, Position, format_bearing, format_coordinates, format_distance,
    parse_coordinates,
};
use sokkel_gpui_tracking::{FOOT, KNOT, Track, bearing, distance, parse_mgrs_center, to_mgrs};

use crate::data::{Coordinates, Degrees, Settings};

fn time(at: i64) -> String {
    let second = at.div_euclid(1000).rem_euclid(60);
    format!("{}:{second:02}", dates::clock_time(at, &Zone::utc()))
}

/// A simulated moment as the watch's clock says it: `18:42:10 UTC`.
pub fn clock(at: i64) -> String {
    format!("{} UTC", time(at))
}

/// A simulated moment with its day, for the log: `Nov 20, 18:42:10`.
pub fn stamp(at: i64) -> String {
    let (day, _) = dates::on_clock(at, &Zone::utc());
    format!("{}, {}", dates::short_day(day, "en-US"), time(at))
}

/// A position as the settings write it. Near a pole there is no grid reference.
pub fn position(at: Position, settings: &Settings) -> String {
    let format = match settings.degrees {
        Degrees::Decimal => CoordinateFormat::Decimal,
        Degrees::Dms => CoordinateFormat::Dms,
    };
    let reference = (settings.coordinates == Coordinates::Mgrs).then(|| to_mgrs(at, 5));
    let plain = || format_coordinates(at, format, &Hemispheres::default());
    reference.flatten().unwrap_or_else(plain)
}

/// A position read as latitude and longitude or as a grid reference, whichever it is.
pub fn read_position(text: &str) -> Option<Position> {
    parse_coordinates(text).or_else(|| parse_mgrs_center(text))
}

/// How far a position is from another and which way: `27.0 NM · 339°`.
pub fn bearing_from(from: Position, to: Position, unit: DistanceUnit) -> String {
    format!(
        "{} · {}",
        format_distance(distance(from, to), unit),
        format_bearing(bearing(from, to))
    )
}

/// A track's speed over ground in whole knots, as sea and air both say it.
pub fn speed(track: &Track) -> Option<String> {
    track.speed.map(|speed| format!("{} kn", (speed / KNOT).round()))
}

/// A track's altitude as a flight level: `FL310`.
pub fn flight_level(track: &Track) -> Option<String> {
    track
        .altitude
        .map(|meters| format!("FL{:03}", (meters / FOOT / 100.0).round()))
}

/// An aircraft's level, and a track's speed and heading, as one quiet line.
pub fn motion(track: &Track) -> Option<String> {
    let speed = speed(track);
    if speed.is_none() && track.altitude.is_none() {
        return None;
    }
    let level = flight_level(track).filter(|_| track.kind == TrackKind::Aircraft);
    let heading = track.heading.map(|heading| format!("{:03}°", heading.round() % 360.0));
    let parts = [level, speed, heading].into_iter().flatten();
    Some(parts.collect::<Vec<_>>().join(" · "))
}

/// An area in the square of the unit: `1,240 NM²`.
pub fn area(square_meters: f64, unit: DistanceUnit) -> String {
    let value = square_meters / unit.meters().powi(2);
    format!("{} {}²", locale_number(value.round()), unit.symbol())
}
