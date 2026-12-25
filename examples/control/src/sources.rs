//! The control site's sources: what each is called, how often it is read (never faster than its own
//! limit allows), the checks its answers must pass, how it is read live and the simulation that is
//! read until then and stands in when it cannot be. Each names whose data it is and under which
//! license, said wherever the source is live.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, SharedString, Task};
use serde_json::Value;
use sokkel_gpui::{Icon, TrackAffiliation, icons};
use sokkel_gpui_dhis2::checks::{Dhis2Check, dhis2_checks, sample_answer};
use sokkel_gpui_tracking::simulate::{
    NetworkSimulation, SimServer, flight_trails, network_place, simulate_coast, simulate_disasters, simulate_flights,
    simulate_omm_csv, simulate_quakes, simulate_station, simulate_warnings,
};
use sokkel_gpui_tracking::{
    ADSB_LOL, CELESTRAK_STATIONS, Check, CheckResponse, Feed, FlowLink, FlowTracker, GDACS_EVENTS, Incident, JsonRule,
    MET_WARNINGS, Position, STATION_POSITION, Satellite, Source, SourceReading, Track, USGS_QUAKES, flow_tracks,
    parse_flights, parse_gdacs, parse_met_alerts, parse_omm_csv, parse_station_position, parse_usgs_quakes,
};

use crate::live::{Line, Lines};

/// The seed every simulation of the site is drawn from.
pub const SEED: u32 = 20_261_120;

/// Where the watch looks for aircraft, off the coast by harbor, and how far, in nautical miles.
pub const FLIGHT_POINT: (Position, u16) = ((60.2, 5.2), 250);

/// Where the watched machine stands, for the lines to the hosts it talks to.
const HOME: Position = (60.39, 5.32);

const SECOND: i64 = 1000;
const MINUTE: i64 = 60 * SECOND;

/// What a source read.
#[derive(Clone)]
pub enum Reading {
    Incidents(Rc<Vec<Incident>>),
    Tracks(Rc<Vec<Track>>),
    Satellites(Rc<Vec<Satellite>>),
    Station(Rc<Track>),
    Machine(Rc<(Vec<Track>, Vec<FlowLink>)>),
}

/// What the site says of a source.
pub struct About {
    pub id: &'static str,
    pub label: &'static str,
    /// What it gives.
    pub kind: &'static str,
    pub icon: Icon,
    pub summary: &'static str,
    /// How often it may be read, as its terms say.
    pub limit: &'static str,
    /// Whose data its live read shows; none for a source that is simulated alone.
    pub credit: Option<Credit>,
}

/// Whose data a source shows, and under which license, as its terms ask an app to say.
#[derive(Clone, Copy)]
pub struct Credit {
    pub feed: Feed,
    /// The owner in a few letters, for a strip with little room.
    pub short: &'static str,
    pub license_page: Option<&'static str>,
}

