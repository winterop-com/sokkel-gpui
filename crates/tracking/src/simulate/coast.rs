//! A simulated coast. It has three harbors, the watch's own vessels and aircraft on their routes,
//! and contacts without end. A contact appears, gets a classification, becomes silent and
//! disappears.
//!
//! The picture is read as an app reads its feeds. The reports of the vessels are written as AIS
//! sentences and decoded. The aircraft are written as a readsb answer and parsed. The radars stay
//! at their positions.

use std::collections::{BTreeMap, HashMap};

use gpui::SharedString;
use serde_json::{Value, json};
use sokkel_gpui::{TrackAffiliation, TrackKind};

use super::draw::{numbered, round, whole};
use super::{AisPositionReport, AisStaticReport, HOUR, MINUTE, encode_ais_position, encode_ais_static};
use crate::{AisDecoder, KNOT, Position, Track, bearing, destination, distance, parse_flights};

/// The start time for the coast's routes and contacts. It is 17:00 UTC on 20 November 2026, so that
/// a night watch follows.
pub const COAST_EPOCH: i64 = 1_795_194_000_000;

/// The center of the monitored waters: the three harbors and the sea west of them.
pub const COAST_CENTER: Position = (60.85, 4.6);

const HARBOR: Position = (60.4, 5.27);
const JUNIPER: Position = (59.0, 5.62);
const LARKSPUR: Position = (62.48, 6.05);

/// The three harbors on the coast.
pub const COAST_HARBORS: [(&str, Position); 3] = [("harbor", HARBOR), ("juniper", JUNIPER), ("larkspur", LARKSPUR)];

/// The position and the motion of an object at a time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoastMotion {
    pub position: Position,
    /// The heading in degrees from true north.
    pub heading: f64,
    /// The speed in knots.
    pub speed: f64,
    /// The altitude in feet, for an aircraft.
    pub altitude: Option<f64>,
}

/// How a contact moves.
#[derive(Clone, Debug, PartialEq)]
enum Going {
    /// Round and round these points, from a share of the way round.
    Loop(&'static [Position], f64),
    /// Straight on from a point, on a course, since a moment.
    Course(Position, f64, i64),
    Standing(Position),
}

/// The feed that reports a contact.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CoastFeed {
    Ais,
    Adsb,
    Radar,
}

/// One contact of the watch: what it is, the feed that reports it, its times, and its motion.
#[derive(Clone, Debug, PartialEq)]
pub struct CoastContact {
    /// The id of the track, as its feed gives it: the MMSI of a vessel, the address of an aircraft.
    pub id: SharedString,
    pub feed: CoastFeed,
    pub kind: TrackKind,
    pub name: SharedString,
    pub callsign: SharedString,
    /// The static data that a vessel reports.
    pub vessel: Option<AisStaticReport>,
    /// The time of the first report. It is `None` for a contact that is always there.
    pub start: Option<i64>,
    /// The time when the reports stop before the contact leaves. The contact then becomes stale,
    /// and later lost.
    pub silent: Option<i64>,
    /// The time when the contact is no longer in the picture: it left the area, or it was lost a
    /// long time ago.
    pub end: Option<i64>,
    /// The time when a vessel first sends the data with its name. Before that, its name is its
    /// MMSI.
    pub named_at: Option<i64>,
    /// The affiliation over time, from the classification of the watch.
    pub affiliations: Vec<(i64, TrackAffiliation)>,
    going: Going,
    speed: f64,
    altitude: Option<f64>,
}

impl CoastContact {
    /// The position and the motion of the contact at a time.
    pub fn motion(&self, at: i64) -> CoastMotion {
        let sailed = |since: i64| self.speed * KNOT / 1000.0 * (at - since) as f64;
        let (position, heading) = match &self.going {
            Going::Standing(position) => (*position, 0.0),
            Going::Course(from, way, since) => (destination(*from, *way, sailed(*since).max(0.0)), *way),
            Going::Loop(points, share) => {
                let legs = (0..points.len()).map(|leg| (points[leg], points[(leg + 1) % points.len()]));
                let total = legs.clone().map(|(from, to)| distance(from, to)).sum::<f64>();
                let mut left = (share * total + sailed(COAST_EPOCH)).rem_euclid(total);
                let mut found = (points[0], 0.0);
                for (from, to) in legs {
                    let length = distance(from, to);
                    if left <= length {
                        let way = bearing(from, to);
                        found = (destination(from, way, left), way);
                        break;
                    }
                    left -= length;
                }
                found
            }
        };
        CoastMotion {
            position,
            heading,
            speed: self.speed,
            altitude: self.altitude,
        }
    }

