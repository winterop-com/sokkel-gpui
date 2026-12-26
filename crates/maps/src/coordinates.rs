//! Writes a position and the scale of a map, and reads a typed position. The latitude is first, and
//! each value has the letter of its hemisphere. The format is decimal degrees, or degrees, minutes
//! and seconds.

use gpui::{App, SharedString};
use sokkel_gpui::{numbers::number_to, word};

use crate::{DistanceUnit, Position, geodesy::ENGLISH};

/// The format of a position: decimal degrees, or degrees, minutes and seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CoordinateFormat {
    #[default]
    Decimal,
    Dms,
}

/// The letters for the hemispheres of a position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hemispheres {
    pub north: SharedString,
    pub south: SharedString,
    pub east: SharedString,
    pub west: SharedString,
}

impl Hemispheres {
    /// The letters in the language of the app.
    pub fn said(cx: &App) -> Self {
        Self {
            north: word(cx, "mapCoordinates.north"),
            south: word(cx, "mapCoordinates.south"),
            east: word(cx, "mapCoordinates.east"),
            west: word(cx, "mapCoordinates.west"),
        }
    }
}

impl Default for Hemispheres {
    fn default() -> Self {
        Self {
            north: "N".into(),
            south: "S".into(),
            east: "E".into(),
            west: "W".into(),
        }
    }
}

fn dms(value: f64) -> String {
    let whole = value.abs();
    let mut deg = whole.floor();
    let mut min = ((whole - deg) * 60.0).floor();
    let mut sec = (((whole - deg) * 60.0 - min) * 60.0).round();
    if sec == 60.0 {
        sec = 0.0;
        min += 1.0;
    }
    if min == 60.0 {
        min = 0.0;
        deg += 1.0;
    }
    format!("{deg}° {min:02}′ {sec:02}″")
}

/// Writes a position with the latitude first, each value with its hemisphere:
/// `60.3913° N, 5.3221° E`. In degrees, minutes and seconds it is `60° 23′ 29″ N, 5° 19′ 20″ E`.
pub fn format_coordinates(at: Position, format: CoordinateFormat, hemispheres: &Hemispheres) -> String {
    format_coordinates_in(at, format, hemispheres, ENGLISH)
}

/// [`format_coordinates`] with the figures of a locale: `60,3913° N` in nb-NO. Degrees, minutes and
/// seconds are the same in every locale.
pub fn format_coordinates_in(
    (lat, lon): Position,
    format: CoordinateFormat,
    hemispheres: &Hemispheres,
    locale: &str,
) -> String {
    let lat_letter = if lat < 0.0 {
        &hemispheres.south
    } else {
        &hemispheres.north
    };
    let lon_letter = if lon < 0.0 {
        &hemispheres.west
    } else {
        &hemispheres.east
    };
    match format {
        CoordinateFormat::Dms => format!("{} {lat_letter}, {} {lon_letter}", dms(lat), dms(lon)),
        CoordinateFormat::Decimal => format!(
            "{}° {lat_letter}, {}° {lon_letter}",
            number_to(lat.abs(), 4..=4, locale),
            number_to(lon.abs(), 4..=4, locale)
        ),
    }
}

/// A round length for a scale bar of `max_meters` or less: 1, 2 or 5 times a power of ten.
///
/// The length is in `unit`, or in meters below one kilometer. The result is the length in meters,
/// its value in that measure, and whether the measure is meters.
pub fn round_scale(max_meters: f64, unit: DistanceUnit) -> (f64, f64, bool) {
    let small = unit == DistanceUnit::Km && max_meters < 1000.0;
    let per = if small { 1.0 } else { unit.meters() };
    let most = max_meters / per;
    if most.is_nan() || most <= 0.0 || !most.is_finite() {
        return (0.0, 0.0, small);
    }
    let power = 10f64.powf(most.log10().floor());
    let step = [5.0, 2.0, 1.0]
        .into_iter()
        .map(|each| each * power)
        .find(|each| *each <= most)
        .unwrap_or(power);
    (step * per, step, small)
}

/// The scale bar for a map on which `meters` is the distance of `pixels` across its center. It has
/// the longest round length that fits in `max_width`. The result is its width and its text
/// (`20 km`, `500 m`).
pub fn scale_bar(meters: f64, pixels: f64, unit: DistanceUnit, max_width: f64) -> Option<(f32, String)> {
    scale_bar_in(meters, pixels, unit, max_width, ENGLISH)
}

/// [`scale_bar`] with the figures of a locale.
pub fn scale_bar_in(
    meters: f64,
    pixels: f64,
    unit: DistanceUnit,
    max_width: f64,
    locale: &str,
) -> Option<(f32, String)> {
    if meters.is_nan() || pixels.is_nan() || meters <= 0.0 || pixels <= 0.0 {
        return None;
    }
    let per_pixel = meters / pixels;
    let (round, value, small) = round_scale(per_pixel * max_width, unit);
    if round == 0.0 {
        return None;
    }
    let symbol = if small { "m" } else { unit.symbol() };
    Some((
        (round / per_pixel).round() as f32,
        format!("{} {symbol}", number_to(value, 0..=3, locale)),
    ))
}

/// Reads a position with latitude, longitude in decimal degrees, as `(lat, lon)`: `60.39, 5.32`,
/// `-33.9 18.4`, `60.39 N, 5.32 E` or `60.39° N; 5.32° E`. It is the same as `parseCoordinates` of
/// sokkel-ui-maps.
///
/// It gives `None` for text that is not a position, for a latitude above 90 and for a longitude
/// above 180.
pub fn parse_coordinates(text: &str) -> Option<Position> {
    let parts = split_position(text.trim());
    let [lat, lon] = parts.as_slice() else {
        return None;
    };
    let lat = read_degrees(lat, 'N', 'S')?;
    let lon = read_degrees(lon, 'E', 'W')?;
    (lat.abs() <= 90.0 && lon.abs() <= 180.0).then_some((lat, lon))
}

