//! The geodesy for a console. It has the distance, the bearing and the destination on a sphere with
//! the mean radius of the Earth. It also has positions as UTM and MGRS grid references on the WGS84
//! ellipsoid.
//!
//! UTM is the transverse Mercator projection by Kruger's series to the sixth order (Karney 2011).
//! In a zone, its error is much less than a millimeter. The zones have the exceptions of the grid.
//! 32V is wider in western Norway. 31X, 33X, 35X and 37X replace the even zones in Svalbard. The
//! grids cover 80 degrees south to 84 degrees north.

use std::sync::LazyLock;

use regex::Regex;

use crate::Position;

/// The mean radius of the Earth in meters (IUGG).
pub const EARTH_RADIUS: f64 = 6_371_008.8;

/// A longitude put into -180 up to 180.
pub(crate) fn wrapped(lon: f64) -> f64 {
    (lon + 540.0).rem_euclid(360.0) - 180.0
}

/// The great-circle distance between two points, in meters.
pub fn distance(from: Position, to: Position) -> f64 {
    let (from_lat, to_lat) = (from.0.to_radians(), to.0.to_radians());
    let turn = (to.1 - from.1).to_radians();
    let h = ((to_lat - from_lat) / 2.0).sin().powi(2) + from_lat.cos() * to_lat.cos() * (turn / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS * h.sqrt().min(1.0).asin()
}

/// The start bearing from one point to another along a great circle, in degrees from true north.
pub fn bearing(from: Position, to: Position) -> f64 {
    let (from_lat, to_lat) = (from.0.to_radians(), to.0.to_radians());
    let turn = (to.1 - from.1).to_radians();
    let y = turn.sin() * to_lat.cos();
    let x = from_lat.cos() * to_lat.sin() - from_lat.sin() * to_lat.cos() * turn.cos();
    y.atan2(x).to_degrees().rem_euclid(360.0)
}

/// The point on a great circle at a distance of `meters` from a point, on a bearing in degrees.
pub fn destination(from: Position, bearing: f64, meters: f64) -> Position {
    let along = meters / EARTH_RADIUS;
    let (lat, lon, bearing) = (from.0.to_radians(), from.1.to_radians(), bearing.to_radians());
    let there = lat.sin() * along.cos() + lat.cos() * along.sin() * bearing.cos();
    let turn = (bearing.sin() * along.sin() * lat.cos()).atan2(along.cos() - lat.sin() * there);
    (
        there.clamp(-1.0, 1.0).asin().to_degrees(),
        wrapped((lon + turn).to_degrees()),
    )
}

const FLATTENING: f64 = 1.0 / 298.257_223_563;
const K0: f64 = 0.9996;
const FALSE_EASTING: f64 = 500_000.0;
const FALSE_NORTHING: f64 = 10_000_000.0;
/// A square on the grid's letters is 100 km wide.
const SQUARE: f64 = 100_000.0;

/// The transverse Mercator series on WGS84.
struct Series {
    eccentricity: f64,
    /// Meters on the grid for one of the series' units.
    scale: f64,
    alpha: [f64; 6],
    beta: [f64; 6],
}

static SERIES: LazyLock<Series> = LazyLock::new(|| {
    let n = FLATTENING / (2.0 - FLATTENING);
    let [n2, n3, n4, n5, n6] = [2, 3, 4, 5, 6].map(|power| n.powi(power));
    Series {
        eccentricity: (FLATTENING * (2.0 - FLATTENING)).sqrt(),
        scale: K0 * (6_378_137.0 / (1.0 + n)) * (1.0 + n2 / 4.0 + n4 / 64.0 + n6 / 256.0),
        alpha: [
            n / 2.0 - (2.0 / 3.0) * n2 + (5.0 / 16.0) * n3 + (41.0 / 180.0) * n4 - (127.0 / 288.0) * n5
                + (7891.0 / 37800.0) * n6,
            (13.0 / 48.0) * n2 - (3.0 / 5.0) * n3 + (557.0 / 1440.0) * n4 + (281.0 / 630.0) * n5
                - (1_983_433.0 / 1_935_360.0) * n6,
            (61.0 / 240.0) * n3 - (103.0 / 140.0) * n4 + (15061.0 / 26880.0) * n5 + (167_603.0 / 181_440.0) * n6,
            (49561.0 / 161_280.0) * n4 - (179.0 / 168.0) * n5 + (6_601_661.0 / 7_257_600.0) * n6,
            (34729.0 / 80640.0) * n5 - (3_418_889.0 / 1_995_840.0) * n6,
            (212_378_941.0 / 319_334_400.0) * n6,
        ],
        beta: [
            n / 2.0 - (2.0 / 3.0) * n2 + (37.0 / 96.0) * n3 - (1.0 / 360.0) * n4 - (81.0 / 512.0) * n5
                + (96199.0 / 604_800.0) * n6,
            (1.0 / 48.0) * n2 + (1.0 / 15.0) * n3 - (437.0 / 1440.0) * n4 + (46.0 / 105.0) * n5
                - (1_118_711.0 / 3_870_720.0) * n6,
            (17.0 / 480.0) * n3 - (37.0 / 840.0) * n4 - (209.0 / 4480.0) * n5 + (5569.0 / 90720.0) * n6,
            (4397.0 / 161_280.0) * n4 - (11.0 / 504.0) * n5 - (830_251.0 / 7_257_600.0) * n6,
            (4583.0 / 161_280.0) * n5 - (108_847.0 / 3_991_680.0) * n6,
            (20_648_693.0 / 638_668_800.0) * n6,
        ],
    }
});

/// The latitude bands, 8 degrees each from 80 degrees south, X stretched to 84 degrees north.
const BANDS: &str = "CDEFGHJKLMNPQRSTUVWX";

/// A position on the UTM grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Utm {
    /// The zone, 1 to 60. Each is 6 degrees of longitude from 180 degrees west, with the exceptions in Norway and
    /// Svalbard.
    pub zone: u8,
    /// The latitude band, from C to X.
    pub band: char,
    /// The easting in meters. It is 500 000 on the central meridian of the zone.
    pub easting: f64,
    /// The northing in meters from the equator. In the southern hemisphere, it is from a line 10
    /// 000 km south of the equator.
    pub northing: f64,
}