    /// The time of the last report: when the reports stop, or when the contact leaves.
    pub fn last_heard(&self) -> Option<i64> {
        self.silent.or(self.end)
    }

    /// Its affiliation as the watch's classification has it at a moment.
    fn scheduled(&self, at: i64) -> TrackAffiliation {
        let by_then = self.affiliations.iter().rfind(|(since, _)| *since <= at);
        by_then.unwrap_or(&self.affiliations[0]).1
    }

    /// The affiliation of the contact at a time: the last judgment up to that time, or that of the
    /// classification.
    pub fn affiliation(&self, at: i64, judgments: &[CoastJudgment]) -> TrackAffiliation {
        let made = judgments
            .iter()
            .filter(|judgment| judgment.track == self.id && judgment.at <= at);
        made.max_by_key(|judgment| judgment.at)
            .map_or_else(|| self.scheduled(at), |judgment| judgment.affiliation)
    }

    /// The name of the contact at a time. Before the contact sends its name, it is the MMSI.
    pub fn name(&self, at: i64) -> SharedString {
        match self.feed == CoastFeed::Ais && self.named_at.is_some_and(|named| at < named) {
            true => self.id.clone(),
            false => self.name.clone(),
        }
    }
}

/// An affiliation that a person on watch sets, from a given time.
#[derive(Clone, Debug, PartialEq)]
pub struct CoastJudgment {
    /// The id of the track.
    pub track: SharedString,
    pub affiliation: TrackAffiliation,
    pub at: i64,
}