/// Every source, in the order the wall and the lists show them.
pub static SOURCES: [About; 9] = [
    About {
        id: "quakes",
        label: "Earthquakes",
        kind: "Incidents",
        icon: icons::ACTIVITY,
        summary: "Earthquakes of magnitude 2.5 and over, the last day, the world over.",
        limit: "Rebuilt every minute; read once a minute.",
        credit: Some(Credit {
            feed: USGS_QUAKES,
            short: "USGS",
            license_page: None,
        }),
    },
    About {
        id: "disasters",
        label: "Disasters",
        kind: "Incidents",
        icon: icons::TRIANGLE_ALERT,
        summary: "Cyclones, floods, eruptions, fires and droughts with an alert level.",
        limit: "No limit stated; read every five minutes.",
        credit: Some(Credit {
            feed: GDACS_EVENTS,
            short: "GDACS",
            license_page: Some("https://creativecommons.org/licenses/by/4.0/"),
        }),
    },
    About {
        id: "warnings",
        label: "Weather warnings",
        kind: "Incidents",
        icon: icons::CLOUD_LIGHTNING,
        summary: "Weather warnings for Norway and its waters, each with the area it covers.",
        limit: "Never before the answer expires, nor within two minutes.",
        credit: Some(Credit {
            feed: MET_WARNINGS,
            short: "MET Norway",
            license_page: Some("https://api.met.no/doc/License"),
        }),
    },
    About {
        id: "vessels",
        label: "Vessels",
        kind: "Tracks",
        icon: icons::SHIP,
        summary: "Vessels in Norwegian waters, as a coastal AIS network tells of them.",
        limit: "Simulated; read every five seconds.",
        credit: None,
    },
    About {
        id: "flights",
        label: "Flights",
        kind: "Tracks",
        icon: icons::PLANE,
        summary: "Aircraft within 250 nautical miles of the coast by harbor.",
        limit: "500 requests a day for an address; read once a minute, and not while the app is hidden.",
        credit: Some(Credit {
            feed: ADSB_LOL,
            short: "adsb.lol",
            license_page: Some("https://opendatacommons.org/licenses/odbl/1-0/"),
        }),
    },
    About {
        id: "satellites",
        label: "Satellites",
        kind: "Tracks",
        icon: icons::SATELLITE,
        summary: "The space stations’ orbit elements, placed at any moment from them.",
        limit: "One download for each update, every two hours; kept until then.",
        credit: Some(Credit {
            feed: CELESTRAK_STATIONS,
            short: "CelesTrak",
            license_page: None,
        }),
    },
    About {
        id: "station",
        label: "Space station",
        kind: "Tracks",
        icon: icons::ORBIT,
        summary: "Where the space station is now, asked of a position service.",
        limit: "About one request a second; read every five seconds.",
        credit: Some(Credit {
            feed: STATION_POSITION,
            short: "wheretheiss.at",
            license_page: None,
        }),
    },
    About {
        id: "server",
        label: "Demo server",
        kind: "Server health",
        icon: icons::SERVER,
        summary: "The health of a demo server: whether it answers, and the version it runs.",
        limit: "Simulated; read once a minute.",
        credit: None,
    },
    About {
        id: "machine",
        label: "Network",
        kind: "Connections",
        icon: icons::NETWORK,
        summary: "A simulated machine’s connections, from home to each host it talks to.",
        limit: "Simulated; read every two seconds.",
        credit: None,
    },
];

pub fn about(id: &str) -> Option<&'static About> {
    SOURCES.iter().find(|source| source.id == id)
}

/// The checks of a source that answers one request: that it answers, and that its answer reads.
fn checks(answers: &'static str, reads: &'static str, slow: u64, down: u64, shape: fn(Check) -> Check) -> [Check; 2] {
    let answers = Check::new("answers", answers, "")
        .status(200)
        .slow_after(Duration::from_millis(slow))
        .patience(Duration::from_millis(down));
    [answers, shape(Check::new("shape", reads, "").status(200))]
}

/// The checks of a feed.
fn feed_checks(slow: u64, shape: fn(Check) -> Check) -> [Check; 2] {
    checks("Feed answers", "Answer reads", slow, 15_000, shape)
}

fn has(path: &'static str) -> impl Fn(Check) -> Check {
    move |check| check.json(path, JsonRule::Present)
}

/// A simulated server that answers round `latency` milliseconds.
fn server(id: &'static str, latency: u64) -> SimServer {
    SimServer::new(id, SEED).latency(Duration::from_millis(latency))
}

/// A simulated read: the server's answer for each check, and the data unless the server is silent.
fn simulated(
    server: &SimServer,
    checks: &[Check],
    at: i64,
    body: Option<Value>,
    data: impl FnOnce() -> Option<Reading>,
) -> SourceReading<Reading> {
    let answer = server.answer(at, body, "");
    let data = if answer.status.is_some() { data() } else { None };
    SourceReading::new(checks, answer, data)
}

/// A live read: the line's answer for each check, and the data where it answered.
fn live(
    line: &Rc<Line>,
    checks: &[Check],
    read: impl Fn(&CheckResponse) -> Option<Reading> + 'static,
) -> impl Fn(i64, &mut App) -> Task<gpui::Result<SourceReading<Reading>>> + 'static {
    let (line, checks, read) = (line.clone(), checks.to_vec(), Rc::new(read));
    move |at, cx| {
        let answer = line.ask(at, cx);
        let (checks, read) = (checks.clone(), read.clone());
        cx.spawn(async move |_| {
            let answer = answer.await;
            let data = if answer.status == Some(200) {
                read(&answer)
            } else {
                None
            };
            Ok(SourceReading::new(&checks, answer, data))
        })
    }
}

/// The source `id` as the site names it, with its checks and without its reads.
fn begin(id: &'static str, interval: i64, checks: &[Check]) -> Source<Reading> {
    let label = about(id).map_or(id, |about| about.label);
    Source::new(id, label, Duration::from_millis(interval as u64)).checks(checks.iter().cloned())
}