impl Utm {
    /// Whether the position is in the southern hemisphere. Its bands are the letters before N.
    pub fn south(&self) -> bool {
        self.band < 'N'
    }
}

/// As people write it, to the meter: `32V 597190 6643097`.
impl std::fmt::Display for Utm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            zone,
            band,
            easting,
            northing,
        } = self;
        write!(f, "{zone}{band} {} {}", easting.floor(), northing.floor())
    }
}

/// The latitude band of a latitude. It is `None` outside the grid.
pub fn latitude_band(lat: f64) -> Option<char> {
    let band = (((lat + 80.0) / 8.0).floor() as usize).min(19);
    (-80.0..=84.0).contains(&lat).then(|| BANDS.as_bytes()[band] as char)
}

/// The UTM zone of a point, with the exceptions in western Norway and Svalbard.
pub fn utm_zone((lat, lon): Position) -> u8 {
    let lon = if lon == 180.0 { lon } else { wrapped(lon) };
    if (56.0..64.0).contains(&lat) && (3.0..12.0).contains(&lon) {
        return 32;
    }
    if (72.0..=84.0).contains(&lat) && (0.0..42.0).contains(&lon) {
        return match lon {
            ..9.0 => 31,
            ..21.0 => 33,
            ..33.0 => 35,
            _ => 37,
        };
    }
    (((lon + 180.0) / 6.0).floor() as u8 + 1).min(60)
}

