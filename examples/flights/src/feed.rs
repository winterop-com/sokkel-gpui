//! The watch's feed: the aircraft now, each with the trail the watch has kept of it, read every two
//! seconds from the simulated flights or, once live is chosen, at the interval chosen from adsb.lol.
//! A live read that fails leaves the simulation running and says why. Nothing here asks anyone:
//! [`Feed::due`] says when the app is to, and [`Feed::answered`] hears what came back.

use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::Duration;

use gpui::SharedString;
use sokkel_gpui_tracking::Position;
use sokkel_gpui_tracking::simulate::{flight_trails, simulate_flights};
use tidevann_shared::order::locale_compare;

use crate::flights::{ADSB_LOL, Flight, SIMULATED, name_of, on_ground, read_flights};
use crate::live::{LiveAnswer, REGION, View};
use crate::prefs::{Prefs, Source};

pub const SECOND: i64 = 1000;
pub const MINUTE: i64 = 60 * SECOND;

/// How often the simulation is read.
pub const SIMULATED_EVERY: i64 = 2 * SECOND;
/// The least time between two live reads, whatever asks for one: the API's fair use.
const LEAST_APART: i64 = 10 * SECOND;
/// How far apart two points of a trail are, at least.
const TRAIL_STEP: i64 = 15 * SECOND;
/// The longest trail kept, the most the settings offer.
const TRAIL_KEPT: i64 = 10 * MINUTE;
/// How long an aircraft the live feed stops naming is kept, as it may come back in the next answer.
const LIVE_GRACE: i64 = 2 * MINUTE;
/// What the web's sky is drawn from.
const SEED: u32 = 0;

/// The simulated aircraft at a moment, read as a live answer is.
pub fn simulated_at(at: i64) -> Vec<Flight> {
    read_flights(&simulate_flights(at, SEED), SIMULATED)
}

/// The simulated aircraft at a moment with their trails, worked out from the moments before it.
pub fn replay_at(at: i64, minutes: u32) -> Vec<Flight> {
    let mut flights = simulated_at(at);
    if minutes > 0 {
        let back = Duration::from_secs(u64::from(minutes) * 60);
        let mut trails = flight_trails(at, SEED, back, Duration::from_millis(TRAIL_STEP as u64));
        for flight in &mut flights {
            flight.trail = trails.remove(&flight.id).unwrap_or_default();
        }
    }
    flights
}

/// Where one aircraft has been, and when it was last named.
struct Kept {
    points: VecDeque<(i64, Position)>,
    seen: i64,
}

pub struct Feed {
    /// When the aircraft were read.
    pub at: i64,
    /// In the order the feed names them.
    pub flights: Rc<Vec<Flight>>,
    /// Their places in that list, by name.
    pub by_name: Rc<Vec<usize>>,
    /// Where they came from.
    pub source: Source,
    /// Live was chosen but cannot be read: why, while the simulation stands in.
    pub fallback: Option<SharedString>,
    /// How many requests the live feed's limit has left today, as its last answer said.
    pub remaining: Option<u32>,
    trails: HashMap<SharedString, Kept>,
    view: View,
    /// The settings it was last told of.
    chosen: Option<(Source, u32, bool)>,
    /// When live is read next.
    next: Option<i64>,
    reading: bool,
    last_live: Option<i64>,
    /// What was shown at the last live read.
    last_read: Option<View>,
}

impl Feed {
    /// The simulation at `now` with ten minutes behind it, so the map opens with trails.
    pub fn begin(prefs: &Prefs, now: i64) -> Self {
        Self::after(None, prefs, now)
    }

    /// Begins anew, as the demo started, yet asks the live feed no sooner than it would have.
    pub fn restart(&mut self, prefs: &Prefs, now: i64) {
        *self = Self::after(self.last_live, prefs, now);
    }

    fn after(last_live: Option<i64>, prefs: &Prefs, now: i64) -> Self {
        let mut feed = Self {
            at: now,
            flights: Rc::default(),
            by_name: Rc::default(),
            source: Source::Simulated,
            fallback: None,
            remaining: None,
            trails: HashMap::new(),
            view: REGION,
            chosen: None,
            next: None,
            reading: false,
            last_live,
            last_read: None,
        };
        feed.follow(prefs, now);
        feed
    }

