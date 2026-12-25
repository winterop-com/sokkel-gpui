//! Distances, bearings and the lines between positions over the earth: the great circle on a
//! sphere of the earth's mean radius, and the rhumb line, which a straight stroke on a Mercator
//! map is.

use serde::{Deserialize, Serialize};

/// A latitude and a longitude, in degrees.
pub type Position = (f64, f64);

/// West, south, east and north, in degrees.
pub type MapBounds = [f64; 4];

/// The least bounds around some positions, the shorter way round the earth: when that is across the
/// date line, their east is past 180.
pub fn bounds_of(positions: impl IntoIterator<Item = Position>) -> Option<MapBounds> {
    joined_bounds(positions.into_iter().map(|(lat, lon)| [lon, lat, lon, lat]))
}

/// The bounds of one shape, whose longitudes run on past 180 rather than jump back.
pub(crate) fn shape_bounds(shape: impl IntoIterator<Item = Position>) -> Option<MapBounds> {
    shape.into_iter().fold(None, |all: Option<MapBounds>, (lat, lon)| {
        let [w, s, e, n] = all.unwrap_or([lon, lat, lon, lat]);
        Some([w.min(lon), s.min(lat), e.max(lon), n.max(lat)])
    })
}

/// The least bounds around others, the shorter way round the earth. What is not finite is left out.
pub(crate) fn joined_bounds(all: impl IntoIterator<Item = MapBounds>) -> Option<MapBounds> {
    let mut spans = Vec::new();
    let (mut south, mut north) = (f64::MAX, f64::MIN);
    for bounds in all.into_iter().filter(|all| all.iter().all(|side| side.is_finite())) {
        let [west, s, east, n] = bounds;
        (south, north) = (south.min(s), north.max(n));
        let start = if west.abs() <= 180.0 {
            west
        } else {
            wrap_longitude(west)
        };
        spans.push((start, start + across(west, east)));
    }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let past = spans.iter().map(|span| span.1).reduce(f64::max)?;
    // the widest stretch with nothing in it stays out
    let mut reached = past;
    let mut free = (0.0, -180.0, 180.0);
    for (west, east) in spans {
        let gap = west + 360.0 - reached;
        if gap > free.0 {
            free = (gap, west, reached);
        }
        reached = reached.max(east + 360.0);
    }
    Some([free.1, south, free.2, north])
}

/// How far east reaches from west, in degrees: past the date line when it is the lesser number, as
/// GeoJSON writes it.
pub(crate) fn across(west: f64, east: f64) -> f64 {
    let wide = east - west;
    // a hair less is no way round the earth
    let wide = if wide < -1e-9 { wide + 360.0 } else { wide };
    wide.clamp(0.0, 360.0)
}

/// A ring whose longitudes run on past 180 rather than jump back.
pub(crate) fn unbroken(ring: &mut [Position], near: Option<f64>) {
    // where the last one was given, and where it stands now
    let mut last = near.map(|near| (near, near));
    for (_, lon) in ring {
        let given = *lon;
        if let Some((before, at)) = last {
            // the edge of a box round the whole earth is no jump
            let round = (given - before).abs() == 360.0;
            *lon = if round { at + given - before } else { run_on(at, given) };
        }
        last = Some((given, *lon));
    }
}

/// The earth's mean radius in meters, which the great-circle formulas take as a sphere's.
pub const EARTH_RADIUS: f64 = 6_371_008.8;

/// A unit distances are written in: kilometers, statute miles or nautical miles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DistanceUnit {
    #[default]
    Km,
    Mi,
    Nmi,
}

impl DistanceUnit {
    /// How many meters one of the unit is.
    pub fn meters(self) -> f64 {
        match self {
            Self::Km => 1000.0,
            Self::Mi => 1609.344,
            Self::Nmi => 1852.0,
        }
    }

    /// How the unit is written after a number.
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Km => "km",
            Self::Mi => "mi",
            Self::Nmi => "NM",
        }
    }
}

/// A bearing brought into 0 up to but not including 360 degrees.
pub fn normalize_bearing(bearing: f64) -> f64 {
    let turned = bearing.rem_euclid(360.0);
    if turned >= 360.0 { 0.0 } else { turned }
}

