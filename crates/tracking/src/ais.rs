//! Vessels as tracks, decoded from AIS NMEA sentences (`VDM` from other vessels, `VDO` from the
//! receiving vessel itself). Any station can relay them: `!AIVDM` comes from a receiver on board,
//! and `!BSVDM` or `!ABVDM` from a base station on shore.
//!
//! The module decodes these messages:
//!
//! - position reports of class A (types 1, 2 and 3) and class B (type 18)
//! - static data of class A (type 5) and class B (type 24, parts A and B)
//!
//! From other types, it reads only the MMSI.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::LazyLock;
use std::time::Duration;

use gpui::SharedString;
use regex::Regex;
use sokkel_gpui::{TrackAffiliation, TrackKind};

use crate::{KNOT, Position, Track};

/// One NMEA sentence, before it is combined with the other fragments of its message.
#[derive(Clone, Debug, PartialEq)]
pub struct AisSentence {
    /// The talker and the sentence. The first two letters are the station that relays it (`AI` for
    /// a receiver on board, `BS` and `AB` for a base station). Then comes `VDM` for another vessel,
    /// or `VDO` for the receiving vessel itself.
    pub talker: String,
    pub fragments: u32,
    pub fragment: u32,
    /// The id that connects the fragments of one message. It is empty for a message of one
    /// sentence.
    pub sequence: String,
    /// The radio channel, `A` or `B`, or empty.
    pub channel: String,
    pub payload: String,
    /// The number of padding bits at the end of the payload.
    pub fill: usize,
}

/// A position report: class A (types 1, 2, 3) or class B (type 18).
#[derive(Clone, Debug, PartialEq)]
pub struct AisPosition {
    pub kind: u8,
    pub mmsi: u32,
    /// The navigation status (class A only). 0 is under way using engine, 1 is at anchor, 5 is moored, and 15 is not
    /// defined.
    pub status: Option<u8>,
    /// The speed over ground in knots.
    pub speed: Option<f64>,
    /// The course over ground in degrees.
    pub course: Option<f64>,
    /// The true heading in degrees.
    pub heading: Option<f64>,
    pub position: Option<Position>,
    /// Whether the error of the position is less than 10 m.
    pub accurate: bool,
    /// The second of the minute at which the report was made. It is 60 or more when not known.
    pub second: u8,
}

/// Static and voyage data, of class A (type 5) or class B (type 24). Class B sends its name and the other data in
/// separate messages.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AisStatic {
    pub kind: u8,
    pub mmsi: u32,
    pub name: Option<SharedString>,
    pub callsign: Option<SharedString>,
    /// The ship and cargo type. 30 is fishing, 36 is sailing and 37 is pleasure craft. The 60s are passenger, the 70s
    /// are cargo, and the 80s are tanker.
    pub ship_type: Option<u8>,
    pub imo: Option<u32>,
    pub destination: Option<SharedString>,
    /// The draught in meters.
    pub draught: Option<f64>,
    pub length: Option<u32>,
    pub beam: Option<u32>,
}

/// A decoded message.
#[derive(Clone, Debug, PartialEq)]
pub enum AisMessage {
    Position(AisPosition),
    Static(AisStatic),
    /// Any other type. Only its MMSI is known.
    Other {
        kind: u8,
        mmsi: u32,
    },
}

/// The NMEA checksum of the body of a sentence, as two hex digits. The body is the characters
/// between `!` and `*`.
pub fn ais_checksum(body: &str) -> String {
    format!("{:02X}", body.bytes().fold(0, |sum, byte| sum ^ byte))
}

