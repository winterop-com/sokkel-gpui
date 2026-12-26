//! Simulated flights: a timetable that repeats every day, and a few light aircraft that fly
//! circuits. The timetable is between real cities around southern Norway and the North Sea.

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};
use std::sync::LazyLock;
use std::time::Duration;

use gpui::SharedString;
use serde_json::{Value, json};

use super::MINUTE;
use super::draw::{plain, round, whole};
use crate::{Position, bearing, destination, distance};

/// A city at the start or the end of a flight, at the position of its airport.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlightCity {
    pub name: &'static str,
    pub position: Position,
}

const fn city(name: &'static str, lat: f64, lon: f64) -> FlightCity {
    FlightCity {
        name,
        position: (lat, lon),
    }
}

const OSLO: FlightCity = city("Oslo", 60.1939, 11.1004);
const BERGEN: FlightCity = city("Bergen", 60.2934, 5.2181);
const STAVANGER: FlightCity = city("Stavanger", 58.8767, 5.6378);
const KRISTIANSAND: FlightCity = city("Kristiansand", 58.2042, 8.0854);
const TRONDHEIM: FlightCity = city("Trondheim", 63.4578, 10.924);
const ALESUND: FlightCity = city("\u{c5}lesund", 62.5625, 6.1197);
const HAUGESUND: FlightCity = city("Haugesund", 59.3453, 5.2084);
const ABERDEEN: FlightCity = city("Aberdeen", 57.2019, -2.1978);
const EDINBURGH: FlightCity = city("Edinburgh", 55.95, -3.3725);
const LONDON: FlightCity = city("London", 51.47, -0.4543);
const AMSTERDAM: FlightCity = city("Amsterdam", 52.3086, 4.7639);
const HAMBURG: FlightCity = city("Hamburg", 53.6304, 9.9882);
const COPENHAGEN: FlightCity = city("Copenhagen", 55.618, 12.656);
const GOTHENBURG: FlightCity = city("Gothenburg", 57.6628, 12.2798);
const STOCKHOLM: FlightCity = city("Stockholm", 59.6519, 17.9186);

/// The cities of the simulated flights.
pub const FLIGHT_CITIES: [FlightCity; 15] = [
    OSLO,
    BERGEN,
    STAVANGER,
    KRISTIANSAND,
    TRONDHEIM,
    ALESUND,
    HAUGESUND,
    ABERDEEN,
    EDINBURGH,
    LONDON,
    AMSTERDAM,
    HAMBURG,
    COPENHAGEN,
    GOTHENBURG,
    STOCKHOLM,
];

/// The phase of a simulated aircraft.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FlightPhase {
    TaxiOut,
    Climb,
    Cruise,
    Descent,
    TaxiIn,
    Circuit,
}

/// One simulated aircraft at a time, from the timetable, before a feed rounds its values.
#[derive(Clone, Debug, PartialEq)]
pub struct SimFlight {
    /// The 24-bit address in hex, from the block that no state has.
    pub hex: SharedString,
    /// The callsign. A light aircraft in a circuit has none.
    pub callsign: Option<SharedString>,
    /// The type designator, such as `B738`.
    pub aircraft_type: &'static str,
    /// The cities of the flight. A circuit has none.
    pub route: Option<(FlightCity, FlightCity)>,
    pub phase: FlightPhase,
    /// The time when the aircraft left the stand. A circuit has none.
    pub departed: Option<i64>,
    pub position: Position,
    /// The altitude in feet. It is `None` on the ground.
    pub altitude: Option<f64>,
    /// The speed over the ground, in knots.
    pub speed: f64,
    /// The track over the ground, in degrees from true north.
    pub track: f64,
    /// The vertical rate in feet per minute, up or down.
    pub rate: f64,
}

/// What flies a route, with its speeds in knots and its climb and descent in feet a minute.
struct Airframe {
    category: &'static str,
    cruise: f64,
    /// The speed it leaves the runway and meets it at.
    slow: f64,
    climb: f64,
    descend: f64,
}

const JET: Airframe = Airframe {
    category: "A3",
    cruise: 450.0,
    slow: 160.0,
    climb: 2200.0,
    descend: 1800.0,
};
const REGIONAL: Airframe = Airframe {
    category: "A3",
    cruise: 420.0,
    slow: 150.0,
    climb: 2000.0,
    descend: 1700.0,
};
const PROP: Airframe = Airframe {
    category: "A2",
    cruise: 290.0,
    slow: 120.0,
    climb: 1400.0,
    descend: 1300.0,
};