/// The watch's own and the regular traffic: always there, going round their routes.
fn regulars() -> Vec<CoastContact> {
    use TrackAffiliation::{Friend, Neutral};
    let always = |id: &str, feed, name: &str, callsign: &str, affiliation, going, speed| CoastContact {
        id: id.to_owned().into(),
        feed,
        kind: match feed {
            CoastFeed::Ais => TrackKind::Vessel,
            CoastFeed::Adsb => TrackKind::Aircraft,
            CoastFeed::Radar => TrackKind::Sensor,
        },
        name: name.to_owned().into(),
        callsign: callsign.to_owned().into(),
        vessel: None,
        start: None,
        silent: None,
        end: None,
        named_at: None,
        affiliations: vec![(i64::MIN, affiliation)],
        going,
        speed,
        altitude: None,
    };
    let vessel = |mmsi: u32,
                  name,
                  callsign,
                  affiliation,
                  ship_type,
                  bound: &'static str,
                  size: (u32, u32, f64),
                  going,
                  speed| {
        let mut contact = always(
            &mmsi.to_string(),
            CoastFeed::Ais,
            name,
            callsign,
            affiliation,
            going,
            speed,
        );
        contact.vessel = Some(AisStaticReport {
            mmsi,
            imo: 0,
            callsign: contact.callsign.clone(),
            name: contact.name.clone(),
            ship_type,
            length: size.0,
            beam: size.1,
            draught: size.2,
            destination: bound.into(),
        });
        contact
    };
    let aircraft = |id, name, callsign, affiliation, going, speed, altitude| CoastContact {
        altitude: Some(altitude),
        ..always(id, CoastFeed::Adsb, name, callsign, affiliation, going, speed)
    };
    let radar = |id, name, callsign, at| always(id, CoastFeed::Radar, name, callsign, Friend, Going::Standing(at), 0.0);
    let pilot = Going::Loop(&[(60.38, 5.05), (60.33, 4.75), (60.5, 4.7), (60.52, 5.0)], 0.0);
    let patrol = Going::Loop(&[(60.45, 4.85), (61.4, 5.1), (62.3, 5.4), (61.4, 5.1)], 0.1);
    let tug = Going::Loop(&[(59.02, 5.35), (59.1, 5.15), (59.2, 5.25)], 0.0);
    const FERRY: [Position; 6] = [
        (59.05, 5.15),
        (59.6, 4.8),
        (60.3, 4.8),
        (60.4, 5.0),
        (60.3, 4.8),
        (59.6, 4.8),
    ];
    let cargo = Going::Loop(&[(62.55, 5.75), (62.9, 4.6), (63.3, 3.4), (62.9, 4.6)], 0.15);
    let survey = Going::Loop(&[(59.6, 4.2), (61.6, 4.2), (61.6, 3.6), (59.6, 3.6)], 0.3);
    let airline = Going::Loop(&[(59.1, 5.6), (62.4, 6.1)], 0.4);
    vec![
        vessel(
            257_100_020,
            "PILOT 2",
            "LGPT2",
            Friend,
            50,
            "HARBOR",
            (18, 5, 1.8),
            pilot,
            14.0,
        ),
        vessel(
            257_100_070,
            "PATROL 7",
            "LGPA7",
            Friend,
            55,
            "PATROL BOX",
            (46, 9, 3.2),
            patrol,
            22.0,
        ),
        vessel(
            257_100_031,
            "TUG ADA",
            "LGTA3",
            Friend,
            52,
            "JUNIPER",
            (28, 10, 4.1),
            tug,
            8.0,
        ),
        vessel(
            257_200_410,
            "FERRY JUNIPER",
            "LJFJ4",
            Neutral,
            60,
            "HARBOR",
            (96, 18, 4.4),
            Going::Loop(&FERRY, 0.35),
            20.0,
        ),
        vessel(
            257_300_512,
            "CARGO LARKSPUR",
            "LKCL5",
            Neutral,
            70,
            "LARKSPUR",
            (142, 22, 8.6),
            cargo,
            12.0,
        ),
        aircraft("47a1c3", "SURVEY 1", "TDV01", Friend, survey, 180.0, 4500.0),
        aircraft("4b8e12", "FLIGHT 312", "FLT312", Neutral, airline, 420.0, 31_000.0),
        radar("radar-harbor", "Harbor radar", "RDR-H", HARBOR),
        radar("radar-juniper", "Juniper radar", "RDR-J", JUNIPER),
        radar("radar-larkspur", "Larkspur radar", "RDR-L", LARKSPUR),
    ]
}

/// How often a new contact comes, on average.
const GAP: i64 = 7 * MINUTE;

/// The longest a contact stays, so those of a stretch of time can be found from their numbers.
const LONGEST: i64 = 3 * HOUR;

const VESSEL_NAMES: [&str; 18] = [
    "KITTIWAKE",
    "SHEARWATER",
    "FULMAR",
    "GUILLEMOT",
    "GANNET",
    "PETREL",
    "EIDER",
    "SKUA",
    "CORMORANT",
    "TERN",
    "PUFFIN",
    "MERGANSER",
    "SEA GLASS",
    "DRIFTWOOD",
    "LANTERN ROCK",
    "NEAP TIDE",
    "LONG SWELL",
    "SALT CEDAR",
];

const DESTINATIONS: [&str; 7] = [
    "HARBOR",
    "JUNIPER",
    "LARKSPUR",
    "ROTTERDAM",
    "ABERDEEN",
    "REYKJAVIK",
    "FISHING GROUNDS",
];

const LETTERS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";