/// Reads one line as an AIS sentence. The result is `None` when it is not one, or when its checksum
/// is wrong. The function ignores a tag block (`\s:station,c:1700000000*5A\`) or any other text
/// before the `!`.
pub fn parse_ais_sentence(line: &str) -> Option<AisSentence> {
    static PAYLOAD: LazyLock<Regex> = LazyLock::new(|| Regex::new("^[0-W`-w]*$").expect("a pattern"));
    static TALKER: LazyLock<Regex> = LazyLock::new(|| Regex::new("([A-Z]{2}VD[MO])$").expect("a pattern"));
    let (_, sentence) = line.split_once('!')?;
    let (body, sum) = sentence.trim().rsplit_once('*')?;
    if !sum.get(..2)?.eq_ignore_ascii_case(&ais_checksum(body)) {
        return None;
    }
    let fields = body.split(',').collect::<Vec<_>>();
    let [head, fragments, fragment, sequence, channel, payload, fill] = fields[..] else {
        return None;
    };
    let read = AisSentence {
        talker: TALKER.captures(head)?[1].to_owned(),
        fragments: fragments.parse().ok()?,
        fragment: fragment.parse().ok()?,
        sequence: sequence.into(),
        channel: channel.into(),
        payload: payload.into(),
        fill: fill.parse().ok()?,
    };
    let whole = (1..=read.fragments).contains(&read.fragment) && read.fill <= 5;
    (whole && PAYLOAD.is_match(payload)).then_some(read)
}

/// A payload's bits, six to a character. A field that runs past the end reads the bits that are there.
struct Bits(Vec<bool>);

impl Bits {
    fn new(payload: &str, fill: usize) -> Self {
        let mut bits = Vec::with_capacity(payload.len() * 6);
        for byte in payload.bytes() {
            let value = byte.saturating_sub(48);
            let value = if value > 40 { value - 8 } else { value };
            bits.extend((0..6).rev().map(|bit| value >> bit & 1 == 1));
        }
        bits.truncate(bits.len().saturating_sub(fill));
        Self(bits)
    }

    fn unsigned(&self, start: usize, width: usize) -> u32 {
        (start..start + width).fold(0, |value, at| {
            value << 1 | u32::from(self.0.get(at).copied().unwrap_or(false))
        })
    }

    fn signed(&self, start: usize, width: usize) -> i32 {
        let unused = 32 - width;
        ((self.unsigned(start, width) << unused) as i32) >> unused
    }

    /// Six-bit text up to its `@` padding, none when empty.
    fn text(&self, start: usize, width: usize) -> Option<SharedString> {
        let end = (start + width).min(self.0.len());
        let codes = (start..).step_by(6).take_while(|at| at + 6 <= end);
        let text = codes
            .map(|at| self.unsigned(at, 6) as u8)
            .map(|code| char::from(if code < 32 { code + 64 } else { code }))
            .take_while(|letter| *letter != '@')
            .collect::<String>();
        let text = text.trim_end();
        (!text.is_empty()).then(|| text.to_owned().into())
    }

    /// The report whose accuracy flag stands at `at`; both classes lay the fields around it out alike.
    fn position(&self, kind: u8, mmsi: u32, at: usize) -> AisPosition {
        let speed = self.unsigned(at - 10, 10);
        let lon = f64::from(self.signed(at + 1, 28)) / 600_000.0;
        let lat = f64::from(self.signed(at + 29, 27)) / 600_000.0;
        let course = self.unsigned(at + 56, 12);
        let heading = self.unsigned(at + 68, 9);
        AisPosition {
            kind,
            mmsi,
            status: (kind != 18).then(|| self.unsigned(38, 4) as u8),
            speed: (speed != 1023).then(|| f64::from(speed) / 10.0),
            course: (course < 3600).then(|| f64::from(course) / 10.0),
            heading: (heading < 360).then(|| heading.into()),
            position: (lon.abs() <= 180.0 && lat.abs() <= 90.0).then_some((lat, lon)),
            accurate: self.unsigned(at, 1) == 1,
            second: self.unsigned(at + 77, 6) as u8,
        }
    }

    /// Length and beam from the distances to bow, stern, port and starboard, each zero when not known.
    fn dimensions(&self, at: usize) -> [Option<u32>; 2] {
        let length = self.unsigned(at, 9) + self.unsigned(at + 9, 9);
        let beam = self.unsigned(at + 18, 6) + self.unsigned(at + 24, 6);
        [length, beam].map(|meters| (meters > 0).then_some(meters))
    }
}

