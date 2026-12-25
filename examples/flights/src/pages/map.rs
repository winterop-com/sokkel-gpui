//! The map of the area: every aircraft turned to its track, painted by altitude or by side, its
//! trail behind it. A press picks one, Follow keeps it in the middle, and the ruler, go to, the
//! compass and the pointer's position stand in the corners. As a globe it shows each aircraft's
//! route ahead along its great circle.

use std::time::Duration;

use gpui::{App, AppContext as _, Context, IntoElement, SharedString, Window, div, prelude::*};
use sokkel_gpui::{TrackAffiliation, tokens};
use sokkel_gpui_maps::{
    Basemap, LinkLayer, MapCompass, MapControls, MapCoordinates, MapEvent, MapFollow, MapGoTo, MapLink, MapRuler,
    MapState, MapView, destination,
};

use super::{SideName, layer, legend};
use crate::app::{Flights, Hand};
use crate::flights::{Flight, map_track, name_of};
use crate::live::REGION;
use crate::prefs::{ColorBy, Source};

/// The watch's own flights, everyone else's, and those giving no callsign.
const SIDES: &[SideName] = &[
    (TrackAffiliation::Friend, "Tidevann"),
    (TrackAffiliation::Neutral, "Other"),
    (TrackAffiliation::Unknown, "No callsign"),
];

/// How far ahead a route is drawn: where the aircraft gets to in this many seconds at its speed.
const AHEAD: f64 = 3600.0;

/// How long an aircraft glides to where it was read next: a little under the simulation's two seconds,
/// and longer between live reads.
fn glide(source: Source) -> Duration {
    Duration::from_millis(match source {
        Source::Simulated => 1600,
        Source::Live => 2000,
    })
}

/// Opens the map over the region, as its page comes, and has it pick the flight the address names.
pub fn open(app: &mut Flights, window: &mut Window, cx: &mut Context<Flights>) {
    let picked = app.picked().map(|id| SharedString::from(id.to_owned()));
    let Some(map) = &app.map else {
        let state = MapState::at(REGION.center, REGION.zoom);
        let map = cx.new(|_| match picked {
            Some(picked) => state.selecting(picked),
            None => state,
        });
        cx.subscribe(&map, |app: &mut Flights, _, event, cx| {
            if let MapEvent::Selected(chosen) = event
                && chosen.as_deref() != app.picked()
            {
                app.pick(chosen.as_deref());
                cx.notify();
            }
        })
        .detach();
        app.map = Some(map);
        // the panel lists what is in view, which is known once the map has been laid out
        let app = cx.weak_entity();
        window.defer(cx, move |_, cx| {
            app.update(cx, |_, cx| cx.notify()).ok();
        });
        return;
    };
    if map.read(cx).selected() != picked.as_ref() {
        map.update(cx, |map, cx| map.select(picked, cx));
    }
}

/// The great circle an airborne aircraft flies along from where it is, on the heading and at the
/// speed it reports.
fn route_ahead(flight: &Flight, color_by: ColorBy) -> Option<MapLink> {
    let speed = flight.speed.filter(|speed| *speed >= 30.0)?;
    let to = destination(flight.position, flight.heading?, speed * AHEAD);
    let link = MapLink::new(format!("route:{}", flight.id), flight.position, to);
    Some(match color_by {
        ColorBy::Altitude => link,
        ColorBy::Affiliation => link.tone(flight.affiliation.into()),
    })
}

pub fn draw(app: &Flights, hand: &Hand, window: &mut Window, cx: &App) -> impl IntoElement + use<> {
    let page = div().size_full();
    let Some(map) = &app.map else { return page };
    let (feed, prefs) = (&app.feed, &app.prefs);
    let tracks: Vec<_> = feed
        .flights
        .iter()
        .map(|flight| map_track(flight, feed.trail(&flight.id, prefs.trail), prefs))
        .collect();
    let globe = map.read(cx).is_globe();
    let routes = feed.flights.iter().filter(|_| globe);
    let routes = routes.filter_map(|flight| route_ahead(flight, prefs.color_by));
    let unit = prefs.units.distance();
    let glide = glide(feed.source);
    let key = legend(&tracks, prefs, SIDES);
    let controls = MapControls {
        globe: true,
        ..MapControls::default()
    };
    let view = MapView::new(map, "Flight watch")
        .basemap(Basemap::world())
        .controls(controls)
        .framed(false)
        .file("flight-watch")
        .with(LinkLayer::new(routes).dashed(true).interactive(false))
        .with(layer(tracks, prefs, &tokens(window, cx)).transition(glide))
        .with(MapRuler::new().unit(unit))
        .with(MapCompass::new())
        .with(MapGoTo::new().zoom(9.0))
        .with(
            MapCoordinates::new()
                .format(prefs.coordinates.into())
                .scale(true)
                .unit(unit),
        );
    let view = match app.followed_flight() {
        Some(flight) => view.with(
            MapFollow::new(flight.position, name_of(flight))
                .zoom(8.0)
                .duration(glide)
                .on_release(hand.hear(|app, _, _, _| app.followed = None)),
        ),
        None => view,
    };
    page.child(view.with(key))
}