    /// Takes up the settings: the simulation, or live, the simulation standing in until its first
    /// answer.
    pub fn follow(&mut self, prefs: &Prefs, now: i64) {
        let chosen = (prefs.source, prefs.interval, prefs.running);
        let before = self.chosen.replace(chosen);
        if before == Some(chosen) {
            return;
        }
        self.next = None;
        let was_simulated = before.is_some_and(|(source, ..)| source == Source::Simulated);
        match prefs.source {
            Source::Simulated => {
                if !was_simulated || self.source == Source::Live {
                    self.prime(now);
                }
                self.simulate(None, now);
            }
            Source::Live => {
                if self.flights.is_empty() {
                    self.prime(now);
                    self.simulate(None, now);
                }
                self.schedule(prefs, true, now);
            }
        }
    }

    /// Reads the simulation where a reading is due; whether it did.
    pub fn tick(&mut self, prefs: &Prefs, now: i64) -> bool {
        let due = now.div_euclid(SIMULATED_EVERY) != self.at.div_euclid(SIMULATED_EVERY);
        if !prefs.running || self.source == Source::Live || !due {
            return false;
        }
        self.simulate(self.fallback.clone(), now);
        true
    }

    /// The area the map shows, once it rests. Only one well away from what was read last asks for a
    /// read sooner than the interval.
    pub fn look(&mut self, view: View, prefs: &Prefs, now: i64) {
        if self.view == view {
            return;
        }
        self.view = view;
        if !self.last_read.is_some_and(|read| view.is_near(&read)) {
            self.schedule(prefs, true, now);
        }
    }

    /// Reads live again as soon as it may be, after it failed.
    pub fn retry(&mut self, prefs: &Prefs, now: i64) {
        self.schedule(prefs, true, now);
    }

    fn schedule(&mut self, prefs: &Prefs, soon: bool, now: i64) {
        let wanted = prefs.source == Source::Live && prefs.running;
        self.next = wanted.then(|| {
            let every = LEAST_APART.max(i64::from(prefs.interval) * SECOND);
            let wait = if soon { LEAST_APART } else { every };
            self.last_live.map_or(now, |last| now.max(last + wait))
        });
    }

    /// What live is to be read around now, where it is due; the app answers with [`Feed::answered`].
    pub fn due(&mut self, now: i64) -> Option<View> {
        if self.reading || self.next.is_none_or(|next| next > now) {
            return None;
        }
        self.next = None;
        self.reading = true;
        self.last_live = Some(now);
        self.last_read = Some(self.view);
        Some(self.view)
    }

    pub fn answered(&mut self, answer: Result<LiveAnswer, SharedString>, prefs: &Prefs, now: i64) {
        self.reading = false;
        // live may have been turned off while the answer was on its way
        if prefs.source != Source::Live {
            return;
        }
        match answer {
            Ok(LiveAnswer { body, remaining }) => {
                if self.source != Source::Live {
                    self.trails.clear();
                }
                self.source = Source::Live;
                self.fallback = None;
                self.remaining = remaining;
                self.keep(read_flights(&body, ADSB_LOL), now, LIVE_GRACE);
            }
            Err(why) => self.simulate(Some(why), now),
        }
        self.schedule(prefs, false, now);
    }

    fn simulate(&mut self, fallback: Option<SharedString>, now: i64) {
        self.source = Source::Simulated;
        self.fallback = fallback;
        self.keep(simulated_at(now), now, 0);
    }

    /// Fills the trails with the simulation's last minutes.
    fn prime(&mut self, now: i64) {
        self.trails.clear();
        for then in (now - TRAIL_KEPT..now).step_by(TRAIL_STEP as usize) {
            self.trace(&simulated_at(then), then, 0);
        }
    }

    fn keep(&mut self, flights: Vec<Flight>, at: i64, grace: i64) {
        self.trace(&flights, at, grace);
        let names: Vec<SharedString> = flights.iter().map(name_of).collect();
        let mut by_name: Vec<usize> = (0..flights.len()).collect();
        by_name.sort_by(|a, b| locale_compare(&names[*a], &names[*b], false));
        (self.at, self.flights, self.by_name) = (at, flights.into(), by_name.into());
    }

    /// Adds where the aircraft are at `at` to their trails.
    fn trace(&mut self, flights: &[Flight], at: i64, grace: i64) {
        for flight in flights {
            let kept = self.trails.entry(flight.id.clone()).or_insert_with(|| Kept {
                points: VecDeque::new(),
                seen: at,
            });
            kept.seen = at;
            if kept.points.back().is_none_or(|(last, _)| at - last >= TRAIL_STEP) {
                kept.points.push_back((at, flight.position));
            }
            while kept.points.front().is_some_and(|(first, _)| at - first > TRAIL_KEPT) {
                kept.points.pop_front();
            }
        }
        self.trails.retain(|_, kept| at - kept.seen <= grace);
    }