/// The passing contact with the number `index` for a seed: its times, its kind, its motion and its
/// classification.
pub fn coast_contact(seed: u32, index: i64) -> CoastContact {
    let random = |which| numbered(seed, index, which);
    let below = |which, count: usize| (random(which) * count as f64) as usize;
    let millis = |millis: f64| whole(millis) as i64;
    let start = COAST_EPOCH + index * GAP + millis(random(0) * GAP as f64 * 0.8);
    let affiliation = match random(2) {
        ..0.45 => TrackAffiliation::Neutral,
        ..0.83 => TrackAffiliation::Unknown,
        ..0.94 => TrackAffiliation::Hostile,
        _ => TrackAffiliation::Friend,
    };
    let classified = start + millis((2.0 + random(3) * 4.0) * MINUTE as f64);
    let affiliations = vec![(start, TrackAffiliation::Pending), (classified, affiliation)];
    if random(1) < 0.22 {
        // across the area from its edge, toward the middle give or take thirty degrees
        let from = destination(COAST_CENTER, random(4) * 360.0, 260_000.0);
        let way = (bearing(from, COAST_CENTER) + (random(5) - 0.5) * 60.0 + 360.0) % 360.0;
        let speed = 220.0 + whole(random(6) * 24.0) * 10.0;
        let number = 100 + below(8, 900);
        let callsign = match affiliation {
            TrackAffiliation::Friend => format!("TDV{number}"),
            _ => format!("FLT{number}"),
        };
        return CoastContact {
            id: format!("{:x}", 0x40_0000 + below(9, 0x3f_ffff)).into(),
            feed: CoastFeed::Adsb,
            kind: TrackKind::Aircraft,
            name: callsign.clone().into(),
            callsign: callsign.into(),
            vessel: None,
            start: Some(start),
            silent: None,
            end: Some(start + millis(520_000.0 / (speed * (KNOT / 1000.0)))),
            named_at: Some(start),
            affiliations,
            going: Going::Course(from, way, start),
            speed,
            altitude: Some(8000.0 + whole(random(7) * 28.0) * 1000.0),
        };
    }
    // out at sea west of the coast, heading south, west or north, so it never runs ashore
    let from = (59.1 + random(5) * 3.6, 2.7 + random(4) * 1.9);
    let way = (160.0 + random(6) * 220.0) % 360.0;
    let life = (50.0 + random(8) * 80.0) * MINUTE as f64;
    let silent = (random(10) < 0.3).then(|| start + millis(life * (0.35 + random(11) * 0.4)));
    let mmsi = 257_500_000 + below(9, 400_000) as u32;
    let letter = char::from(LETTERS[below(12, LETTERS.len())]);
    let callsign = SharedString::from(format!("LK{letter}{}", below(13, 90) + 10));
    let name = SharedString::from(VESSEL_NAMES[below(15, VESSEL_NAMES.len())]);
    // mostly cargo, fishing and passenger, now and then a tanker
    let ship_type = match random(14) {
        ..0.35 => 70,
        ..0.6 => 30,
        ..0.78 => 60,
        ..0.9 => 80,
        _ => 37,
    };
    let (length, beam) = match ship_type {
        30 => (24.0 + whole(random(17) * 30.0), 7.0),
        _ => (80.0 + whole(random(17) * 120.0), 14.0 + whole(random(18) * 14.0)),
    };
    let mut contact = CoastContact {
        id: mmsi.to_string().into(),
        feed: CoastFeed::Ais,
        kind: TrackKind::Vessel,
        vessel: Some(AisStaticReport {
            mmsi,
            imo: 0,
            callsign: callsign.clone(),
            name: name.clone(),
            ship_type,
            length: length as u32,
            beam: beam as u32,
            draught: round(3.0 + random(19) * 7.0, 1),
            destination: DESTINATIONS[below(16, DESTINATIONS.len())].into(),
        }),
        name,
        callsign,
        start: Some(start),
        silent,
        end: Some(silent.map_or(start + millis(life), |silent| silent + 20 * MINUTE)),
        named_at: Some(start + millis((3.0 + random(20) * 5.0) * MINUTE as f64)),
        affiliations,
        going: Going::Course(from, way, start),
        speed: 6.0 + whole(random(7) * 12.0),
        altitude: None,
    };
    // an unknown vessel is now and then made out later: hostile, or harmless after all
    if affiliation == TrackAffiliation::Unknown && random(21) < 0.55 {
        let heard = contact.last_heard().map_or(0, |last| last - start);
        let made_out = match random(23) < 0.35 {
            true => TrackAffiliation::Hostile,
            false => TrackAffiliation::Neutral,
        };
        contact
            .affiliations
            .push((start + millis(heard as f64 * (0.3 + random(22) * 0.3)), made_out));
    }
    contact
}