/// A route flown both ways: its ends, type, airframe and cruising altitude in feet, the minutes
/// between departures and past the hour of the first, and its flights' number.
type Route = (
    FlightCity,
    FlightCity,
    &'static str,
    &'static Airframe,
    f64,
    f64,
    f64,
    u32,
);

const ROUTES: [Route; 24] = [
    (OSLO, BERGEN, "B738", &JET, 31_000.0, 30.0, 0.0, 100),
    (OSLO, STAVANGER, "A20N", &JET, 33_000.0, 40.0, 10.0, 110),
    (OSLO, TRONDHEIM, "B38M", &JET, 30_000.0, 35.0, 5.0, 120),
    (OSLO, KRISTIANSAND, "E190", &REGIONAL, 21_000.0, 60.0, 25.0, 130),
    (OSLO, LONDON, "A20N", &JET, 37_000.0, 70.0, 15.0, 200),
    (OSLO, AMSTERDAM, "B738", &JET, 36_000.0, 80.0, 40.0, 210),
    (OSLO, COPENHAGEN, "E195", &REGIONAL, 34_000.0, 50.0, 20.0, 220),
    (OSLO, STOCKHOLM, "E190", &REGIONAL, 32_000.0, 60.0, 35.0, 230),
    (BERGEN, STAVANGER, "DH8D", &PROP, 15_000.0, 45.0, 12.0, 300),
    (BERGEN, TRONDHEIM, "B738", &JET, 29_000.0, 75.0, 30.0, 310),
    (BERGEN, ABERDEEN, "AT76", &PROP, 21_000.0, 90.0, 50.0, 320),
    (BERGEN, AMSTERDAM, "A20N", &JET, 36_000.0, 90.0, 5.0, 330),
    (BERGEN, ALESUND, "DH8D", &PROP, 13_000.0, 60.0, 45.0, 340),
    (STAVANGER, ABERDEEN, "AT76", &PROP, 19_000.0, 80.0, 20.0, 400),
    (STAVANGER, LONDON, "B738", &JET, 35_000.0, 100.0, 55.0, 410),
    (STAVANGER, COPENHAGEN, "E190", &REGIONAL, 32_000.0, 90.0, 8.0, 420),
    (HAUGESUND, OSLO, "B738", &JET, 29_000.0, 75.0, 18.0, 500),
    (KRISTIANSAND, BERGEN, "DH8D", &PROP, 17_000.0, 90.0, 33.0, 510),
    (TRONDHEIM, STAVANGER, "B738", &JET, 33_000.0, 90.0, 42.0, 520),
    (ALESUND, OSLO, "E190", &REGIONAL, 27_000.0, 70.0, 28.0, 530),
    (EDINBURGH, STOCKHOLM, "A20N", &JET, 38_000.0, 120.0, 14.0, 600),
    (LONDON, TRONDHEIM, "B38M", &JET, 37_000.0, 120.0, 47.0, 610),
    (HAMBURG, BERGEN, "E195", &REGIONAL, 35_000.0, 110.0, 3.0, 620),
    (GOTHENBURG, ABERDEEN, "AT76", &PROP, 23_000.0, 120.0, 38.0, 630),
];

/// Minutes an aircraft taxis before it takes off and after it lands.
const TAXI_OUT: f64 = 7.0;
const TAXI_IN: f64 = 5.0;

/// Knots in meters a minute.
fn a_minute(knots: f64) -> f64 {
    knots * 1852.0 / 60.0
}

/// One way along a route, its distances and times worked out once.
struct Way {
    /// The route's place in the timetable, and 0 out or 1 back.
    key: String,
    from: FlightCity,
    to: FlightCity,
    aircraft_type: &'static str,
    airframe: &'static Airframe,
    number: u32,
    every: f64,
    offset: f64,
    course: f64,
    /// Meters along the great circle.
    length: f64,
    /// The altitude it levels at, in feet: the route's, or lower on a leg too short to reach it.
    level: f64,
    /// Minutes climbing, cruising and descending.
    climb: f64,
    cruise: f64,
    descent: f64,
}

static WAYS: LazyLock<Vec<Way>> = LazyLock::new(|| {
    let both = ROUTES.iter().enumerate().flat_map(|(at, route)| {
        let (from, to, .., every, offset, number) = *route;
        let back = (offset + every / 2.0) % every;
        [
            way(route, format!("{at}-0"), from, to, number, offset),
            way(route, format!("{at}-1"), to, from, number + 1, back),
        ]
    });
    both.collect()
});

