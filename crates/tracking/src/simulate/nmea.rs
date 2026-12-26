use gpui::SharedString;

use super::draw::whole;
use crate::{Position, ais_checksum};

/// Fields packed into bits, as a transponder packs them.
#[derive(Default)]
struct Packed(Vec<u8>);

impl Packed {
    /// A whole number, a negative one in two's complement.
    fn number(&mut self, value: f64, width: usize) {
        let value = whole(value) as i64;
        self.0.extend((0..width).rev().map(|bit| (value >> bit & 1) as u8));
    }

    /// Six-bit text, padded with `@` to its width; a letter it has no room for is a space.
    fn text(&mut self, text: &str, width: usize) {
        let codes = text
            .chars()
            .flat_map(char::to_uppercase)
            .map(|letter| match u32::from(letter) {
                code @ 64..=95 => code - 64,
                code @ 32..=63 => code,
                _ => 32,
            });
        let codes = codes.chain(std::iter::repeat(0)).take(width / 6);
        codes.for_each(|code| self.number(code.into(), 6));
    }

    /// The bits armored six to a character and wrapped in `!AIVDM` sentences, of 60 characters at
    /// most, with their checksums.
    fn sentences(mut self, sequence: u32) -> Vec<String> {
        let fill = (6 - self.0.len() % 6) % 6;
        self.0.resize(self.0.len() + fill, 0);
        let letters = self.0.chunks(6).map(|six| {
            let value = six.iter().fold(0, |value, bit| value << 1 | bit);
            char::from(if value < 40 { value + 48 } else { value + 56 })
        });
        let letters = letters.collect::<Vec<_>>();
        let parts = letters.chunks(60);
        let count = parts.len();
        let id = if count > 1 {
            (sequence % 10).to_string()
        } else {
            String::new()
        };
        let lines = parts.enumerate().map(|(at, part)| {
            let part = part.iter().collect::<String>();
            let fill = if at + 1 == count { fill } else { 0 };
            let body = format!("AIVDM,{count},{},{id},A,{part},{fill}", at + 1);
            format!("!{body}*{}", ais_checksum(&body))
        });
        lines.collect()
    }
}

/// The position and the motion that a vessel reports.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AisPositionReport {
    pub mmsi: u32,
    pub position: Position,
    /// The speed over ground, in knots.
    pub speed: f64,
    /// The course over ground, in degrees from true north.
    pub course: f64,
    /// The direction of the bow, in degrees from true north.
    pub heading: Option<f64>,
    /// The navigation status. 0 is under way, 1 is at anchor, 5 is moored, and 15 is not defined.
    pub status: u8,
    /// The second of the minute at which the position was measured.
    pub second: u8,
}

/// A class A position report (type 1) as one `!AIVDM` sentence.
pub fn encode_ais_position(report: &AisPositionReport) -> String {
    let mut bits = Packed::default();
    let (lat, lon) = report.position;
    let course = whole(report.course.rem_euclid(360.0) * 10.0) % 3600.0;
    let heading = report
        .heading
        .map_or(511.0, |heading| whole(heading.rem_euclid(360.0)) % 360.0);
    for (value, width) in [
        (1.0, 6),
        (0.0, 2),
        (report.mmsi.into(), 30),
        (report.status.into(), 4),
        (-128.0, 8),
        ((report.speed * 10.0).min(1022.0), 10),
        (1.0, 1),
        (lon * 600_000.0, 28),
        (lat * 600_000.0, 27),
        // a course that rounds up to north is written as north: 3600 says it is not known
        (course, 12),
        (heading, 9),
        ((report.second % 60).into(), 6),
        (0.0, 25),
    ] {
        bits.number(value, width);
    }
    bits.sentences(0).swap_remove(0)
}

/// The static data that a vessel reports.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AisStaticReport {
    pub mmsi: u32,
    pub imo: u32,
    pub callsign: SharedString,
    pub name: SharedString,
    /// The ITU ship type. 30 is fishing, 50 is pilot, 52 is tug, 55 is law enforcement, 60 is
    /// passenger, and 70 is cargo.
    pub ship_type: u8,
    /// The length in meters.
    pub length: u32,
    pub beam: u32,
    pub draught: f64,
    pub destination: SharedString,
}

/// Static and voyage data (type 5) as two `!AIVDM` sentences with one sequence id. With the id, a
/// receiver can identify the fragments of one message among other messages sent at the same time.
pub fn encode_ais_static(report: &AisStaticReport, sequence: u32) -> Vec<String> {
    let mut bits = Packed::default();
    let (length, beam) = (f64::from(report.length), f64::from(report.beam));
    let (bow, port) = (whole(length * 0.6), whole(beam / 2.0));
    bits.number(5.0, 6);
    bits.number(0.0, 2);
    bits.number(report.mmsi.into(), 30);
    bits.number(0.0, 2);
    bits.number(report.imo.into(), 30);
    bits.text(&report.callsign, 42);
    bits.text(&report.name, 120);
    bits.number(report.ship_type.into(), 8);
    for (value, width) in [
        (bow, 9),
        (length - bow, 9),
        (port, 6),
        (beam - port, 6),
        (1.0, 4),
        // no time of arrival: no month, no day, hour 24 and minute 60
        (0.0, 9),
        (24.0, 5),
        (60.0, 6),
        (report.draught * 10.0, 8),
    ] {
        bits.number(value, width);
    }
    bits.text(&report.destination, 120);
    bits.number(0.0, 2);
    bits.sentences(sequence)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AisMessage, decode_ais_payload, parse_ais_sentence};

    #[test]
    fn what_is_written_is_read_back() {
        let line = encode_ais_position(&AisPositionReport {
            mmsi: 257_000_001,
            position: (-22.95, -43.21),
            speed: 12.3,
            course: 359.97,
            heading: None,
            status: 5,
            second: 75,
        });
        let sentence = parse_ais_sentence(&line).expect("a sentence");
        let Some(AisMessage::Position(read)) = decode_ais_payload(&sentence.payload, sentence.fill) else {
            panic!("a report")
        };
        assert_eq!((read.position, read.speed), (Some((-22.95, -43.21)), Some(12.3)));
        assert_eq!(
            (read.course, read.heading, read.status, read.second),
            (Some(0.0), None, Some(5), 15)
        );

        let lines = encode_ais_static(
            &AisStaticReport {
                mmsi: 257_000_001,
                imo: 9_134_270,
                callsign: "LKAB1".into(),
                name: "Sea Glass \u{e5}".into(),
                ship_type: 70,
                length: 142,
                beam: 23,
                draught: 8.6,
                destination: "HARBOR".into(),
            },
            13,
        );
        let [first, second] = &lines[..] else {
            panic!("two sentences")
        };
        let (first, second) = (parse_ais_sentence(first), parse_ais_sentence(second));
        let (first, second) = (first.expect("a sentence"), second.expect("a sentence"));
        assert_eq!((first.sequence.as_str(), first.fill), ("3", 0));
        let Some(AisMessage::Static(read)) = decode_ais_payload(&(first.payload + &second.payload), second.fill) else {
            panic!("static data")
        };
        assert_eq!(
            (read.name.as_deref(), read.callsign.as_deref()),
            (Some("SEA GLASS"), Some("LKAB1"))
        );
        assert_eq!(
            (read.length, read.beam, read.draught, read.imo),
            (Some(142), Some(23), Some(8.6), Some(9_134_270))
        );
    }
}