/// Decodes the payload of a complete message. The result is `None` when the payload is too short to
/// contain its type and MMSI.
pub fn decode_ais_payload(payload: &str, fill: usize) -> Option<AisMessage> {
    let bits = Bits::new(payload, fill);
    let long = bits.0.len();
    if long < 38 {
        return None;
    }
    let (kind, mmsi) = (bits.unsigned(0, 6) as u8, bits.unsigned(8, 30));
    let known = AisStatic {
        kind,
        mmsi,
        ..AisStatic::default()
    };
    Some(match kind {
        1..=3 if long >= 149 => AisMessage::Position(bits.position(kind, mmsi, 60)),
        18 if long >= 139 => AisMessage::Position(bits.position(kind, mmsi, 56)),
        5 if long >= 420 => {
            let [length, beam] = bits.dimensions(240);
            let (imo, draught) = (bits.unsigned(40, 30), bits.unsigned(294, 8));
            AisMessage::Static(AisStatic {
                name: bits.text(112, 120),
                callsign: bits.text(70, 42),
                ship_type: Some(bits.unsigned(232, 8) as u8),
                imo: (imo != 0).then_some(imo),
                destination: bits.text(302, 120),
                draught: (draught != 0).then(|| f64::from(draught) / 10.0),
                length,
                beam,
                ..known
            })
        }
        24 if bits.unsigned(38, 2) == 0 => AisMessage::Static(AisStatic {
            name: bits.text(40, 120),
            ..known
        }),
        24 if bits.unsigned(38, 2) == 1 => {
            // an auxiliary craft (98XXXYYYY) gives its mother ship's MMSI where others give their size
            let auxiliary = mmsi / 10_000_000 == 98;
            let [length, beam] = if auxiliary { [None; 2] } else { bits.dimensions(132) };
            AisMessage::Static(AisStatic {
                callsign: bits.text(90, 42),
                ship_type: Some(bits.unsigned(40, 8) as u8),
                length,
                beam,
                ..known
            })
        }
        _ => AisMessage::Other { kind, mmsi },
    })
}

/// The class of a vessel's transponder, from the messages that it sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AisClass {
    A,
    B,
}

/// The data that the decoder has about one vessel, from all messages with its MMSI.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AisVessel {
    /// The static data that the vessel has sent until now.
    pub about: AisStatic,
    /// The last report of the vessel.
    pub report: Option<AisPosition>,
    pub class: Option<AisClass>,
    /// Whether this is the receiving vessel itself.
    pub own: bool,
    /// The last known position of the vessel.
    pub position: Option<Position>,
    pub status: Option<u8>,
    pub trail: Vec<Position>,
    pub updated_at: Option<i64>,
}

/// The fragments of a message that waits for the rest.
struct Waiting {
    payload: String,
    fragments: u32,
    since: i64,
}

/// Reads AIS lines when they arrive, and keeps every vessel by MMSI. Thus the later positions of a
/// vessel have the name from its static report. Use one decoder for each feed.
pub struct AisDecoder {
    trail: usize,
    patience: Duration,
    /// How long a vessel that is not heard is kept.
    keep: Option<Duration>,
    source: SharedString,
    classify: Option<Rc<dyn Fn(&Track) -> Option<TrackAffiliation>>>,
    vessels: BTreeMap<u32, AisVessel>,
    /// When each vessel was last heard.
    last: BTreeMap<u32, i64>,
    /// In the order they were first heard.
    heard: Vec<u32>,
    waiting: BTreeMap<String, Waiting>,
    /// When the vessels that were not heard last left.
    swept: Option<i64>,
}

impl Default for AisDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl AisDecoder {
    pub fn new() -> Self {
        Self {
            trail: 20,
            patience: Duration::from_secs(10),
            keep: Some(Duration::from_secs(24 * 60 * 60)),
            source: "ais".into(),
            classify: None,
            vessels: BTreeMap::new(),
            last: BTreeMap::new(),
            heard: Vec::new(),
            waiting: BTreeMap::new(),
            swept: None,
        }
    }

    /// Sets the time that the decoder keeps a vessel after its last message. The default is one
    /// day. In a feed of a busy sea, new vessels appear all the time. With `None`, the decoder
    /// keeps all vessels until [`AisDecoder::clear`].
    pub fn forget_after(mut self, age: impl Into<Option<Duration>>) -> Self {
        self.keep = age.into();
        self
    }