fn way(route: &Route, key: String, from: FlightCity, to: FlightCity, number: u32, offset: f64) -> Way {
    let &(_, _, aircraft_type, airframe, highest, every, ..) = route;
    let length = distance(from.position, to.position);
    let average = a_minute((airframe.cruise + airframe.slow) / 2.0);
    let full = average * (highest / airframe.climb + highest / airframe.descend);
    let level = match full > length * 0.9 {
        true => whole(highest * (length * 0.9) / full / 1000.0) * 1000.0,
        false => highest,
    };
    let (climb, descent) = (level / airframe.climb, level / airframe.descend);
    Way {
        key,
        from,
        to,
        aircraft_type,
        airframe,
        number,
        every,
        offset,
        course: bearing(from.position, to.position),
        length,
        level,
        climb,
        cruise: ((length - average * climb - average * descent) / a_minute(airframe.cruise)).max(0.0),
        descent,
    }
}

/// Where an aircraft is and how it goes: feet, knots, degrees and feet a minute.
struct Flown {
    at: Position,
    feet: Option<f64>,
    knots: f64,
    track: f64,
    rate: f64,
    phase: FlightPhase,
}

impl Way {
    /// Where an aircraft is, `minutes` after it left the stand; none once it has arrived.
    fn flown(&self, minutes: f64) -> Option<Flown> {
        let (from, to) = (self.from.position, self.to.position);
        let airborne = minutes - TAXI_OUT;
        let flying = self.climb + self.cruise + self.descent;
        if minutes < 0.0 || airborne > flying + TAXI_IN {
            return None;
        }
        let ground = |at, knots, track, phase| Flown {
            at,
            feet: None,
            knots,
            track,
            rate: 0.0,
            phase,
        };
        if airborne < 0.0 {
            // a slow roll toward the runway, close by the stand
            let rolled = (minutes - 1.0).max(0.0) * a_minute(14.0);
            let track = self.course + 90.0;
            let at = destination(from, track, rolled.min(1500.0));
            let knots = if minutes < 1.0 { 0.0 } else { 14.0 };
            return Some(ground(at, knots, track, FlightPhase::TaxiOut));
        }
        if airborne > flying {
            let rolled = (airborne - flying) * a_minute(16.0);
            let track = bearing(to, from) + 120.0;
            let at = destination(to, track, rolled.min(1800.0));
            let knots = if rolled >= 1800.0 { 0.0 } else { 16.0 };
            return Some(ground(at, knots, track, FlightPhase::TaxiIn));
        }
        let Airframe { cruise, slow, .. } = *self.airframe;
        let (fast, gain) = (a_minute(cruise), a_minute(cruise) - a_minute(slow));
        let average = a_minute((cruise + slow) / 2.0);
        let (along, feet, knots, rate, phase) = if airborne < self.climb {
            let share = airborne / self.climb;
            let along = a_minute(slow) * airborne + gain * airborne * share / 2.0;
            let knots = slow + (cruise - slow) * share;
            (
                along,
                self.level * share,
                knots,
                self.level / self.climb,
                FlightPhase::Climb,
            )
        } else if airborne < self.climb + self.cruise {
            let along = average * self.climb + fast * (airborne - self.climb);
            (along, self.level, cruise, 0.0, FlightPhase::Cruise)
        } else {
            let into = airborne - self.climb - self.cruise;
            let share = into / self.descent;
            let along = self.length - average * self.descent + fast * into - gain * into * share / 2.0;
            let knots = cruise - (cruise - slow) * share;
            let rate = -self.level / self.descent;
            (along, self.level * (1.0 - share), knots, rate, FlightPhase::Descent)
        };
        let at = destination(from, self.course, along.min(self.length));
        Some(Flown {
            at,
            feet: Some((whole(feet / 25.0) * 25.0).max(0.0)),
            knots,
            track: bearing(if along >= self.length - 50.0 { from } else { at }, to),
            rate,
            phase,
        })
    }
}

/// A light aircraft flying a circuit round a field all day: its key, type, the field, the circuit's
/// radius in meters, its feet and its knots.
type Circuit = (&'static str, &'static str, Position, f64, f64, f64);

const CIRCUITS: [Circuit; 3] = [
    ("circuit-oslo", "C172", (59.97, 11.03), 9000.0, 2500.0, 95.0),
    ("circuit-stavanger", "PA28", (58.95, 5.75), 7000.0, 1800.0, 90.0),
    ("circuit-kristiansand", "C172", (58.3, 8.25), 8000.0, 3000.0, 100.0),
];

