//! The map's side panel: the flight picked, with Follow, and the aircraft in view as a list whose
//! press picks one on the map.

use gpui::{AnyElement, App, IntoElement, SharedString, prelude::*};
use sokkel_gpui::{
    Button, ChipTone, ControlSize, DescriptionList, Fact, PageState, PaneTab, PanelSection, RosterTrack, SidePanel,
    TrackCard, TrackRoster, TrackState, icons,
};
use sokkel_gpui_maps::{Hemispheres, format_coordinates};
use sokkel_gpui_tracking::AltitudeBand;
use sokkel_gpui_tracking::simulate::flight_route;

use crate::app::{Flights, Hand, PanelTab};
use crate::flights::{
    ADSB_LOL, Flight, Phase, altitude, band_name, heading, is_simulated, motion, name_of, rate, speed,
};
use crate::live::{REGION, View};
use crate::prefs::{Prefs, Units};

/// A flight as the list has it.
fn roster_track(flight: &Flight, units: Units) -> RosterTrack {
    RosterTrack::new(flight.id.clone(), name_of(flight), flight.kind, flight.affiliation)
        .heading(flight.heading.map(|heading| heading as f32))
        .states(Phase::of(flight).map(Phase::name))
        .detail(motion(flight, units))
        .updated_at(flight.updated_at)
}

/// What is known of one flight: its card, then its values in the units chosen.
fn details(flight: &Flight, at: i64, prefs: &Prefs, cx: &App) -> [AnyElement; 2] {
    let units = prefs.units;
    let source = match is_simulated(flight) {
        true => TrackState::from("Simulated"),
        false => TrackState::new("Live", ChipTone::Info),
    };
    let phase = Phase::of(flight).map(|phase| TrackState::from(phase.name()));
    let callsign = flight.text("callsign");
    let card = TrackCard::new("card", name_of(flight), flight.kind, flight.affiliation)
        .code(callsign.map(|_| flight.id.clone()))
        .heading(flight.heading.map(|heading| heading as f32))
        .states([source].into_iter().chain(phase))
        .detail(SharedString::from(motion(flight, units)))
        .updated_at(flight.updated_at)
        .now(at);

    let fact = |term: &'static str, value: String| match value.is_empty() {
        true => Fact::missing(term),
        false => Fact::new(term, value),
    };
    let text = |property: &str| flight.text(property).unwrap_or_default().to_owned();
    let route = callsign.filter(|_| is_simulated(flight)).and_then(flight_route);
    let route = route.map(|(from, to)| Fact::new("Route", format!("{} to {}", from.name, to.name)));
    let band = AltitudeBand::of(flight).map(|band| Fact::new("Band", band_name(band, units)));
    let position = format_coordinates(flight.position, prefs.coordinates.into(), &Hemispheres::said(cx));
    let source = if is_simulated(flight) { "Simulated" } else { ADSB_LOL };
    let facts = [
        route,
        Some(fact("Altitude", altitude(flight, units)).numeric()),
        band,
        Some(fact("Speed", speed(flight, units)).numeric()),
        Some(fact("Vertical rate", rate(flight, units)).numeric()),
        Some(fact("Track", heading(flight)).numeric()),
        Some(fact("Squawk", text("squawk")).code()),
        Some(fact("Type", text("aircraftType")).code()),
        Some(Fact::new("Address", flight.id.clone()).code()),
        Some(Fact::new("Position", position).code()),
        Some(Fact::new("Source", source)),
    ];
    let facts = DescriptionList::new(facts.into_iter().flatten()).small();
    [card.into_any_element(), facts.into_any_element()]
}

fn flight(app: &Flights, hand: &Hand, cx: &App) -> AnyElement {
    let Some(flight) = app.picked().and_then(|id| app.feed.get(id)) else {
        let words = "Pick an aircraft on the map, or in the aircraft in view.";
        return PageState::empty("none", words).into_any_element();
    };
    let follow = match app.follows(&flight.id) {
        true => Button::new("follow", "Following").secondary(),
        false => Button::new("follow", "Follow").outline(),
    };
    let id = flight.id.clone();
    let follow = follow
        .icon(icons::CROSSHAIR)
        .size(ControlSize::Sm)
        .on_click(hand.press(move |app, _, _| app.turn_follow(&id)));
    PanelSection::new(name_of(flight))
        .action(follow)
        .last(true)
        .children(details(flight, app.feed.at, &app.prefs, cx))
        .into_any_element()
}

pub fn draw(app: &Flights, hand: &Hand, cx: &App) -> SidePanel {
    let view = app.map.as_ref().and_then(|map| View::of(map.read(cx)));
    let view = view.unwrap_or(REGION);
    let in_view: Vec<&Flight> = app
        .feed
        .flights
        .iter()
        .filter(|flight| view.holds(flight.position))
        .collect();
    let mut one = PaneTab::new("flight", "Flight").icon(icons::PLANE);
    let mut all = PaneTab::new("in-view", format!("In view ({})", in_view.len())).icon(icons::LIST);
    let shown = match app.tab {
        PanelTab::Flight => {
            one = one.content(flight(app, hand, cx));
            "flight"
        }
        PanelTab::InView => {
            let tracks = in_view.iter().map(|flight| roster_track(flight, app.prefs.units));
            let picked = app.picked().and_then(|id| app.feed.get(id));
            let roster = TrackRoster::new("in-view", "Aircraft in view", tracks)
                .unframed()
                .now(app.feed.at)
                .selected(picked.map(|flight| flight.id.clone()))
                .on_select(hand.hear(|app, id: &SharedString, _, _| {
                    app.pick(Some(id));
                    app.tab = PanelTab::Flight;
                }));
            all = all.content(roster);
            "in-view"
        }
    };
    SidePanel::new("flights", [one, all])
        .value(SharedString::from(shown))
        .on_change(hand.hear(|app, tab: &SharedString, _, _| {
            app.tab = match tab.as_ref() {
                "in-view" => PanelTab::InView,
                _ => PanelTab::Flight,
            };
        }))
}