/// A longitude brought into -180 to 180.
pub(crate) fn wrap_longitude(lon: f64) -> f64 {
    (lon + 180.0).rem_euclid(360.0) - 180.0
}

/// The great-circle distance between two positions, in meters, by the haversine formula.
pub fn distance(from: Position, to: Position) -> f64 {
    let (lat1, lon1) = (from.0.to_radians(), from.1.to_radians());
    let (lat2, lon2) = (to.0.to_radians(), to.1.to_radians());
    let h = ((lat2 - lat1) / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * ((lon2 - lon1) / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS * h.sqrt().min(1.0).asin()
}

/// The initial bearing from one position toward another along the great circle, in degrees from
/// north, 0 to 360.
pub fn bearing(from: Position, to: Position) -> f64 {
    let (lat1, lon1) = (from.0.to_radians(), from.1.to_radians());
    let (lat2, lon2) = (to.0.to_radians(), to.1.to_radians());
    let y = (lon2 - lon1).sin() * lat2.cos();
    let x = lat1.cos() * lat2.sin() - lat1.sin() * lat2.cos() * (lon2 - lon1).cos();
    normalize_bearing(y.atan2(x).to_degrees())
}

/// The position reached by going `meters` from a position on a bearing in degrees, along the great
/// circle.
pub fn destination(from: Position, heading: f64, meters: f64) -> Position {
    let (lat1, lon1) = (from.0.to_radians(), from.1.to_radians());
    let angle = meters / EARTH_RADIUS;
    let theta = heading.to_radians();
    let lat2 = (lat1.sin() * angle.cos() + lat1.cos() * angle.sin() * theta.cos()).asin();
    let lon2 = lon1 + (theta.sin() * angle.sin() * lat1.cos()).atan2(angle.cos() - lat1.sin() * lat2.sin());
    (lat2.to_degrees(), wrap_longitude(lon2.to_degrees()))
}

/// The great circle between two positions as `steps` + 1 positions, both ends included; its
/// longitudes run on past 180 rather than jump back, so a line across the antimeridian stays whole.
pub fn great_circle(from: Position, to: Position, steps: usize) -> Vec<Position> {
    let meters = distance(from, to);
    if meters == 0.0 || steps < 1 {
        return vec![from, to];
    }
    let (lat1, lon1) = (from.0.to_radians(), from.1.to_radians());
    let (lat2, lon2) = (to.0.to_radians(), to.1.to_radians());
    let angle = meters / EARTH_RADIUS;
    let mut line = vec![from];
    for step in 1..steps {
        let f = step as f64 / steps as f64;
        let a = ((1.0 - f) * angle).sin() / angle.sin();
        let b = (f * angle).sin() / angle.sin();
        let x = a * lat1.cos() * lon1.cos() + b * lat2.cos() * lon2.cos();
        let y = a * lat1.cos() * lon1.sin() + b * lat2.cos() * lon2.sin();
        let z = a * lat1.sin() + b * lat2.sin();
        line.push((z.atan2((x * x + y * y).sqrt()).to_degrees(), y.atan2(x).to_degrees()));
    }
    line.push(to);
    for index in 1..line.len() {
        let previous = line[index - 1].1;
        line[index].1 = run_on(previous, line[index].1);
    }
    line
}

/// A longitude moved by whole turns to within half a turn of `near`.
pub(crate) fn run_on(near: f64, lon: f64) -> f64 {
    if (lon - near).abs() < 180.0 {
        return lon;
    }
    near + (lon - near + 180.0).rem_euclid(360.0) - 180.0
}

/// How far north a latitude stands on a Mercator map, in radians of the stretched scale.
fn mercator_y(lat: f64) -> f64 {
    (std::f64::consts::FRAC_PI_4 + lat.to_radians() / 2.0).tan().ln()
}

/// The constant bearing from one position to another along the rhumb line, in degrees from north,
/// 0 to 360.
pub fn rhumb_bearing(from: Position, to: Position) -> f64 {
    let dy = mercator_y(to.0) - mercator_y(from.0);
    normalize_bearing(wrap_longitude(to.1 - from.1).to_radians().atan2(dy).to_degrees())
}

/// The distance along the rhumb line between two positions, in meters.
pub fn rhumb_distance(from: Position, to: Position) -> f64 {
    let d_lat = (to.0 - from.0).to_radians();
    let dy = mercator_y(to.0) - mercator_y(from.0);
    // along a parallel the stretch is the cosine of the latitude itself
    let q = if dy.abs() > 1e-12 {
        d_lat / dy
    } else {
        from.0.to_radians().cos()
    };
    let d_lon = wrap_longitude(to.1 - from.1).to_radians();
    (d_lat * d_lat + q * q * d_lon * d_lon).sqrt() * EARTH_RADIUS
}

/// The position halfway along the rhumb line between two positions: the middle of a straight
/// stroke on a Mercator map.
pub fn rhumb_middle(from: Position, to: Position) -> Position {
    let lon = from.1 + wrap_longitude(to.1 - from.1) / 2.0;
    let y = (mercator_y(from.0) + mercator_y(to.0)) / 2.0;
    (
        (2.0 * y.exp().atan() - std::f64::consts::FRAC_PI_2).to_degrees(),
        wrap_longitude(lon),
    )
}

/// The arc of a circle `meters` round a position, from one bearing clockwise to another, as
/// `steps` + 1 positions along it; from 0 to 360 it is the whole circle, closed. Its longitudes run
/// on from the middle's, so a circle across the antimeridian stays whole.
pub fn arc(center: Position, meters: f64, from: f64, to: f64, steps: usize) -> Vec<Position> {
    let sweep = to - from;
    (0..=steps)
        .map(|index| {
            let (lat, lon) = destination(center, from + sweep * index as f64 / steps.max(1) as f64, meters);
            (lat, run_on(center.1, lon))
        })
        .collect()
}

/// A number in en-US's way, with at most `digits` figures after the point and at least `least`,
/// its thousands grouped by commas: `1,250`, `2.5`.
pub(crate) fn group_number(value: f64, least: usize, digits: usize) -> String {
    let text = format!("{:.*}", digits, value.abs());
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let mut fraction = fraction.to_string();
    while fraction.len() > least && fraction.ends_with('0') {
        fraction.pop();
    }
    let mut grouped = String::new();
    for (index, c) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(c);
    }
    let sign = if value < 0.0 && text.chars().any(|c| c.is_ascii_digit() && c != '0') {
        "-"
    } else {
        ""
    };
    if fraction.is_empty() {
        format!("{sign}{grouped}")
    } else {
        format!("{sign}{grouped}.{fraction}")
    }
}

/// A distance written in a unit: three significant figures below 100, whole above (`4.27 km`,
/// `38.1 km`, `412 km`), and whole meters for less than a kilometer.
pub fn format_distance(meters: f64, unit: DistanceUnit) -> String {
    if unit == DistanceUnit::Km && meters < 1000.0 {
        return format!("{} m", group_number(meters, 0, 0));
    }
    let value = meters / unit.meters();
    let digits = if value < 10.0 {
        2
    } else if value < 100.0 {
        1
    } else {
        0
    };
    format!("{} {}", group_number(value, digits, digits), unit.symbol())
}

/// A bearing written as whole degrees, three digits wide: `047°`.
pub fn format_bearing(value: f64) -> String {
    format!("{:03}°", (normalize_bearing(value).round() as i64) % 360)
}

/// A ring's distance as it is written on the ring: in the unit with no more figures than it has
/// (`20 km`, `2.5 NM`), and whole meters under a kilometer.
pub fn ring_distance(meters: f64, unit: DistanceUnit) -> String {
    if unit == DistanceUnit::Km && meters < 1000.0 {
        return format!("{} m", group_number(meters, 0, 0));
    }
    format!("{} {}", group_number(meters / unit.meters(), 0, 2), unit.symbol())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_and_bearings_follow_the_great_circle() {
        let (oslo, bergen) = ((59.9139, 10.7522), (60.3913, 5.3221));
        assert!((distance(oslo, bergen) - 305_000.0).abs() < 2_000.0);
        assert!((bearing((0.0, 0.0), (1.0, 0.0)) - 0.0).abs() < 1e-9);
        assert!((bearing((0.0, 0.0), (0.0, 1.0)) - 90.0).abs() < 1e-9);
        let there = destination(oslo, 90.0, 10_000.0);
        assert!((distance(oslo, there) - 10_000.0).abs() < 1.0);
    }

    #[test]
    fn bounds_go_the_shorter_way_round() {
        assert_eq!(bounds_of([]), None);
        assert_eq!(
            bounds_of([(60.0, 5.0), (61.0, 4.0), (59.0, 6.5)]),
            Some([4.0, 59.0, 6.5, 61.0])
        );
        assert_eq!(bounds_of([(1.0, 179.0), (2.0, -179.0)]), Some([179.0, 1.0, 181.0, 2.0]));
        assert_eq!(bounds_of([(0.0, f64::NAN), (1.0, 5.27)]), Some([5.27, 1.0, 5.27, 1.0]));
        let hair = [5.27, 1.0, 5.27 - 1e-14, 1.0];
        assert_eq!(joined_bounds([hair]), Some([5.27, 1.0, 5.27, 1.0]));
        let fiji = [177.0, -20.0, -178.0, -12.0];
        assert_eq!(joined_bounds([fiji]), Some([177.0, -20.0, 182.0, -12.0]));
        let samoa = [-173.0, -14.0, -171.0, -13.0];
        assert_eq!(joined_bounds([samoa, fiji]), Some([177.0, -20.0, 189.0, -12.0]));
        let world = [-180.0, -90.0, 180.0, 90.0];
        assert_eq!(joined_bounds([fiji, world]), Some(world));
        // one that reaches round into where another begins
        let wide = [170.0, 0.0, 300.0, 1.0];
        assert_eq!(joined_bounds([[-175.0, 0.0, -170.0, 1.0], wide]), Some(wide));
    }

    #[test]
    fn a_ring_runs_on_across_the_date_line() {
        let mut ring = [(0.0, 177.0), (0.0, -178.0), (5.0, -178.0), (5.0, 177.0)];
        unbroken(&mut ring, None);
        assert_eq!(ring.map(|at| at.1), [177.0, 182.0, 182.0, 177.0]);
        let mut world = [(-90.0, -180.0), (-90.0, 180.0), (90.0, 180.0), (90.0, -180.0)];
        unbroken(&mut world, None);
        assert_eq!(world.map(|at| at.1), [-180.0, 180.0, 180.0, -180.0]);
    }

    #[test]
    fn a_great_circle_runs_across_the_antimeridian_whole() {
        let line = great_circle((10.0, 170.0), (10.0, -170.0), 4);
        assert_eq!(line.len(), 5);
        assert!(line.windows(2).all(|pair| (pair[1].1 - pair[0].1).abs() < 10.0));
        assert!((line[4].1 - 190.0).abs() < 1e-9);
    }

    #[test]
    fn the_rhumb_line_keeps_its_bearing() {
        assert!((rhumb_bearing((60.0, 5.0), (60.0, 6.0)) - 90.0).abs() < 1e-9);
        let along = rhumb_distance((60.0, 5.0), (60.0, 6.0));
        assert!((along - 55_597.0).abs() < 50.0);
        let middle = rhumb_middle((0.0, 0.0), (0.0, 10.0));
        assert!(middle.0.abs() < 1e-9 && (middle.1 - 5.0).abs() < 1e-9);
    }

    #[test]
    fn distances_are_written_as_the_web_writes_them() {
        assert_eq!(format_distance(420.0, DistanceUnit::Km), "420 m");
        assert_eq!(format_distance(4_270.0, DistanceUnit::Km), "4.27 km");
        assert_eq!(format_distance(38_100.0, DistanceUnit::Km), "38.1 km");
        assert_eq!(format_distance(235_400.0, DistanceUnit::Km), "235 km");
        assert_eq!(format_distance(1_234_000.0, DistanceUnit::Km), "1,234 km");
        assert_eq!(format_bearing(10.2), "010°");
        assert_eq!(format_bearing(359.7), "000°");
        assert_eq!(ring_distance(20_000.0, DistanceUnit::Km), "20 km");
        assert_eq!(ring_distance(4_630.0, DistanceUnit::Nmi), "2.5 NM");
        assert_eq!(ring_distance(500.0, DistanceUnit::Km), "500 m");
        assert_eq!(ring_distance(500.0, DistanceUnit::Mi), "0.31 mi");
    }
}