    /// Sets the number of past positions in the trail of a track. The default is 20.
    pub fn trail(mut self, positions: usize) -> Self {
        self.trail = positions;
        self
    }

    /// Sets the time that the fragments of a message wait for the other fragments. The default is
    /// 10 seconds.
    pub fn patience(mut self, patience: Duration) -> Self {
        self.patience = patience;
        self
    }

    /// Sets the source of the tracks. The default is `ais`.
    pub fn source(mut self, source: impl Into<SharedString>) -> Self {
        self.source = source.into();
        self
    }

    /// Gives the affiliation of each vessel from its MMSI, name, ship type and other data.
    pub fn classify(mut self, classify: impl Fn(&Track) -> Option<TrackAffiliation> + 'static) -> Self {
        self.classify = Some(Rc::new(classify));
        self
    }

    /// Reads one line, or many lines with newlines between them, and gives the tracks that changed.
    /// A position moves a vessel, and static data gives a new name to a vessel that already has a
    /// position. `at` is the time when the lines were received.
    pub fn push(&mut self, lines: &str, at: i64) -> Vec<Track> {
        self.forget(at);
        let mut changed = Vec::new();
        for line in lines.lines() {
            if let Some(mmsi) = self.read(line, at)
                && !changed.contains(&mmsi)
            {
                changed.push(mmsi);
            }
        }
        changed.into_iter().filter_map(|mmsi| self.track(mmsi)).collect()
    }

    /// All vessels that the decoder knows, by MMSI, with or without a position.
    pub fn vessels(&self) -> &BTreeMap<u32, AisVessel> {
        &self.vessels
    }

    /// All vessels with a position, as tracks, in the order of their first message.
    pub fn tracks(&self) -> Vec<Track> {
        self.heard.iter().filter_map(|mmsi| self.track(*mmsi)).collect()
    }

    /// Removes all vessels and all fragments.
    pub fn clear(&mut self) {
        self.vessels.clear();
        self.last.clear();
        self.heard.clear();
        self.waiting.clear();
        self.swept = None;
    }

    /// Forgets the vessels that were not heard for longer than they are kept. It looks at them all,
    /// so it does that once in a minute of the feed at most.
    fn forget(&mut self, at: i64) {
        let Some(keep) = self.keep.map(|keep| keep.as_millis() as i64) else {
            return;
        };
        if self
            .swept
            .is_some_and(|swept| at.saturating_sub(swept) < keep.min(60_000))
        {
            return;
        }
        self.swept = Some(at);
        self.last.retain(|_, heard| at.saturating_sub(*heard) <= keep);
        let last = &self.last;
        self.vessels.retain(|mmsi, _| last.contains_key(mmsi));
        self.heard.retain(|mmsi| last.contains_key(mmsi));
    }

    /// Reads a line and gives the vessel it tells of.
    fn read(&mut self, line: &str, at: i64) -> Option<u32> {
        let sentence = parse_ais_sentence(line)?;
        let own = sentence.talker.ends_with("VDO");
        let fill = sentence.fill;
        let payload = self.assemble(sentence, at)?;
        let message = decode_ais_payload(&payload, fill)?;
        let (AisMessage::Position(AisPosition { mmsi, .. })
        | AisMessage::Static(AisStatic { mmsi, .. })
        | AisMessage::Other { mmsi, .. }) = message;
        // a message that tells nothing of a vessel makes no vessel
        let tells = !matches!(message, AisMessage::Other { .. });
        if mmsi == 0 || !(tells || self.vessels.contains_key(&mmsi)) {
            return None;
        }
        self.last.insert(mmsi, at);
        let heard = &mut self.heard;
        let vessel = self.vessels.entry(mmsi).or_insert_with(|| {
            heard.push(mmsi);
            AisVessel::default()
        });
        vessel.own |= own;
        match message {
            AisMessage::Position(report) => {
                vessel.class = Some(if report.kind == 18 { AisClass::B } else { AisClass::A });
                vessel.status = report.status.or(vessel.status);
                if report.position.is_some() {
                    vessel.trail.extend(vessel.position);
                    let past = vessel.trail.len().saturating_sub(self.trail);
                    vessel.trail.drain(..past);
                    vessel.position = report.position;
                    vessel.updated_at = Some(at);
                }
                vessel.report = Some(report);
            }
            AisMessage::Static(said) => {
                vessel.class = Some(if said.kind == 5 { AisClass::A } else { AisClass::B });
                let before = std::mem::take(&mut vessel.about);
                vessel.about = AisStatic {
                    kind: said.kind,
                    mmsi,
                    name: said.name.or(before.name),
                    callsign: said.callsign.or(before.callsign),
                    ship_type: said.ship_type.or(before.ship_type),
                    imo: said.imo.or(before.imo),
                    destination: said.destination.or(before.destination),
                    draught: said.draught.or(before.draught),
                    length: said.length.or(before.length),
                    beam: said.beam.or(before.beam),
                };
            }
            AisMessage::Other { .. } => return None,
        }
        Some(mmsi)
    }