/// All contacts with a report between two times. The regular contacts are first.
pub fn coast_contacts(seed: u32, from: i64, to: i64) -> Vec<CoastContact> {
    let first = (from - COAST_EPOCH - LONGEST).div_euclid(GAP);
    let last = -(COAST_EPOCH - to).div_euclid(GAP);
    let passing = (first..=last).map(|index| coast_contact(seed, index));
    let there = passing.filter(|contact| contact.start <= Some(to) && contact.end >= Some(from));
    regulars().into_iter().chain(there).collect()
}

/// Finds a contact by the id of its track, among the contacts of the six hours before a time.
pub fn find_coast_contact(seed: u32, id: &str, around: i64) -> Option<CoastContact> {
    coast_contacts(seed, around - 6 * HOUR, around)
        .into_iter()
        .find(|contact| contact.id == id)
}

/// An event of a contact that the watch saw.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CoastEventKind {
    Appeared,
    Named,
    /// The affiliation changed. The value is the affiliation before the change.
    Affiliation(TrackAffiliation),
    Stale,
    Lost,
    Left,
}

/// One event of a contact.
#[derive(Clone, Debug, PartialEq)]
pub struct CoastEvent {
    pub at: i64,
    pub kind: CoastEventKind,
    /// The id of the track of the event.
    pub track: SharedString,
    pub track_kind: TrackKind,
    pub name: SharedString,
    pub affiliation: TrackAffiliation,
}

/// The events of the contacts between two times, oldest first.
pub fn coast_events(seed: u32, from: i64, to: i64) -> Vec<CoastEvent> {
    let mut events = Vec::new();
    for contact in coast_contacts(seed, from, to) {
        let (Some(start), Some(end)) = (contact.start, contact.end) else {
            continue;
        };
        let mut happened = vec![(start, CoastEventKind::Appeared)];
        if let Some(named) = contact.named_at.filter(|_| contact.feed == CoastFeed::Ais) {
            happened.push((named, CoastEventKind::Named));
        }
        let heard = contact.silent.unwrap_or(end) + 5 * MINUTE;
        let changes = contact.affiliations.windows(2).filter(|pair| pair[1].0 < heard);
        happened.extend(changes.map(|pair| (pair[1].0, CoastEventKind::Affiliation(pair[0].1))));
        match contact.silent {
            Some(silent) => {
                happened.push((silent + MINUTE, CoastEventKind::Stale));
                happened.push((silent + 5 * MINUTE, CoastEventKind::Lost));
            }
            None => happened.push((end, CoastEventKind::Left)),
        }
        let within = happened.into_iter().filter(|(at, _)| (from..=to).contains(at));
        events.extend(within.map(|(at, kind)| CoastEvent {
            at,
            kind,
            track: contact.id.clone(),
            track_kind: contact.kind,
            name: contact.name(at),
            affiliation: contact.scheduled(at),
        }));
    }
    events.sort_by_key(|event| event.at);
    events
}

/// The number of contacts with a report in each of `bins` equal parts of the time between two
/// times.
pub fn coast_activity(seed: u32, from: i64, to: i64, bins: usize) -> Vec<usize> {
    let width = (to - from) as f64 / bins as f64;
    let contacts = coast_contacts(seed, from, to);
    let bins = (0..bins).map(|bin| {
        let start = from as f64 + bin as f64 * width;
        let heard = contacts.iter().filter(|contact| {
            contact.start.is_none_or(|first| (first as f64) < start + width)
                && contact.last_heard().is_none_or(|last| last as f64 > start)
        });
        heard.count()
    });
    bins.collect()
}

/// How far apart the reports a trail is drawn from are.
const STEP: i64 = 2 * MINUTE;

/// How many reports back a trail reaches.
const TRAIL: usize = 10;

/// The contacts in the picture at a moment: heard by then and not yet gone.
fn contacts_at(seed: u32, at: i64) -> Vec<CoastContact> {
    let mut contacts = coast_contacts(seed, at - TRAIL as i64 * STEP, at);
    contacts.retain(|contact| contact.start.is_none_or(|start| start <= at) && contact.end.is_none_or(|end| end > at));
    contacts
}