fn circling(&(_, _, center, radius, feet, knots): &Circuit, at: i64) -> Flown {
    let lap = TAU * radius / a_minute(knots);
    let angle = (at as f64 / MINUTE as f64 / lap) % 1.0 * 360.0;
    Flown {
        at: destination(center, angle, radius),
        feet: Some(feet + whole((angle * PI / 90.0).sin() * 100.0)),
        knots,
        track: (angle + 90.0) % 360.0,
        rate: whole((angle * PI / 90.0).cos() * 200.0),
        phase: FlightPhase::Circuit,
    }
}

/// One flight of the timetable that is out at a moment.
struct Flying {
    /// What its address, squawk and the rest are drawn from.
    key: String,
    way: &'static Way,
    callsign: String,
    /// Minutes since it left the stand.
    into: f64,
    departed: f64,
    flown: Flown,
}

/// Every flight of the timetable that is out at a moment, in the timetable's order.
fn flying(at: i64, seed: u32) -> impl Iterator<Item = Flying> {
    let minutes = at as f64 / MINUTE as f64;
    WAYS.iter().flat_map(move |way| {
        let block = TAXI_OUT + way.climb + way.cruise + way.descent + TAXI_IN;
        let first = ((minutes - block - way.offset) / way.every).floor() as i64;
        let last = ((minutes - way.offset) / way.every).floor() as i64;
        (first..=last).filter_map(move |departure| {
            let departed = departure as f64 * way.every + way.offset;
            let into = minutes - departed;
            let flown = way.flown(into)?;
            let key = format!("{}-{departure}", way.key);
            // about one departure in five does not fly that day, so the sky is busier at some times
            if plain(&format!("cancelled {key}"), seed) < 0.2 {
                return None;
            }
            let number = i64::from(way.number) * 10 + departure.rem_euclid(10);
            Some(Flying {
                key,
                way,
                callsign: format!("TDV{number:04}"),
                into,
                departed,
                flown,
            })
        })
    })
}

/// An address in the block no state is given, so no real aircraft has it.
fn address(key: &str, seed: u32) -> String {
    format!("f{:05x}", (plain(key, seed) * f64::from(0xf_ffff)) as u32)
}

/// Four octal digits, never one of the emergency codes.
fn squawk(key: &str, seed: u32) -> String {
    let code = format!("{:04o}", (plain(&format!("squawk {key}"), seed) * 4096.0) as u32);
    match code.as_str() {
        "7500" | "7600" | "7700" => "2000".into(),
        _ => code,
    }
}

/// The simulated aircraft at a time: the flights of the timetable, then the circuits.
pub fn flights_at(at: i64, seed: u32) -> Vec<SimFlight> {
    let flight = |hex: String, aircraft_type, flown: Flown| SimFlight {
        hex: hex.into(),
        callsign: None,
        aircraft_type,
        route: None,
        phase: flown.phase,
        departed: None,
        position: flown.at,
        altitude: flown.feet,
        speed: flown.knots,
        track: flown.track.rem_euclid(360.0),
        rate: flown.rate,
    };
    let timetable = flying(at, seed).map(|out| SimFlight {
        callsign: Some(out.callsign.into()),
        route: Some((out.way.from, out.way.to)),
        departed: Some((out.departed * MINUTE as f64) as i64),
        ..flight(address(&out.key, seed), out.way.aircraft_type, out.flown)
    });
    let circuits = CIRCUITS
        .iter()
        .map(|circuit| flight(address(circuit.0, seed), circuit.1, circling(circuit, at)));
    timetable.chain(circuits).collect()
}