    /// The payload of the message a sentence completes, or none while it waits for more fragments.
    fn assemble(&mut self, sentence: AisSentence, at: i64) -> Option<String> {
        let patience = self.patience.as_millis() as i64;
        self.waiting.retain(|_, waiting| at - waiting.since <= patience);
        if sentence.fragments == 1 {
            return Some(sentence.payload);
        }
        let AisSentence {
            talker,
            channel,
            sequence,
            fragments,
            ..
        } = &sentence;
        let key = format!("{talker}:{channel}:{sequence}:{fragments}");
        let before = self.waiting.remove(&key);
        let (payload, since) = match before {
            _ if sentence.fragment == 1 => (sentence.payload, at),
            Some(before) if before.fragments + 1 == sentence.fragment => {
                (before.payload + &sentence.payload, before.since)
            }
            // a fragment out of order, or one whose start was missed, drops the message
            _ => return None,
        };
        if sentence.fragment == sentence.fragments {
            return Some(payload);
        }
        let waiting = Waiting {
            payload,
            fragments: sentence.fragment,
            since,
        };
        self.waiting.insert(key, waiting);
        None
    }

    /// The track of a vessel that has been placed.
    fn track(&self, mmsi: u32) -> Option<Track> {
        let vessel = self.vessels.get(&mmsi)?;
        let (about, report) = (&vessel.about, vessel.report.as_ref()?);
        let mut track = Track::new(mmsi.to_string(), TrackKind::Vessel, vessel.position?);
        track.label = about.name.clone().or(about.callsign.clone()).or(Some(track.id.clone()));
        track.source = Some(self.source.clone());
        track.heading = report.heading.or(report.course);
        track.speed = report.speed.map(|knots| knots * KNOT);
        track.trail = vessel.trail.clone();
        track.updated_at = vessel.updated_at;
        track.keep("mmsi", Some(mmsi));
        track.keep("name", about.name.as_deref());
        track.keep("callsign", about.callsign.as_deref());
        track.keep("shipType", about.ship_type);
        track.keep("imo", about.imo);
        track.keep("destination", about.destination.as_deref());
        track.keep("draught", about.draught);
        track.keep("length", about.length);
        track.keep("beam", about.beam);
        track.keep(
            "class",
            vessel.class.map(|class| if class == AisClass::A { "A" } else { "B" }),
        );
        track.keep("own", vessel.own.then_some(true));
        track.keep("course", report.course);
        track.keep("status", vessel.status);
        if let Some(affiliation) = self.classify.as_ref().and_then(|classify| classify(&track)) {
            track.affiliation = affiliation;
        }
        Some(track)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    // the sample sentences of the AIVDM/AIVDO protocol decoding reference that gpsd publishes
    const CLASS_A: &str = "!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5C";
    const UNDER_WAY: &str = "!AIVDM,1,1,,B,15NG6V0P01G?cFhE`R2IU?wn28R>,0*05";
    const CLASS_B: &str = "!AIVDM,1,1,,A,B52K>;h00Fc>jpUlNV@ikwpUoP06,0*4C";
    const STATIC_A: [&str; 2] = [
        "!AIVDM,2,1,1,A,55?MbV02;H;s<HtKR20EHE:0@T4@Dn2222222216L961O5Gf0NSQEp6ClRp8,0*1C",
        "!AIVDM,2,2,1,A,88888888880,2*25",
    ];
    const NAME_B: &str = "!AIVDM,1,1,,A,H42O55i18tMET00000000000000,2*6D";
    const TYPE_B: &str = "!AIVDM,1,1,,A,H42O55lti4hhhilD3nink000?050,0*40";

    /// A line with its checksum.
    fn signed(body: &str) -> String {
        format!("!{body}*{}", ais_checksum(body))
    }

    /// A class A report of a vessel at a point, as a transmitter packs it.
    fn report(mmsi: u32, (lat, lon): Position, knots: f64, course: f64) -> String {
        let coordinate = |degrees: f64| (degrees * 600_000.0).round() as i64;
        let fields: [(i64, usize); 16] = [
            (1, 6),
            (0, 2),
            (mmsi.into(), 30),
            (0, 4),
            (-128, 8),
            ((knots * 10.0).round() as i64, 10),
            (1, 1),
            (coordinate(lon), 28),
            (coordinate(lat), 27),
            ((course * 10.0).round() as i64, 12),
            (511, 9),
            (30, 6),
            (0, 2),
            (0, 3),
            (0, 1),
            (0, 19),
        ];
        let bits = fields
            .iter()
            .flat_map(|(value, width)| (0..*width).rev().map(move |bit| (value >> bit & 1) as u8))
            .collect::<Vec<_>>();
        let payload = bits
            .chunks(6)
            .map(|six| six.iter().fold(0, |value, bit| value << 1 | bit))
            .map(|value| char::from(if value < 40 { value + 48 } else { value + 56 }))
            .collect::<String>();
        signed(&format!("AIVDM,1,1,,A,{payload},0"))
    }

    fn decoded(line: &str) -> AisMessage {
        let sentence = parse_ais_sentence(line).expect("a sentence");
        decode_ais_payload(&sentence.payload, sentence.fill).expect("a message")
    }

    #[test]
    fn a_sentence_is_read_by_its_fields() {
        let read = parse_ais_sentence(CLASS_A).expect("a sentence");
        assert_eq!((read.talker.as_str(), read.channel.as_str()), ("AIVDM", "B"));
        assert_eq!((read.fragments, read.fragment, read.fill), (1, 1, 0));
        let read = parse_ais_sentence(STATIC_A[1]).expect("a sentence");
        assert_eq!(
            (read.fragments, read.fragment, read.sequence.as_str(), read.fill),
            (2, 2, "1", 2)
        );
        // behind a tag block, or a time
        for before in [r"\s:station,c:1700000000*00\", "2026-11-20T10:00:00Z "] {
            assert!(parse_ais_sentence(&format!("{before}{CLASS_A}\r")).is_some());
        }
    }

    #[test]
    fn what_is_no_sentence_is_refused() {
        for line in [
            String::new(),
            CLASS_A.replace("*5C", "*5D"),
            CLASS_A.replace("177KQJ", "177KQK"),
            CLASS_A.replace("*5C", ""),
            CLASS_A.replace("*5C", "*\u{e5}"),
            "$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47".into(),
            signed("GPGSV,1,1,,B,177KQJ,0"),
            signed("AIABK,1,1,,B,177KQJ,0"),
            signed("AIVDM,1,2,,B,177KQJ,0"),
        ] {
            assert!(parse_ais_sentence(&line).is_none(), "read a broken sentence");
        }
        for talker in ["AIVDO", "BSVDM", "ABVDM"] {
            let line = signed(&format!("{talker},1,1,,B,177KQJ,0"));
            assert_eq!(parse_ais_sentence(&line).expect("a sentence").talker, talker);
        }
    }

    #[test]
    fn reports_and_static_data_are_decoded() {
        assert_eq!(
            decoded(CLASS_A),
            AisMessage::Position(AisPosition {
                kind: 1,
                mmsi: 477_553_000,
                status: Some(5),
                speed: Some(0.0),
                course: Some(51.0),
                heading: Some(181.0),
                position: Some((28_549_700.0 / 600_000.0, -73_407_500.0 / 600_000.0)),
                accurate: false,
                second: 15,
            })
        );
        let AisMessage::Position(boat) = decoded(CLASS_B) else {
            panic!("a report")
        };
        assert_eq!((boat.kind, boat.mmsi, boat.second), (18, 338_087_471, 49));
        assert_eq!((boat.speed, boat.course), (Some(0.1), Some(79.6)));
        assert_eq!((boat.status, boat.heading), (None, None));
        let (lat, lon) = boat.position.expect("a position");
        assert!((lat - 40.68454).abs() < 1e-6 && (lon + 74.072132).abs() < 1e-6);
        assert_eq!(
            decoded(TYPE_B),
            AisMessage::Static(AisStatic {
                kind: 24,
                mmsi: 271_041_815,
                callsign: Some("TC6163".into()),
                ship_type: Some(60),
                length: Some(15),
                beam: Some(5),
                ..AisStatic::default()
            })
        );
    }

    #[test]
    fn a_value_that_is_not_available_is_left_out() {
        let AisMessage::Position(south) = decoded(&report(257_000_001, (-22.95, -43.21), 10.0, 90.0)) else {
            panic!("a report")
        };
        assert_eq!(south.position, Some((-22.95, -43.21)));
        let AisMessage::Position(nowhere) = decoded(&report(257_000_001, (91.0, 181.0), 102.3, 360.0)) else {
            panic!("a report")
        };
        assert_eq!(
            (nowhere.position, nowhere.speed, nowhere.course, nowhere.heading),
            (None, None, None, None)
        );
        assert_eq!(decode_ais_payload("15M6", 0), None);
        // type 4, a base station
        assert_eq!(
            decode_ais_payload("403sj1h000000000000000000000", 0),
            Some(AisMessage::Other {
                kind: 4,
                mmsi: 4_125_191
            })
        );
    }

    #[test]
    fn a_report_places_a_vessel() {
        let mut decoder = AisDecoder::new();
        let tracks = decoder.push(CLASS_A, 1000);
        let track = &tracks[0];
        assert_eq!(
            (track.id.as_ref(), track.label.as_deref()),
            ("477553000", Some("477553000"))
        );
        assert_eq!(
            (track.heading, track.speed, track.updated_at),
            (Some(181.0), Some(0.0), Some(1000))
        );
        assert_eq!(
            Value::Object(track.properties.clone()),
            json!({ "mmsi": 477_553_000, "class": "A", "course": 51.0, "status": 5 })
        );
        // by its course when it gives no heading
        let boat = &decoder.push(CLASS_B, 0)[0];
        assert_eq!((boat.heading, boat.text("class")), (Some(79.6), Some("B")));
        assert_eq!(boat.speed, Some(0.1 * KNOT));
    }

    #[test]
    fn static_data_names_a_vessel_before_or_after_it_is_placed() {
        let mut decoder = AisDecoder::new();
        assert!(decoder.push(&STATIC_A.join("\n"), 0).is_empty(), "it is nowhere yet");
        assert!(decoder.tracks().is_empty());
        let track = &decoder.push(&report(351_759_000, (40.6, -74.02), 12.3, 10.0), 5000)[0];
        assert_eq!(track.label.as_deref(), Some("EVER DIADEM"));
        assert_eq!(
            (track.text("callsign"), track.text("destination")),
            (Some("3FOF8"), Some("NEW YORK"))
        );
        assert_eq!(
            (track.number("imo"), track.number("draught")),
            (Some(9_134_270.0), Some(12.2))
        );
        assert_eq!(
            (track.number("length"), track.number("beam")),
            (Some(295.0), Some(32.0))
        );

        decoder.push(&report(271_041_815, (41.01, 28.98), 10.0, 90.0), 0);
        assert_eq!(decoder.push(NAME_B, 1)[0].label.as_deref(), Some("PROGUY"));
        let typed = &decoder.push(TYPE_B, 2)[0];
        assert_eq!(
            (typed.text("name"), typed.text("callsign")),
            (Some("PROGUY"), Some("TC6163"))
        );
        assert_eq!(typed.updated_at, Some(0), "it did not move");
    }

    #[test]
    fn a_message_needs_all_its_fragments_in_order_and_in_time() {
        let mut decoder = AisDecoder::new().patience(Duration::from_secs(1));
        decoder.push(&[STATIC_A[1], STATIC_A[0]].join("\n"), 0);
        decoder.push(STATIC_A[1], 5000);
        assert!(decoder.vessels().is_empty());
        // two channels do not mix
        let other = |line: &str| signed(&line[1..line.find('*').expect("a star")].replace(",1,A,", ",1,B,"));
        let lines = [
            STATIC_A[0].into(),
            other(STATIC_A[0]),
            STATIC_A[1].into(),
            other(STATIC_A[1]),
        ];
        decoder.push(&lines.join("\n"), 9000);
        assert_eq!(
            decoder.vessels()[&351_759_000].about.name.as_deref(),
            Some("EVER DIADEM")
        );
    }

    #[test]
    fn a_trail_is_as_long_as_told() {
        let mut decoder = AisDecoder::new().trail(2);
        for step in 0..4 {
            decoder.push(
                &report(257_000_001, (60.0, 5.0 + f64::from(step) / 100.0), 10.0, 90.0),
                0,
            );
        }
        assert_eq!(decoder.tracks()[0].trail, [(60.0, 5.01), (60.0, 5.02)]);
        let mut decoder = AisDecoder::new().trail(0);
        let lines = [5.0, 5.5].map(|lon| report(257_000_001, (60.0, lon), 10.0, 90.0));
        let changed = decoder.push(&lines.join("\r\n"), 0);
        assert_eq!(
            (changed.len(), changed[0].position.1),
            (1, 5.5),
            "once, as it last stood"
        );
        assert!(changed[0].trail.is_empty());
    }

    #[test]
    fn an_app_says_whose_a_vessel_is() {
        let cargo = |track: &Track| (track.number("shipType") == Some(70.0)).then_some(TrackAffiliation::Neutral);
        let mut decoder = AisDecoder::new().classify(cargo).source("harbor-receiver");
        decoder.push(&STATIC_A.join("\n"), 0);
        decoder.push(&report(351_759_000, (40.6, -74.0), 0.0, 0.0), 0);
        let own = UNDER_WAY[1..UNDER_WAY.len() - 3].replace("AIVDM", "AIVDO");
        decoder.push(&format!("garbage\n\n{}", signed(&own)), 0);
        let tracks = decoder.tracks();
        assert_eq!(tracks[0].affiliation, TrackAffiliation::Neutral);
        assert_eq!(tracks[1].affiliation, TrackAffiliation::Unknown);
        assert!(tracks[1].is("own") && !tracks[0].is("own"));
        assert_eq!(tracks[1].source.as_deref(), Some("harbor-receiver"));
        decoder.clear();
        assert!(decoder.vessels().is_empty());
    }

    #[test]
    fn a_vessel_not_heard_for_a_day_is_forgotten() {
        let mut decoder = AisDecoder::new();
        let day = 24 * 60 * 60 * 1000;
        decoder.push(&report(257_000_001, (59.0, 10.0), 5.0, 90.0), 0);
        decoder.push(&report(257_000_002, (59.0, 10.0), 5.0, 90.0), day / 2);
        assert_eq!(decoder.vessels().len(), 2);
        decoder.push(&report(257_000_003, (59.0, 10.0), 5.0, 90.0), day + 1000);
        let kept: Vec<u32> = decoder.vessels().keys().copied().collect();
        assert_eq!(kept, [257_000_002, 257_000_003]);
        assert_eq!(decoder.tracks().len(), 2);
    }

    #[test]
    fn a_message_that_tells_nothing_of_a_vessel_adds_none() {
        // a base station's report, from the same reference
        let mut decoder = AisDecoder::new();
        let line = signed("AIVDM,1,1,,A,403sj1h000000000000000000000,0");
        assert!(parse_ais_sentence(&line).is_some());
        decoder.push(&line, 0);
        assert!(decoder.vessels().is_empty());
    }
}