/// The longitude in the middle of a zone.
fn meridian(zone: u8) -> f64 {
    (f64::from(zone) - 1.0) * 6.0 - 177.0
}

/// The tangent of the conformal latitude, from the latitude's own.
fn conformal(tan: f64) -> f64 {
    let e = SERIES.eccentricity;
    let secant = (1.0 + tan * tan).sqrt();
    let s = (e * (e * tan / secant).atanh()).sinh();
    tan * (1.0 + s * s).sqrt() - s * secant
}

/// A point on the UTM grid, in its own zone. It is `None` outside 80 degrees south to 84 degrees
/// north.
pub fn to_utm(point: Position) -> Option<Utm> {
    to_utm_in(point, utm_zone(point))
}

/// A point on the UTM grid, in the given zone.
pub fn to_utm_in((lat, lon): Position, zone: u8) -> Option<Utm> {
    let band = latitude_band(lat).filter(|_| lon.is_finite())?;
    let turn = (lon - meridian(zone)).to_radians();
    let tan = conformal(lat.to_radians().tan());
    let north = tan.atan2(turn.cos());
    let east = (turn.sin() / (tan * tan + turn.cos().powi(2)).sqrt()).asinh();
    let (mut x, mut y) = (east, north);
    for (at, alpha) in SERIES.alpha.iter().enumerate() {
        let j = 2.0 * (at as f64 + 1.0);
        y += alpha * (j * north).sin() * (j * east).cosh();
        x += alpha * (j * north).cos() * (j * east).sinh();
    }
    Some(Utm {
        zone,
        band,
        easting: SERIES.scale * x + FALSE_EASTING,
        northing: SERIES.scale * y + if lat < 0.0 { FALSE_NORTHING } else { 0.0 },
    })
}

/// Changes a UTM position into a point. Of the band, only the hemisphere is used.
pub fn from_utm(utm: Utm) -> Position {
    let y = (utm.northing - if utm.south() { FALSE_NORTHING } else { 0.0 }) / SERIES.scale;
    let x = (utm.easting - FALSE_EASTING) / SERIES.scale;
    let (mut north, mut east) = (y, x);
    for (at, beta) in SERIES.beta.iter().enumerate() {
        let j = 2.0 * (at as f64 + 1.0);
        north -= beta * (j * y).sin() * (j * x).cosh();
        east -= beta * (j * y).cos() * (j * x).sinh();
    }
    let wanted = north.sin() / (east.sinh().powi(2) + north.cos().powi(2)).sqrt();
    let rest = 1.0 - SERIES.eccentricity.powi(2);
    let mut tan = wanted;
    for _ in 0..10 {
        let here = conformal(tan);
        let step = ((wanted - here) / (1.0 + here * here).sqrt())
            * ((1.0 + rest * tan * tan) / (rest * (1.0 + tan * tan).sqrt()));
        tan += step;
        if step.abs() < 1e-12 {
            break;
        }
    }
    let lon = meridian(utm.zone) + east.sinh().atan2(north.cos()).to_degrees();
    (tan.atan().to_degrees(), wrapped(lon))
}

/// The column letters of the 100 km squares, repeating every three zones.
const COLUMNS: [&str; 3] = ["STUVWXYZ", "ABCDEFGH", "JKLMNPQR"];
/// The row letters of the 100 km squares, starting five letters on in even zones.
const ROWS: &str = "ABCDEFGHJKLMNPQRSTUV";
/// Less than a millimeter, so a point on a square's edge is not read into the square below it.
const EDGE: f64 = 1e-6;

/// How many letters on an even zone's rows start.
fn row_shift(zone: u8) -> usize {
    if zone.is_multiple_of(2) { 5 } else { 0 }
}