/// The moments a contact reported at, up to one: every step on the clock's grid, and its last.
fn report_times(contact: &CoastContact, at: i64) -> Vec<i64> {
    let last = contact.last_heard().map_or(at, |last| last.min(at));
    if contact.start.is_some_and(|start| last < start) {
        return Vec::new();
    }
    let grid = last.div_euclid(STEP) * STEP;
    let steps = (0..=TRAIL as i64).rev().map(|step| grid - step * STEP);
    let steps = steps.filter(|time| contact.start.is_none_or(|start| *time >= start) && *time < last);
    steps.chain([last]).collect()
}

/// The AIS sentences received at one time.
#[derive(Clone, Debug, PartialEq)]
pub struct AisBatch {
    pub at: i64,
    pub lines: Vec<String>,
}

/// The vessels' reports up to a moment, by the moment each was sent, oldest first.
fn ais_batches(contacts: &[CoastContact], at: i64) -> Vec<AisBatch> {
    let mut batches = BTreeMap::<i64, Vec<String>>::new();
    let mut sequence = 0;
    for contact in contacts {
        let Some(vessel) = &contact.vessel else {
            continue;
        };
        let mut named = false;
        for time in report_times(contact, at) {
            let lines = batches.entry(time).or_default();
            if !named && contact.named_at.is_none_or(|from| time >= from) {
                sequence += 1;
                lines.extend(encode_ais_static(vessel, sequence));
                named = true;
            }
            let motion = contact.motion(time);
            lines.push(encode_ais_position(&AisPositionReport {
                mmsi: vessel.mmsi,
                position: motion.position,
                speed: motion.speed,
                course: motion.heading,
                heading: Some(whole(motion.heading)),
                status: 0,
                second: time.div_euclid(1000).rem_euclid(60) as u8,
            }));
        }
    }
    batches.into_iter().map(|(at, lines)| AisBatch { at, lines }).collect()
}

/// The AIS feed of the coast for the twenty minutes before a time, oldest first. It has the
/// position of each vessel every two minutes, and its static data after it sends its name. In that
/// order, an [`AisDecoder`] reads the sentences into the vessels with their trails.
pub fn simulate_ais(seed: u32, at: i64) -> Vec<AisBatch> {
    ais_batches(&contacts_at(seed, at), at)
}

/// An aircraft at a moment, as readsb writes one.
fn readsb_row(contact: &CoastContact, time: i64) -> Value {
    let motion = contact.motion(time);
    let hostile = contact
        .affiliations
        .iter()
        .any(|(_, affiliation)| *affiliation == TrackAffiliation::Hostile);
    json!({
        "hex": contact.id.as_ref(),
        "flight": format!("{:<8}", contact.callsign),
        "type": "adsb_icao",
        "lat": round(motion.position.0, 5),
        "lon": round(motion.position.1, 5),
        "alt_baro": motion.altitude.unwrap_or(0.0),
        "gs": motion.speed,
        "track": round(motion.heading, 1),
        "squawk": if hostile { "7500" } else { "2000" },
        "category": "A3",
        "seen_pos": 0,
    })
}

/// The watch's picture of the coast at one time.
#[derive(Clone, Debug)]
pub struct CoastPicture {
    pub at: i64,
    /// The tracks: the vessels, then the aircraft, then the radars.
    pub tracks: Vec<Track>,
    /// The contacts of the tracks.
    pub contacts: Vec<CoastContact>,
    /// The AIS sentences of the vessels, with the latest last.
    pub sentences: Vec<String>,
}