/// The simulated aircraft at a time, in the form of an answer to `/v2/point` from the v2 API of
/// readsb, for [`parse_readsb`](crate::parse_readsb).
pub fn simulate_flights(at: i64, seed: u32) -> Value {
    let feet = |flown: &Flown| flown.feet.map_or(json!("ground"), Value::from);
    let rate = |flown: &Flown| whole(flown.rate / 64.0) * 64.0;
    let timetable = flying(at, seed).map(
        |Flying {
             key,
             way,
             callsign,
             into,
             flown,
             ..
         }| {
            let draw = |what: &str| plain(&format!("{what} {key}"), seed);
            let seen = round(plain(&format!("seen {key} {}", at.div_euclid(2000)), seed) * 1.6, 1);
            let gust = if flown.knots == 0.0 {
                0.0
            } else {
                draw("gs") * 6.0 - 3.0
            };
            json!({
                "hex": address(&key, seed),
                "type": "adsb_icao",
                "flight": format!("{callsign:<8}"),
                "t": way.aircraft_type,
                "category": way.airframe.category,
                "alt_baro": feet(&flown),
                "gs": round(flown.knots + gust, 1),
                "track": round(flown.track.rem_euclid(360.0), 2),
                "baro_rate": rate(&flown),
                "squawk": squawk(&key, seed),
                "emergency": "none",
                "lat": round(flown.at.0, 6),
                "lon": round(flown.at.1, 6),
                "seen_pos": seen,
                "seen": round(seen / 2.0, 1),
                "messages": (draw("messages") * 4000.0).floor() + (into * 120.0).floor(),
                "rssi": round(draw("rssi") * 18.0 - 30.0, 1),
            })
        },
    );
    let circuits = CIRCUITS.iter().map(|circuit| {
        let flown = circling(circuit, at);
        json!({
            "hex": address(circuit.0, seed),
            "type": "adsb_icao",
            "t": circuit.1,
            "category": "A1",
            "alt_baro": feet(&flown),
            "gs": flown.knots,
            "track": round(flown.track, 2),
            "baro_rate": rate(&flown),
            "squawk": "7000",
            "lat": round(flown.at.0, 6),
            "lon": round(flown.at.1, 6),
            "seen_pos": 1.2,
            "seen": 0.6,
            "messages": 900,
            "rssi": -27.4,
        })
    });
    let aircraft = timetable.chain(circuits).collect::<Vec<_>>();
    json!({ "now": at, "msg": "No error", "total": aircraft.len(), "ctime": at, "ptime": 1, "ac": aircraft })
}

/// The past positions of each simulated aircraft in the time `back` before a time, by its address.
/// They are in steps, oldest first, without the current position. This is the trail that a watch
/// has after it followed the feed.
pub fn flight_trails(at: i64, seed: u32, back: Duration, step: Duration) -> HashMap<SharedString, Vec<Position>> {
    let step = step.as_millis().max(1) as i64;
    let steps = whole(back.as_millis() as f64 / step as f64) as i64;
    let mut trails = HashMap::<SharedString, Vec<Position>>::new();
    for step in (1..=steps).rev().map(|back| at - back * step) {
        for flight in flights_at(step, seed) {
            let (lat, lon) = flight.position;
            trails
                .entry(flight.hex)
                .or_default()
                .push((round(lat, 6), round(lon, 6)));
        }
    }
    trails
}

/// The start and the end of a simulated flight, by its callsign. No ADS-B message contains the
/// route.
pub fn flight_route(callsign: &str) -> Option<(FlightCity, FlightCity)> {
    let digits = callsign.strip_prefix("TDV").filter(|digits| digits.len() == 4)?;
    let number = digits.parse::<u32>().ok()? / 10;
    let way = WAYS.iter().find(|way| way.number == number)?;
    Some((way.from, way.to))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_flights;

    #[test]
    fn the_sky_is_what_sokkel_ui_draws_from_the_seed() {
        let answer = simulate_flights(1_795_206_345_678, 7);
        assert_eq!(answer["total"], 39);
        let first = json!({
            "hex": "fe5cd0", "type": "adsb_icao", "flight": "TDV1102 ", "t": "A20N", "category": "A3",
            "alt_baro": 19275.0, "gs": 336.5, "track": 245.98, "baro_rate": 2176.0, "squawk": "5314", "emergency": "none",
            "lat": 59.953617, "lon": 9.994978, "seen_pos": 1.5, "seen": 0.8, "messages": 3157.0, "rssi": -19.6,
        });
        assert_eq!(answer["ac"][0], first);
        assert_eq!(parse_flights(&answer).len(), 39);
    }

    #[test]
    fn a_trail_ends_a_step_before_now_and_a_callsign_knows_its_route() {
        let at = 1_795_206_345_678;
        let minute = Duration::from_secs(60);
        let trails = flight_trails(at, 7, minute * 10, minute);
        let before = flights_at(at - 60_000, 7);
        let cruising = before
            .iter()
            .find(|flight| flight.phase == FlightPhase::Cruise)
            .expect("a flight");
        let last = trails[&cruising.hex].last().expect("a trail");
        assert!(distance(*last, cruising.position) < 1.0);
        let route = flight_route(cruising.callsign.as_deref().expect("a callsign"));
        assert_eq!(route, cruising.route);
        assert_eq!((flight_route("TDV9990"), flight_route("ABC1000")), (None, None));
    }
}