    pub fn get(&self, id: &str) -> Option<&Flight> {
        self.flights.iter().find(|flight| flight.id == id)
    }

    pub fn airborne(&self) -> usize {
        self.flights.iter().filter(|flight| !on_ground(flight)).count()
    }

    /// The last `minutes` of an aircraft's trail, but for its newest point.
    pub fn trail(&self, id: &str, minutes: u32) -> Vec<Position> {
        let kept = self.trails.get(id).filter(|_| minutes > 0);
        let points = kept.into_iter().flat_map(|kept| &kept.points);
        let recent = points.filter(|(then, _)| self.at - then <= i64::from(minutes) * MINUTE);
        let mut trail: Vec<Position> = recent.map(|(_, at)| *at).collect();
        trail.pop();
        trail
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use sokkel_gpui_tracking::AltitudeBand;
    use tidevann_shared::shots::NOW;

    use super::*;
    use crate::flights::{Phase, altitude, band_key, motion, rate};
    use crate::prefs::Units;

    fn point((lat, lon): &Position) -> String {
        format!("{lat:.6},{lon:.6}")
    }

    /// Everything the pages say of an aircraft, on one line.
    fn line(flight: &Flight, trail: &[Position]) -> String {
        let said = |units| {
            let parts = [motion(flight, units), rate(flight, units), altitude(flight, units)];
            parts.join("|")
        };
        let text = |property| flight.text(property).unwrap_or("-").to_owned();
        let side = format!("{:?}", flight.affiliation).to_lowercase();
        let trail: Vec<String> = trail.iter().map(point).collect();
        [
            flight.id.to_string(),
            name_of(flight).to_string(),
            text("callsign"),
            side,
            AltitudeBand::of(flight).map_or("-", band_key).to_owned(),
            Phase::of(flight).map_or("-", Phase::key).to_owned(),
            said(Units::Aviation),
            said(Units::Metric),
            flight.updated_at.unwrap_or_default().to_string(),
            flight.source.clone().unwrap_or_default().to_string(),
            text("aircraftType"),
            text("squawk"),
            point(&flight.position),
            trail.join(" "),
        ]
        .join(";")
    }

    /// FNV-1a, of 64 bits.
    fn hash(lines: impl Iterator<Item = String>) -> u64 {
        let text = lines.collect::<Vec<_>>().join("\n");
        text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
        })
    }

    /// The hashes are of the same lines written by the web app's own code at the same clock.
    #[test]
    fn the_sky_is_the_webs() {
        let feed = Feed::begin(&Prefs::default(), NOW);
        assert_eq!((feed.flights.len(), feed.airborne()), (41, 32));
        for (minutes, web) in [
            (2, 0xf415_c577_4691_32bf),
            (5, 0x7d9c_5ba9_d763_3e1c),
            (10, 0xaa35_c28a_96c4_fe23),
        ] {
            let lines = feed.flights.iter();
            let lines = lines.map(|flight| line(flight, &feed.trail(&flight.id, minutes)));
            assert_eq!(hash(lines), web, "{minutes} minutes of trail");
        }
        for (back, minutes, web) in [
            (0, 0, 0x9b11_d032_4878_b3bc),
            (0, 5, 0x7d9c_5ba9_d763_3e1c),
            (1_234_000, 0, 0x86c5_9bfd_8a7e_bd7f),
            (1_234_000, 5, 0x666b_2896_cb23_49be),
            (3_600_000, 0, 0x26bb_b42e_f524_d072),
            (3_600_000, 5, 0xf336_5676_e85e_fa66),
        ] {
            let lines = replay_at(NOW - back, minutes);
            let lines = lines.iter().map(|flight| line(flight, &flight.trail));
            assert_eq!(hash(lines), web, "{back} ms back, {minutes} minutes of trail");
        }
    }

    fn live(interval: u32) -> Prefs {
        Prefs {
            source: Source::Live,
            interval,
            ..Prefs::default()
        }
    }

    fn answer(ids: &[&str]) -> Result<LiveAnswer, SharedString> {
        let aircraft = |id: &&str| json!({ "hex": id, "flight": "EXA12", "lat": 60.0, "lon": 5.0, "alt_baro": 9000 });
        Ok(LiveAnswer {
            body: json!({ "ac": ids.iter().map(aircraft).collect::<Vec<_>>() }),
            remaining: Some(412),
        })
    }

    #[test]
    fn the_simulation_goes_on_every_two_seconds_unless_it_is_held() {
        let mut prefs = Prefs::default();
        let mut feed = Feed::begin(&prefs, NOW);
        assert!(!feed.tick(&prefs, NOW + SECOND));
        assert!(feed.tick(&prefs, NOW + 2 * SECOND));
        prefs.running = false;
        feed.follow(&prefs, NOW + 3 * SECOND);
        assert!(!feed.tick(&prefs, NOW + MINUTE));
        assert_eq!(feed.at, NOW + 3 * SECOND, "read once as it is held");
        assert_eq!(feed.due(NOW + MINUTE), None);
    }

    #[test]
    fn live_is_asked_only_once_it_is_chosen() {
        let mut prefs = Prefs::default();
        let mut feed = Feed::begin(&prefs, NOW);
        feed.retry(&prefs, NOW);
        assert_eq!(feed.due(NOW), None);
        prefs = live(30);
        feed.follow(&prefs, NOW);
        assert_eq!(feed.due(NOW), Some(REGION));
        assert_eq!(feed.due(NOW), None, "one at a time");
        assert_eq!(feed.source, Source::Simulated, "standing in until it answers");
        feed.answered(answer(&["47a1b2"]), &prefs, NOW + SECOND);
        assert_eq!((feed.source, feed.flights.len()), (Source::Live, 1));
        assert_eq!(feed.remaining, Some(412));
        assert_eq!(feed.flights[0].source.as_deref(), Some(ADSB_LOL));
        assert!(!feed.tick(&prefs, NOW + 4 * SECOND));
        assert_eq!(feed.due(NOW + 29 * SECOND), None);
        assert!(feed.due(NOW + 30 * SECOND).is_some());
        // back to the simulation while an answer is on its way
        prefs.source = Source::Simulated;
        feed.follow(&prefs, NOW + 31 * SECOND);
        feed.answered(answer(&["47a1b2"]), &prefs, NOW + 32 * SECOND);
        assert_eq!((feed.source, feed.fallback.clone()), (Source::Simulated, None));
        assert_eq!(feed.due(NOW + MINUTE), None);
        assert!(feed.trail(&feed.flights[0].id, 10).len() > 30, "with its trails again");
    }

    #[test]
    fn a_failed_read_leaves_the_simulation_and_is_tried_again() {
        let prefs = live(15);
        let mut feed = Feed::begin(&prefs, NOW);
        assert_eq!(feed.flights.len(), 41);
        assert!(feed.due(NOW).is_some());
        feed.answered(Err("No.".into()), &prefs, NOW + SECOND);
        assert_eq!(
            (feed.source, feed.fallback.as_deref()),
            (Source::Simulated, Some("No."))
        );
        assert!(feed.tick(&prefs, NOW + 4 * SECOND));
        assert_eq!(feed.fallback.as_deref(), Some("No."), "still said");
        feed.retry(&prefs, NOW + 5 * SECOND);
        assert_eq!(feed.due(NOW + 9 * SECOND), None, "never within ten seconds");
        assert!(feed.due(NOW + 10 * SECOND).is_some());
        feed.answered(answer(&["47a1b2"]), &prefs, NOW + 11 * SECOND);
        assert_eq!((feed.source, feed.fallback.clone()), (Source::Live, None));
        feed.restart(&prefs, NOW + 12 * SECOND);
        assert_eq!(feed.due(NOW + 13 * SECOND), None, "nor after a reset");
    }

    #[test]
    fn a_map_moved_far_asks_sooner() {
        let prefs = live(60);
        let mut feed = Feed::begin(&prefs, NOW);
        feed.due(NOW);
        feed.answered(answer(&[]), &prefs, NOW + SECOND);
        let near = View {
            center: (59.6, 6.8),
            ..REGION
        };
        feed.look(near, &prefs, NOW + 5 * SECOND);
        assert_eq!(feed.due(NOW + 20 * SECOND), None);
        let far = View {
            center: (66.0, 13.0),
            ..REGION
        };
        feed.look(far, &prefs, NOW + 21 * SECOND);
        assert_eq!(feed.due(NOW + 21 * SECOND), Some(far));
    }

    #[test]
    fn an_aircraft_live_stops_naming_keeps_its_trail_a_while() {
        let prefs = live(15);
        let mut feed = Feed::begin(&prefs, NOW);
        let mut read = |ids: &[&str], after: i64| {
            feed.due(NOW + after);
            feed.answered(answer(ids), &prefs, NOW + after);
            feed.trails.len()
        };
        assert_eq!(read(&["47a1b2", "47a1b3"], 0), 2);
        assert_eq!(read(&["47a1b2"], 2 * MINUTE), 2);
        assert_eq!(read(&["47a1b2"], 2 * MINUTE + 15 * SECOND), 1);
    }
}
