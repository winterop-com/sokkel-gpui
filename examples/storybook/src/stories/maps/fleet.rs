//! Tidevann's harbor watch: three harbors on a coast, what moves between them, and the areas the
//! watch keeps.

use sokkel_gpui::{TrackAffiliation, TrackKind};
use sokkel_gpui_maps::{MapTone, Position, Track, Zone, ZoneEdge, ZoneFill, arc, bearing, destination, distance};

use super::scene::{HARBOR, JUNIPER, LARKSPUR};

/// One thing the watch follows: who it is, and the loop of waypoints it goes round at a steady
/// speed, starting a share of the way round.
pub struct Route {
    id: String,
    label: String,
    affiliation: TrackAffiliation,
    kind: TrackKind,
    knots: f64,
    waypoints: Vec<Position>,
    start: f64,
}

fn route(
    id: &str,
    label: &str,
    affiliation: TrackAffiliation,
    kind: TrackKind,
    knots: f64,
    waypoints: &[Position],
    start: f64,
) -> Route {
    Route {
        id: id.into(),
        label: label.into(),
        affiliation,
        kind,
        knots,
        waypoints: waypoints.to_vec(),
        start,
    }
}

pub fn routes() -> Vec<Route> {
    use TrackAffiliation::{Friend, Hostile, Neutral, Pending, Unknown};
    use TrackKind::{Aircraft, Sensor, Vehicle, Vessel};
    vec![
        route(
            "pilot-2",
            "Pilot 2",
            Friend,
            Vessel,
            14.0,
            &[(60.38, 4.6), (60.33, 4.35), (60.5, 4.3), (60.52, 4.6)],
            0.0,
        ),
        route(
            "patrol-7",
            "Patrol 7",
            Friend,
            Vessel,
            22.0,
            &[(60.45, 4.5), (61.4, 4.3), (62.3, 4.7), (61.4, 4.3)],
            0.1,
        ),
        route(
            "tug-ada",
            "Tug Ada",
            Friend,
            Vessel,
            8.0,
            &[(59.02, 5.35), (59.1, 5.15), (59.2, 5.25)],
            0.0,
        ),
        route(
            "survey-1",
            "Survey 1",
            Friend,
            Aircraft,
            180.0,
            &[(59.6, 4.2), (61.6, 4.2), (61.6, 3.6), (59.6, 3.6)],
            0.3,
        ),
        route(
            "contact-14",
            "Contact 14",
            Hostile,
            Vessel,
            16.0,
            &[(60.9, 3.9), (60.7, 4.5), (60.2, 4.3)],
            0.2,
        ),
        route(
            "ferry-juniper",
            "Ferry Juniper",
            Neutral,
            Vessel,
            20.0,
            &[
                (59.05, 5.15),
                (59.6, 4.8),
                (60.3, 4.8),
                (60.42, 4.85),
                (60.3, 4.8),
                (59.6, 4.8),
            ],
            0.35,
        ),
        route(
            "cargo-larkspur",
            "Cargo Larkspur",
            Neutral,
            Vessel,
            12.0,
            &[(62.55, 5.75), (62.9, 4.6), (63.3, 3.4), (62.9, 4.6)],
            0.15,
        ),
        route(
            "flight-312",
            "Flight 312",
            Neutral,
            Aircraft,
            420.0,
            &[(59.1, 5.6), (62.4, 6.1)],
            0.4,
        ),
        route(
            "contact-9",
            "Contact 9",
            Unknown,
            Vessel,
            10.0,
            &[(59.4, 4.1), (59.3, 4.4), (59.6, 4.6)],
            0.0,
        ),
        route(
            "track-21",
            "Track 21",
            Unknown,
            Aircraft,
            260.0,
            &[(61.0, 2.6), (61.9, 4.4), (62.6, 3.0)],
            0.5,
        ),
        route(
            "new-33",
            "New 33",
            Pending,
            Vessel,
            9.0,
            &[(61.75, 4.4), (61.95, 4.7), (61.7, 4.55)],
            0.0,
        ),
        route(
            "shore-3",
            "Shore unit 3",
            Friend,
            Vehicle,
            30.0,
            &[(60.45, 5.5), (60.6, 6.0), (60.4, 6.4)],
            0.0,
        ),
        route("radar-harbor", "Harbor radar", Friend, Sensor, 0.0, &[HARBOR], 0.0),
        route("radar-juniper", "Juniper radar", Friend, Sensor, 0.0, &[JUNIPER], 0.0),
        route(
            "radar-larkspur",
            "Larkspur radar",
            Friend,
            Sensor,
            0.0,
            &[LARKSPUR],
            0.0,
        ),
    ]
}

/// Meters a minute in a knot.
const KNOT: f64 = 1852.0 / 60.0;