/// A point as an MGRS reference, such as `32V NM 97190 43097` to the meter with five digits for
/// each axis. Fewer digits give a larger square. A reference gives the south-west corner of its
/// square, so the function cuts digits and never rounds them. The result is `None` outside 80
/// degrees south to 84 degrees north.
pub fn to_mgrs(point: Position, digits: u8) -> Option<String> {
    let utm = to_utm(point)?;
    let places = digits.min(5) as usize;
    let (easting, northing) = (utm.easting + EDGE, utm.northing + EDGE);
    let columns = COLUMNS[utm.zone as usize % 3].as_bytes();
    let column = *columns.get(((easting / SQUARE) as usize).checked_sub(1)?)? as char;
    let row = ROWS.as_bytes()[((northing / SQUARE) as usize + row_shift(utm.zone)) % 20] as char;
    let mut reference = format!("{}{} {column}{row}", utm.zone, utm.band);
    if places > 0 {
        for meters in [easting, northing] {
            let within = (meters % SQUARE) as u32 / 10_u32.pow(5 - places as u32);
            reference.push_str(&format!(" {within:0places$}"));
        }
    }
    Some(reference)
}

/// Reads an MGRS reference as the south-west corner of its square, with or without spaces, and in
/// upper or lower case (`32VNM9719043097`). The result is `None` when the text is not a reference,
/// or when there is no such square.
pub fn parse_mgrs(text: &str) -> Option<Position> {
    square_of(text, 0.0)
}

/// Reads an MGRS reference as the center of its square.
pub fn parse_mgrs_center(text: &str) -> Option<Position> {
    square_of(text, 0.5)
}