/// A feed of incidents.
fn incidents(
    id: &'static str,
    interval: i64,
    checks: [Check; 2],
    latency: u64,
    simulate: fn(i64, u32) -> Value,
    parse: fn(&Value) -> Vec<Incident>,
    line: &Rc<Line>,
) -> Source<Reading> {
    let sim = server(id, latency);
    let read = live(line, &checks, move |answer| {
        Some(Reading::Incidents(parse(answer.json.as_ref()?).into()))
    });
    begin(id, interval, &checks).read(read).simulate(move |at| {
        let body = simulate(at, SEED);
        let mut read = parse(&body);
        for incident in &mut read {
            incident.source = Some("simulated".into());
        }
        simulated(&sim, &checks, at, Some(body), || Some(Reading::Incidents(read.into())))
    })
}

fn vessels() -> Source<Reading> {
    // how long since the last sentence came: quiet past fifteen seconds, lost past a minute
    let checks = [Check::new("stream", "Stream is heard", "")
        .status(200)
        .slow_after(Duration::from_secs(15))
        .patience(Duration::from_secs(60))];
    let sim = server("vessels", 900).spells(0.04, 0.02);
    begin("vessels", 5 * SECOND, &checks).simulate(move |at| {
        simulated(&sim, &checks, at, None, || {
            Some(Reading::Tracks(simulate_coast(SEED, at, &[]).tracks.into()))
        })
    })
}

/// How many past positions a live aircraft's trail keeps, where it is now among them.
const TRAIL: usize = 12;

fn flights(line: &Rc<Line>) -> Source<Reading> {
    let checks = feed_checks(3000, |check| has("now")(check));
    // the trails the live aircraft have drawn so far
    let flown = RefCell::new(HashMap::<SharedString, Vec<Position>>::new());
    let read = live(line, &checks, move |answer| {
        let mut before = flown.borrow_mut();
        let mut seen = HashMap::new();
        let mut tracks = parse_flights(answer.json.as_ref()?);
        for track in &mut tracks {
            let mut trail = before.remove(&track.id).unwrap_or_default();
            trail.push(track.position);
            trail.drain(..trail.len().saturating_sub(TRAIL));
            track.trail = trail[..trail.len() - 1].to_vec();
            track.affiliation = TrackAffiliation::Neutral;
            seen.insert(track.id.clone(), trail);
        }
        *before = seen;
        Some(Reading::Tracks(tracks.into()))
    });
    let sim = server("flights", 310);
    begin("flights", MINUTE, &checks)
        .pause_hidden()
        .read(read)
        .simulate(move |at| {
            let body = simulate_flights(at, SEED);
            let mut tracks = parse_flights(&body);
            simulated(&sim, &checks, at, Some(body), || {
                let mut trails = flight_trails(at, SEED, Duration::from_secs(6 * 60), Duration::from_secs(30));
                for track in &mut tracks {
                    track.affiliation = match track.text("callsign") {
                        Some(_) => TrackAffiliation::Friend,
                        None => TrackAffiliation::Unknown,
                    };
                    track.source = Some("simulated".into());
                    track.trail = trails.remove(&track.id).unwrap_or_default();
                }
                Some(Reading::Tracks(tracks.into()))
            })
        })
}

fn satellites(line: &Rc<Line>) -> Source<Reading> {
    let checks = checks("Catalog answers", "Elements read", 5000, 15_000, |check| {
        check.body("NORAD_CAT_ID")
    });
    let parse = |csv: &str| Some(parse_omm_csv(csv)).filter(|read| !read.is_empty());
    let read = live(line, &checks, move |answer| {
        Some(Reading::Satellites(parse(answer.body.as_deref()?)?.into()))
    });
    let sim = server("satellites", 420);
    begin("satellites", 2 * 60 * MINUTE, &checks)
        .read(read)
        .simulate(move |at| {
            let mut answer = sim.answer(at, None, "");
            let data = answer.status.and_then(|_| {
                let csv = simulate_omm_csv();
                let read = parse(&csv);
                answer.body = Some(csv);
                Some(Reading::Satellites(read?.into()))
            });
            SourceReading::new(&checks, answer, data)
        })
}