/// Where a route stands after `minute` minutes, and the way it is going.
fn along(route: &Route, minute: f64) -> (Position, Option<f64>) {
    let points = &route.waypoints;
    if points.len() == 1 || route.knots == 0.0 {
        return (points[0], None);
    }
    let legs: Vec<(Position, Position, f64)> = (0..points.len())
        .map(|i| {
            let (from, to) = (points[i], points[(i + 1) % points.len()]);
            (from, to, distance(from, to))
        })
        .collect();
    let total: f64 = legs.iter().map(|leg| leg.2).sum();
    let mut left = (route.start * total + route.knots * KNOT * minute).rem_euclid(total);
    for &(from, to, meters) in &legs {
        if left <= meters {
            let position = destination(from, bearing(from, to), left);
            let heading = if meters - left < 1.0 {
                bearing(from, to)
            } else {
                bearing(position, to)
            };
            return (position, Some(heading));
        }
        left -= meters;
    }
    (legs[0].0, Some(bearing(legs[0].0, legs[0].1)))
}

/// The harbor watch at `minute`, each track's trail the twelve reports before it.
pub fn watch_at(minute: f64, trails: bool, routes: &[Route]) -> Vec<Track> {
    routes
        .iter()
        .map(|route| {
            let (position, heading) = along(route, minute);
            let mut track =
                Track::new(route.id.clone(), position, route.affiliation, route.kind).label(route.label.clone());
            if let Some(heading) = heading {
                track = track.heading(heading as f32);
            }
            let moving = route.knots > 0.0 && route.waypoints.len() > 1;
            if trails && moving {
                let every = if route.kind == TrackKind::Aircraft { 0.5 } else { 5.0 };
                track = track.trail((0..12).map(|i| along(route, minute - (12 - i) as f64 * every).0));
            }
            track
        })
        .collect()
}

/// A small seeded generator, so the busy day is the same every time.
fn seeded(seed: u32) -> impl FnMut() -> f64 {
    let mut state = seed;
    move || {
        state = state.wrapping_add(0x6d2b_79f5);
        let mut t = state;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
}

/// A busy day off the coast: `count` small loops at sea gathered near the three harbors.
pub fn dense_routes(count: usize) -> Vec<Route> {
    let mut next = seeded(20_261_120);
    let centers = [(60.4, 4.85), (59.05, 5.2), (62.6, 5.6)];
    (0..count)
        .map(|i| {
            let center = centers[i % centers.len()];
            let reach = 4_000.0 + next() * 30_000.0;
            let from = destination(center, next() * 360.0, reach);
            let to = destination(from, next() * 360.0, 2_000.0 + next() * 6_000.0);
            let aircraft = next() < 0.1;
            let share = next();
            let affiliation = [
                (TrackAffiliation::Neutral, 0.5),
                (TrackAffiliation::Friend, 0.22),
                (TrackAffiliation::Unknown, 0.16),
                (TrackAffiliation::Pending, 0.1),
                (TrackAffiliation::Hostile, 0.02),
            ]
            .iter()
            .scan(0.0, |sum, &(a, part)| {
                *sum += part;
                Some((a, *sum))
            })
            .find(|(_, upto)| share < *upto)
            .map_or(TrackAffiliation::Neutral, |(a, _)| a);
            let knots = if aircraft { 140.0 } else { 6.0 + next() * 14.0 };
            Route {
                id: format!("dense-{i}"),
                label: format!("{} {}", if aircraft { "Flight" } else { "Vessel" }, 100 + i),
                affiliation,
                kind: if aircraft {
                    TrackKind::Aircraft
                } else {
                    TrackKind::Vessel
                },
                knots,
                waypoints: vec![from, to],
                start: next(),
            }
        })
        .collect()
}

/// The areas the watch keeps: an anchorage, a closed area round the hostile contact's waters, a
/// patrol box, a survey area and the pilots' boarding ground.
pub fn zones() -> Vec<Zone> {
    vec![
        Zone::new(
            "anchorage",
            [(60.3, 4.72), (60.29, 4.9), (60.42, 4.95), (60.48, 4.82), (60.4, 4.7)],
        )
        .label("Anchorage")
        .tone(MapTone::Neutral),
        Zone::new(
            "closed-area",
            [(60.95, 3.7), (61.05, 4.35), (60.7, 4.7), (60.1, 4.45), (60.15, 3.95)],
        )
        .label("Closed area")
        .tone(MapTone::Hostile)
        .fill(ZoneFill::Hatched)
        .edge(ZoneEdge::Dashed),
        Zone::new("patrol-box", [(61.25, 4.75), (61.25, 5.6), (62.35, 5.6), (62.35, 4.75)])
            .label("Patrol box")
            .tone(MapTone::Friend)
            .fill(ZoneFill::None)
            .edge(ZoneEdge::Dashed),
        Zone::new("survey-area", [(61.3, 3.1), (61.3, 3.9), (62.0, 3.9), (62.0, 3.1)])
            .label("Survey area")
            .tone(MapTone::Unknown)
            .fill(ZoneFill::Hatched),
        Zone::new("boarding", arc((60.1, 4.72), 8_000.0, 0.0, 360.0, 48)).label("Pilot boarding"),
    ]
}