fn square_of(text: &str, part: f64) -> Option<Position> {
    static REFERENCE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^([0-9]{1,2})([C-HJ-NP-X])([A-HJ-NP-Z])([A-HJ-NP-V])([0-9]{0,10})$").expect("a pattern")
    });
    let text = text.split_whitespace().collect::<String>().to_ascii_uppercase();
    let read = REFERENCE.captures(&text)?;
    let zone = read[1].parse::<u8>().ok().filter(|zone| (1..=60).contains(zone))?;
    let numbers = &read[5];
    if !numbers.len().is_multiple_of(2) {
        return None;
    }
    let column = COLUMNS[zone as usize % 3].find(&read[3])?;
    let (east, north) = numbers.split_at(numbers.len() / 2);
    let unit = 10_f64.powi(5 - east.len() as i32);
    let within = |digits: &str| (digits.parse::<f64>().unwrap_or(0.0) + part) * unit;
    let easting = (column as f64 + 1.0) * SQUARE + within(east);
    let row = (ROWS.find(&read[4])? + 20 - row_shift(zone)) % 20;
    let band = BANDS.find(&read[2])?;
    let south = -80.0 + band as f64 * 8.0;
    // the row letters repeat every 2 000 km: the band's southern edge says which repeat it is
    let edge = to_utm_in((south, meridian(zone)), zone)?;
    let least = ((edge.northing / SQUARE).floor() - 1.0) * SQUARE;
    let mut northing = row as f64 * SQUARE + within(north);
    while northing < least {
        northing += 2_000_000.0;
    }
    let point = from_utm(Utm {
        easting,
        northing,
        ..edge
    });
    // a square on a band's edge reaches a little past it; one far outside names no place in the band
    let top = if band == 19 { 84.0 } else { south + 8.0 };
    (south - 1.0..=top + 1.0).contains(&point.0).then_some(point)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// References from the NGA's GEOTRANS method as PROJ gives it, at the meter.
    const REFERENCES: [(Position, &str); 16] = [
        ((0.0, 0.0), "31N AA 66021 00000"),
        ((45.0, 3.0), "31T EK 00000 82950"),
        ((59.9139, 10.7522), "32V NM 97979 43118"),
        ((60.3913, 5.3221), "32V KN 97353 00648"),
        ((78.2232, 15.6356), "33X WG 14481 83357"),
        ((40.6892, -74.0445), "18T WL 80735 04695"),
        ((-33.8568, 151.2153), "56H LH 34900 52288"),
        ((-22.9519, -43.2105), "23K PQ 83476 60687"),
        ((-33.9249, 18.4241), "34H BH 61881 43182"),
        ((48.8584, 2.2945), "31U DQ 48252 11954"),
        ((35.6586, 139.7454), "54S UE 86437 46808"),
        ((51.4778, -0.0014), "30U YC 08220 07224"),
        ((47.6205, -122.3493), "10T ET 48894 74326"),
        ((77.0, 23.0), "35X LF 99627 50188"),
        ((55.7558, 37.6173), "37U DB 13224 79766"),
        ((-54.8, -68.3), "19F EV 45000 27239"),
    ];

    /// References from PROJ, to the tenth of a millimeter.
    const PLACED: [(Position, u8, f64, f64); 6] = [
        ((0.0, 0.0), 31, 166021.4431, 0.0),
        ((45.0, 3.0), 31, 500_000.0, 4982950.4002),
        ((59.9139, 10.7522), 32, 597979.9029, 6643118.9915),
        ((-33.8568, 151.2153), 56, 334900.5697, 6252288.7529),
        ((78.2232, 15.6356), 33, 514481.4849, 8683357.6562),
        ((-54.8, -68.3), 19, 545000.0534, 3927239.3813),
    ];

    #[track_caller]
    fn near(is: f64, wanted: f64, within: f64) {
        assert!((is - wanted).abs() <= within, "too far off");
    }

    /// A net of points over the grid.
    fn net(lat_step: f64, lon_step: f64) -> impl Iterator<Item = Position> {
        let lats = (0..).map(move |at| -79.5 + lat_step * f64::from(at));
        lats.take_while(|lat| *lat <= 83.5).flat_map(move |lat| {
            let lons = (0..).map(move |at| -179.0 + lon_step * f64::from(at));
            lons.take_while(|lon| *lon < 180.0).map(move |lon| (lat, lon))
        })
    }

    #[test]
    fn great_circles_measure_as_references_do() {
        near(distance((0.0, 0.0), (0.0, 1.0)), 111_195.08, 0.05);
        near(distance((0.0, 0.0), (1.0, 0.0)), 111_195.08, 0.05);
        // Paris to London, and the common worked example from Baghdad toward Osaka
        near(distance((48.8566, 2.3522), (51.5072, -0.1276)) / 1000.0, 343.9, 0.5);
        near(bearing((35.0, 45.0), (35.0, 135.0)), 60.16, 0.005);
        near(
            distance((0.0, 0.0), (0.0, 180.0)),
            std::f64::consts::PI * EARTH_RADIUS,
            0.001,
        );
        for (from, to, degrees) in [
            ((0.0, 0.0), (1.0, 0.0), 0.0),
            ((0.0, 0.0), (0.0, 1.0), 90.0),
            ((1.0, 0.0), (0.0, 0.0), 180.0),
            ((0.0, 1.0), (0.0, 0.0), 270.0),
        ] {
            near(bearing(from, to), degrees, 1e-9);
        }
    }

    #[test]
    fn a_destination_is_the_distance_away_on_the_bearing() {
        let from = (60.3913, 5.3221);
        let to = destination(from, 237.0, 54_321.0);
        near(distance(from, to), 54_321.0, 0.001);
        near(bearing(from, to), 237.0, 1e-6);
        near(destination((0.0, 179.5), 90.0, 111_195.08).1, -179.5, 1e-6);
    }

    #[test]
    fn zones_are_six_degrees_but_over_norway_and_svalbard() {
        for ((lat, lon), zone) in [
            ((0.0, -180.0), 1),
            ((0.0, -177.1), 1),
            ((0.0, 0.0), 31),
            ((0.0, 179.9), 60),
            ((0.0, 180.0), 60),
            ((60.0, 2.9), 31),
            ((60.0, 3.0), 32),
            ((56.0, 11.9), 32),
            ((55.9, 5.0), 31),
            ((64.0, 5.0), 31),
            ((78.0, 8.9), 31),
            ((78.0, 9.0), 33),
            ((78.0, 21.0), 35),
            ((78.0, 33.0), 37),
            ((78.0, 42.0), 38),
            ((71.9, 10.0), 32),
        ] {
            assert_eq!(utm_zone((lat, lon)), zone);
        }
        let bands = [-80.0, -0.1, 0.0, 59.9, 72.0, 84.0, 84.1, -80.1].map(latitude_band);
        let letters = ['C', 'M', 'N', 'V', 'X', 'X'].map(Some);
        assert_eq!(bands, [&letters[..], &[None, None]].concat()[..]);
    }

    #[test]
    fn a_point_is_placed_as_proj_does() {
        for (point, zone, easting, northing) in PLACED {
            let utm = to_utm(point).expect("within the grid");
            assert_eq!((utm.zone, utm.south()), (zone, point.0 < 0.0));
            near(utm.easting, easting, 0.0005);
            near(utm.northing, northing, 0.0005);
        }
        assert_eq!(
            to_utm((59.9139, 10.7522)).expect("on the grid").to_string(),
            "32V 597979 6643118"
        );
        assert!(to_utm((84.5, 0.0)).is_none() && to_utm((-80.5, 0.0)).is_none());
        assert_eq!(to_mgrs((89.0, 0.0), 5), None);
    }

    #[test]
    fn the_grid_leads_back_to_the_point() {
        for point in net(6.5, 13.7) {
            let back = from_utm(to_utm(point).expect("within the grid"));
            near(back.0, point.0, 5e-8);
            near(back.1, point.1, 5e-8);
        }
        // in a zone beside its own
        let back = from_utm(to_utm_in((60.0, 2.9), 32).expect("within the grid"));
        near(back.1, 2.9, 5e-9);
    }

    #[test]
    fn references_are_written_and_read() {
        for (point, reference) in REFERENCES {
            assert_eq!(to_mgrs(point, 5).as_deref(), Some(reference));
            assert!(distance(parse_mgrs(reference).expect("a reference"), point) < 1.5);
            // a corner on a zone's edge may fall in the zone beside it, the center does not
            let center = parse_mgrs_center(reference).expect("a reference");
            assert_eq!(to_mgrs(center, 5).as_deref(), Some(reference));
        }
        for point in net(4.9, 9.1) {
            let reference = to_mgrs(point, 5).expect("within the grid");
            assert!(distance(parse_mgrs(&reference).expect("a reference"), point) < 1.5);
        }
    }

    #[test]
    fn fewer_digits_name_a_larger_square() {
        let oslo = (59.9139, 10.7522);
        let written = [4, 3, 1, 0].map(|digits| to_mgrs(oslo, digits).expect("on the grid"));
        assert_eq!(written, ["32V NM 9797 4311", "32V NM 979 431", "32V NM 9 4", "32V NM"]);
        assert_eq!(parse_mgrs("32vnm9797943118"), parse_mgrs("32V NM 97979 43118"));
        // a 100 m square's center is about 71 m north-east of its corner
        let corner = parse_mgrs("32V NM 979 431").expect("a square");
        let center = parse_mgrs_center("32V NM 979 431").expect("a square");
        near(distance(corner, center), 70.7, 0.5);
        assert!((30.0..60.0).contains(&bearing(corner, center)));
    }

    #[test]
    fn what_is_no_reference_is_refused() {
        // an odd count of digits, no such zone, letters the grid leaves out, a column of another zone
        for text in [
            "",
            "hello",
            "32V NM 979 43",
            "61V NM 979 431",
            "32I NM 979 431",
            "32V NO 979 431",
            "32V AM 979 431",
        ] {
            assert!(parse_mgrs(text).is_none(), "read what is no reference");
        }
    }
}