fn station(line: &Rc<Line>) -> Source<Reading> {
    let checks = checks("Service answers", "Position reads", 1500, 10_000, |check| {
        has("longitude")(has("latitude")(check))
    });
    let read = live(line, &checks, |answer| {
        Some(Reading::Station(parse_station_position(answer.json.as_ref()?)?.into()))
    });
    let sim = server("station", 210);
    begin("station", 5 * SECOND, &checks)
        .pause_hidden()
        .read(read)
        .simulate(move |at| {
            let body = simulate_station(at);
            let track = parse_station_position(&body);
            simulated(&sim, &checks, at, Some(body), || {
                let mut track = track?;
                track.source = Some("simulated".into());
                Some(Reading::Station(track.into()))
            })
        })
}

/// The checks the demo server is asked, more of them with a sign-in.
pub fn server_checks(signed_in: bool, cx: &App) -> Vec<Check> {
    let check = |one: Dhis2Check| {
        let check = Check::new(one.id, one.label, one.path).statuses([one.status]);
        let check = one.json.iter().fold(check, |check, wanted| {
            let rule = wanted
                .matches
                .map_or(JsonRule::Present, |pattern| JsonRule::Matches(pattern.into()));
            check.json(wanted.path, rule)
        });
        let captured = one.capture.iter();
        captured
            .fold(check, |check, (name, path)| check.capture(*name, *path))
            .slow_after(sokkel_gpui_dhis2::checks::DEGRADED_AFTER)
            .patience(sokkel_gpui_dhis2::checks::DOWN_AFTER)
    };
    dhis2_checks(signed_in, cx).into_iter().map(check).collect()
}

fn demo_server(cx: &App) -> Source<Reading> {
    // answered for every check there may be, whichever of them are asked
    let ids = server_checks(false, cx).into_iter().chain(server_checks(true, cx));
    let ids: Vec<_> = ids.map(|check| check.id).collect();
    let sim = server("server", 380).spells(0.12, 0.04);
    begin("server", MINUTE, &server_checks(false, cx)).simulate(move |at| {
        let answer = |id: &SharedString| (id.clone(), sim.answer(at, sample_answer(id).map(|(_, body)| body), id));
        SourceReading {
            responses: ids.iter().map(answer).collect(),
            data: None,
        }
    })
}

/// The simulated machine, moved on a second for each second passed since it was last read.
struct Machine {
    simulation: NetworkSimulation,
    tracker: FlowTracker,
    at: i64,
}

impl Machine {
    fn before(second: i64) -> Self {
        Self {
            simulation: NetworkSimulation::new(SEED),
            tracker: FlowTracker::new()
                .window(Duration::from_secs(10))
                .locate(|address| Some(network_place(address)?.location)),
            at: second - 90 * SECOND,
        }
    }
}

fn machine() -> Source<Reading> {
    let checks = [Check::new("reads", "Connections read", "")
        .status(200)
        .slow_after(Duration::from_millis(400))
        .patience(Duration::from_secs(5))];
    let sim = server("machine", 35);
    let held = RefCell::new(None::<Machine>);
    begin("machine", 2 * SECOND, &checks).simulate(move |at| {
        let second = at.div_euclid(SECOND) * SECOND;
        let mut held = held.borrow_mut();
        let goes_on = |one: &Machine| (0..=5 * MINUTE).contains(&(second - one.at));
        let machine = match held.take().filter(goes_on) {
            Some(machine) => held.insert(machine),
            None => held.insert(Machine::before(second)),
        };
        while machine.at < second {
            machine.at += SECOND;
            machine.tracker.add(machine.simulation.tick(machine.at));
        }
        let read = flow_tracks(&machine.tracker.by_remote(second), HOME);
        simulated(&sim, &checks, at, None, || Some(Reading::Machine(read.into())))
    })
}

/// Every source with its reads, live by `lines`.
pub fn sources(lines: &Lines, cx: &App) -> [Source<Reading>; 9] {
    let quakes = feed_checks(3000, |check| {
        has("features")(check.json("type", JsonRule::Equals("FeatureCollection".into())))
    });
    let features = |slow| feed_checks(slow, |check| has("features")(check));
    [
        incidents(
            "quakes",
            MINUTE,
            quakes,
            240,
            simulate_quakes,
            parse_usgs_quakes,
            &lines.quakes,
        ),
        incidents(
            "disasters",
            5 * MINUTE,
            features(5000),
            620,
            simulate_disasters,
            parse_gdacs,
            &lines.disasters,
        ),
        incidents(
            "warnings",
            2 * MINUTE,
            features(3000),
            140,
            simulate_warnings,
            parse_met_alerts,
            &lines.warnings,
        ),
        vessels(),
        flights(&lines.flights),
        satellites(&lines.satellites),
        station(&lines.station),
        demo_server(cx),
        machine(),
    ]
}