/// The text cut at each comma or semicolon (and the spaces round it), and at spaces before a
/// number, empty pieces dropped.
fn split_position(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let starts_number = |at: usize| match chars.get(at) {
        Some(c) if c.is_ascii_digit() => true,
        Some('-' | '+') => chars.get(at + 1).is_some_and(char::is_ascii_digit),
        _ => false,
    };
    let mut parts = vec![String::new()];
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() || c == ',' || c == ';' {
            let mut end = i;
            while end < chars.len() && chars[end].is_whitespace() {
                end += 1;
            }
            if end < chars.len() && (chars[end] == ',' || chars[end] == ';') {
                end += 1;
                while end < chars.len() && chars[end].is_whitespace() {
                    end += 1;
                }
                parts.push(String::new());
                i = end;
                continue;
            }
            if end > i && starts_number(end) {
                parts.push(String::new());
                i = end;
                continue;
            }
        }
        parts.last_mut().expect("one part at least").push(c);
        i += 1;
    }
    parts.retain(|part| !part.is_empty());
    parts
}

/// A number of degrees, with a degree sign and a hemisphere letter after it if any: `positive`
/// keeps it, `negative` turns it south or west.
fn read_degrees(part: &str, positive: char, negative: char) -> Option<f64> {
    let digits_end = part
        .char_indices()
        .find(|&(at, c)| !(c.is_ascii_digit() || c == '.' || (at == 0 && (c == '-' || c == '+'))))
        .map_or(part.len(), |(at, _)| at);
    let (number, rest) = part.split_at(digits_end);
    // a sign, digits, and a point followed by digits if any
    let unsigned = number.trim_start_matches(['-', '+']);
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    if whole.is_empty() || (unsigned.contains('.') && fraction.is_empty()) || fraction.contains('.') {
        return None;
    }
    let value: f64 = number.parse().ok()?;
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('°').unwrap_or(rest).trim_start();
    let mut letters = rest.chars();
    match (letters.next(), letters.next()) {
        (None, _) => Some(value),
        (Some(letter), None) if letter.is_ascii_alphabetic() => {
            let letter = letter.to_ascii_uppercase();
            if letter == positive {
                Some(value)
            } else if letter == negative {
                Some(-value.abs())
            } else {
                None
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BERGEN: Position = (60.3913, 5.3221);

    #[test]
    fn positions_are_written_latitude_first() {
        let words = Hemispheres::default();
        assert_eq!(
            format_coordinates(BERGEN, CoordinateFormat::Decimal, &words),
            "60.3913° N, 5.3221° E"
        );
        assert_eq!(
            format_coordinates(BERGEN, CoordinateFormat::Dms, &words),
            "60° 23′ 29″ N, 5° 19′ 20″ E"
        );
        assert_eq!(
            format_coordinates((-33.9, -18.4), CoordinateFormat::Decimal, &words),
            "33.9000° S, 18.4000° W"
        );
        assert_eq!(
            format_coordinates_in(BERGEN, CoordinateFormat::Decimal, &words, "nb-NO"),
            "60,3913° N, 5,3221° E"
        );
        assert_eq!(
            format_coordinates((62.357_15, 0.0), CoordinateFormat::Decimal, &words),
            "62.3572° N, 0.0000° E",
            "a half goes up, as Intl writes it"
        );
    }

    #[test]
    fn a_scale_bar_is_a_round_length_that_fits() {
        assert_eq!(round_scale(870.0, DistanceUnit::Km), (500.0, 500.0, true));
        assert_eq!(round_scale(34_000.0, DistanceUnit::Km), (20_000.0, 20.0, false));
        assert_eq!(round_scale(0.0, DistanceUnit::Km).0, 0.0);
        // 100 m across 100 pixels: 96 m fits, 50 m drawn 50 wide
        assert_eq!(
            scale_bar(100.0, 100.0, DistanceUnit::Km, 96.0),
            Some((50.0, "50 m".into()))
        );
        assert_eq!(
            scale_bar(1_000_000.0, 100.0, DistanceUnit::Km, 96.0),
            Some((50.0, "500 km".into()))
        );
        assert_eq!(scale_bar(0.0, 100.0, DistanceUnit::Km, 96.0), None);
    }

    #[test]
    fn it_reads_the_web_s_positions() {
        assert_eq!(parse_coordinates("60.39, 5.32"), Some((60.39, 5.32)));
        assert_eq!(parse_coordinates("-33.9 18.4"), Some((-33.9, 18.4)));
        assert_eq!(parse_coordinates("60.39 N, 5.32 E"), Some((60.39, 5.32)));
        assert_eq!(parse_coordinates("60.39° N; 5.32° E"), Some((60.39, 5.32)));
        assert_eq!(parse_coordinates("33.9 S 18.4 W"), Some((-33.9, -18.4)));
        assert_eq!(parse_coordinates("  +60 ,  -5  "), Some((60.0, -5.0)));
        assert_eq!(parse_coordinates("60.39n,5.32e"), Some((60.39, 5.32)));
    }

    #[test]
    fn what_is_no_position_reads_as_nothing() {
        for text in [
            "",
            "60.39",
            "91, 5",
            "60, 181",
            "60.39 E, 5.32 N",
            "60.39 X, 5",
            "60., 5",
            ".5, 5",
            "1.2.3, 5",
            "60, 5, 7",
            "harbor",
            "60 NN, 5",
        ] {
            assert_eq!(parse_coordinates(text), None, "{text:?}");
        }
    }
}