/// The watch's picture of the coast at a time. The judgments up to that time replace the
/// classification. Each call reads the picture again from the reports of the minutes before the
/// time. Thus the picture of a time is the same in a replay as it was live.
pub fn simulate_coast(seed: u32, at: i64, judgments: &[CoastJudgment]) -> CoastPicture {
    let contacts = contacts_at(seed, at);
    let judged = contacts
        .iter()
        .map(|contact| (contact.id.clone(), contact.affiliation(at, judgments)));
    let judged = judged.collect::<HashMap<_, _>>();

    let known = judged.clone();
    let mut ais = AisDecoder::new()
        .trail(TRAIL)
        .classify(move |track| known.get(&track.id).copied());
    let mut sentences = Vec::new();
    for batch in ais_batches(&contacts, at) {
        ais.push(&batch.lines.join("\n"), batch.at);
        sentences.extend(batch.lines);
    }
    let mut tracks = ais.tracks();

    let mut answers = BTreeMap::<i64, Vec<Value>>::new();
    for contact in contacts.iter().filter(|contact| contact.feed == CoastFeed::Adsb) {
        for time in report_times(contact, at) {
            answers.entry(time).or_default().push(readsb_row(contact, time));
        }
    }
    let mut flights = Vec::<Track>::new();
    for (time, rows) in answers {
        for mut track in parse_flights(&json!({ "now": time, "ac": rows })) {
            track.affiliation = judged.get(&track.id).copied().unwrap_or(track.affiliation);
            match flights.iter_mut().find(|flight| flight.id == track.id) {
                Some(flight) => {
                    track.trail = std::mem::take(&mut flight.trail);
                    track.trail.push(flight.position);
                    // a moment off the grid adds a report of its own
                    let past = track.trail.len().saturating_sub(TRAIL);
                    track.trail.drain(..past);
                    *flight = track;
                }
                None => flights.push(track),
            }
        }
    }
    tracks.append(&mut flights);

    let radars = contacts.iter().filter(|contact| contact.feed == CoastFeed::Radar);
    tracks.extend(radars.map(|contact| Track {
        affiliation: judged[&contact.id],
        label: Some(contact.name.clone()),
        updated_at: Some(at),
        source: Some("radar".into()),
        ..Track::new(contact.id.clone(), TrackKind::Sensor, contact.motion(at).position)
    }));
    CoastPicture {
        at,
        tracks,
        contacts,
        sentences,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: i64 = 1_795_206_345_678;

    #[test]
    fn the_picture_is_what_sokkel_ui_draws_from_the_seed() {
        let picture = simulate_coast(7, AT, &[]);
        assert_eq!(picture.tracks.len(), 20);
        let hostile = &picture.tracks[6];
        assert_eq!(
            (hostile.id.as_ref(), hostile.label.as_deref()),
            ("257554083", Some("GUILLEMOT"))
        );
        assert_eq!(
            (hostile.affiliation, hostile.heading),
            (TrackAffiliation::Hostile, Some(280.0))
        );
        assert!(distance(hostile.position, (59.943_783, 3.534_23)) < 1.0);
        assert_eq!((hostile.trail.len(), hostile.updated_at), (TRAIL, Some(AT)));

        let events = coast_events(7, AT - 2 * HOUR, AT);
        let last = events.last().expect("an event");
        assert_eq!((last.at, last.name.as_ref()), (1_795_206_345_199, "SHEARWATER"));
        assert_eq!(last.kind, CoastEventKind::Affiliation(TrackAffiliation::Unknown));
        assert_eq!(coast_activity(7, AT - 2 * HOUR, AT, 24)[..6], [22, 22, 23, 22, 23, 23]);
    }

    #[test]
    fn a_judgment_holds_from_its_moment_on() {
        let judged = |affiliation, at| CoastJudgment {
            track: "257554083".into(),
            affiliation,
            at,
        };
        let judgments = [
            judged(TrackAffiliation::Friend, AT - 5000),
            judged(TrackAffiliation::Neutral, AT - 9000),
            judged(TrackAffiliation::Pending, AT + 1),
        ];
        let picture = simulate_coast(7, AT, &judgments);
        assert_eq!(picture.tracks[6].affiliation, TrackAffiliation::Friend);
        let found = find_coast_contact(7, "257554083", AT).expect("a contact");
        assert_eq!(found.affiliation(AT - 6000, &judgments), TrackAffiliation::Neutral);
        assert_eq!(
            found.name(found.start.expect("a start")),
            "257554083",
            "before it has said its name"
        );
    }
}
