//! The last hour of the simulation played back: the map as it was at the moment the playhead
//! stands on, trails included, over the timeline with its strip of how busy each two minutes was.
//! Live reads are not kept, so with live on the history is still the simulation's.

use std::time::Duration;

use gpui::{App, AppContext as _, Context, Entity, Window, div, prelude::*, px};
use sokkel_gpui::{PageHeader, ShellPage, TrackAffiliation, now, tokens, zone};
use sokkel_gpui_maps::{Basemap, MapCoordinates, MapState, MapView};
use sokkel_gpui_media::PlaybackTimeline;

use super::{SideName, layer, legend};
use crate::app::{Flights, Hand};
use crate::feed::{MINUTE, SECOND, SIMULATED_EVERY, replay_at, simulated_at};
use crate::flights::{Flight, clock, map_track, on_ground};
use crate::live::REGION;
use crate::prefs::Source;

const HOUR: i64 = 60 * MINUTE;
/// The activity strip's bins: one bar for every two minutes of the hour.
const BIN: i64 = 2 * MINUTE;

const SIDES: &[SideName] = &[
    (TrackAffiliation::Friend, "Tidevann"),
    (TrackAffiliation::Unknown, "No callsign"),
];

/// How many aircraft were airborne in each two minutes of the hour before `to`.
pub fn activity(to: i64) -> Vec<f64> {
    let airborne = |at| {
        let flights = simulated_at(at);
        flights.iter().filter(|flight| !on_ground(flight)).count() as f64
    };
    (0..HOUR / BIN)
        .map(|bin| airborne(to - HOUR + bin * BIN + BIN / 2))
        .collect()
}

/// What the page keeps while it is shown.
pub struct History {
    map: Entity<MapState>,
    /// The clock played back up to, which goes on every two seconds.
    now: i64,
    /// The moment looked back at; none at the live edge.
    pub shown_at: Option<i64>,
    /// The minute the strip was worked out for, and its bars.
    busy: (i64, Vec<f64>),
    /// The moment and the minutes of trail the aircraft were worked out for, and the aircraft.
    then: (i64, u32),
    flights: Vec<Flight>,
}

impl History {
    /// Moves the clock on; whether it did.
    pub fn go_on(&mut self, now: i64) -> bool {
        let due = now.div_euclid(SIMULATED_EVERY) != self.now.div_euclid(SIMULATED_EVERY);
        if due {
            self.now = now;
        }
        due
    }

    /// The moment drawn, at its whole second: played back, the map is not worked out every frame.
    fn moment(&self) -> i64 {
        self.shown_at.unwrap_or(self.now).div_euclid(SECOND) * SECOND
    }

    /// Works out what changed since it was last drawn.
    fn catch_up(&mut self, trail: u32) {
        let minute = self.now.div_euclid(MINUTE) * MINUTE;
        if self.busy.0 != minute {
            self.busy = (minute, activity(minute + MINUTE));
        }
        let then = (self.moment(), trail);
        if self.then != then {
            self.then = then;
            self.flights = replay_at(then.0, trail);
        }
    }
}

/// Opens the page at the live edge, or works out what moved since.
pub fn open(app: &mut Flights, cx: &mut Context<Flights>) {
    let trail = app.prefs.trail;
    let history = app.history.get_or_insert_with(|| History {
        map: cx.new(|_| MapState::at(REGION.center, REGION.zoom - 0.3)),
        now: now(cx),
        shown_at: None,
        busy: (i64::MIN, Vec::new()),
        then: (i64::MIN, 0),
        flights: Vec::new(),
    });
    history.catch_up(trail);
}

pub fn draw(app: &Flights, hand: &Hand, window: &mut Window, cx: &App) -> ShellPage {
    let page = ShellPage::new().fill();
    let Some(history) = &app.history else { return page };
    let prefs = &app.prefs;
    let flights = &history.flights;
    let tracks: Vec<_> = flights
        .iter()
        .map(|flight| map_track(flight, flight.trail.clone(), prefs))
        .collect();
    let airborne = flights.iter().filter(|flight| !on_ground(flight)).count();
    let here = zone(cx);
    let when = match history.shown_at {
        None => "Now".to_owned(),
        Some(_) => clock(history.moment(), prefs, &here),
    };
    let live = match prefs.source {
        Source::Simulated => "",
        Source::Live => ". Live reads are not kept, so this plays back the simulation.",
    };
    let header = PageHeader::new("header", "History").description(format!(
        "{when}: {airborne} airborne, {} on the ground{live}",
        flights.len() - airborne
    ));
    let glide = Duration::from_millis(if history.shown_at.is_none() { 1600 } else { 0 });
    let key = legend(&tracks, prefs, SIDES);
    let map = MapView::new(&history.map, "Flight history")
        .basemap(Basemap::world())
        .turns(false)
        .file("flight-history")
        .with(layer(tracks, prefs, &tokens(window, cx)).transition(glide))
        .with(MapCoordinates::new().format(prefs.coordinates.into()))
        .with(key);
    let timeline = PlaybackTimeline::new("timeline", history.now - HOUR, history.now)
        .label("Flight watch")
        .value(history.shown_at)
        .activity(history.busy.1.iter().copied())
        .zone(prefs.zone(&here))
        .on_change(hand.hear(|app, at: &Option<i64>, _, _| {
            if let Some(history) = &mut app.history {
                history.shown_at = *at;
            }
        }));
    page.child(header)
        .child(div().flex_1().min_h(px(0.0)).child(map))
        .child(timeline)
}

#[cfg(test)]
mod tests {
    use tidevann_shared::shots::NOW;

    use super::*;

    /// The web's own bars at the same clock.
    #[test]
    fn the_strip_is_the_webs() {
        let web = [
            33, 35, 34, 35, 34, 33, 30, 31, 32, 32, 33, 35, 34, 35, 33, 30, 33, 34, 37, 36, 35, 35, 37, 38, 35, 35, 35,
            35, 34, 32,
        ];
        assert_eq!(activity(NOW + MINUTE), web.map(f64::from));
    }
}
