//! A case on a map, drawn with no network: its sites with the zone the collectors watch round each,
//! and its vessels and aircraft where their captures last put them, with the way they came.

use gpui::{Context, Entity as State, SharedString, div, prelude::*, px};
use sokkel_gpui::{PageHeader, ShellPage, SwitchField, Toolbar, TrackAffiliation, TrackKind, col, row, tokens};
use sokkel_gpui_maps::{
    Basemap, LegendEntry, LegendShape, MapCompass, MapControls, MapCoordinates, MapCorner, MapEvent, MapFeature,
    MapLegend, MapRuler, MapState, MapTone, MapView, PointLayer, TrackLayer, Zone, ZoneLayer, destination,
};
use tidevann_shared::Demo as _;

use crate::app::{Casework, Hand};
use crate::desk::CaseView;
use crate::format::counted;
use crate::model::Case;

/// How far round a site its zone reaches, in meters: the reach the collectors call near.
const REACH: f64 = 3000.0;

/// The room the two switches take.
const SWITCHES: f32 = 180.0;

/// A map of a case: where it looks, and what it draws round the sites and the tracks.
pub struct Map {
    state: State<MapState>,
    zones: bool,
    trails: bool,
}

impl Map {
    pub fn new(case: &Case, cx: &mut Context<Casework>) -> Self {
        let state = cx.new(|_| MapState::at(case.region.center, case.region.zoom));
        let id = case.id.clone();
        cx.subscribe(&state, move |app, _, event, cx| {
            let MapEvent::Selected(chosen) = event else { return };
            if *chosen == app.item() {
                return;
            }
            let known = |entity: &&SharedString| app.desk.entities.get(entity).is_some();
            match chosen.as_ref().filter(known) {
                Some(entity) => app.go(&format!("cases/{id}/map/{entity}")),
                None => app.go(&format!("cases/{id}/map")),
            }
            cx.notify();
        })
        .detach();
        Self {
            state,
            zones: true,
            trails: true,
        }
    }
}

pub fn draw(
    app: &Casework,
    view: &CaseView,
    chosen: Option<SharedString>,
    hand: &Hand,
    window: &mut gpui::Window,
    cx: &mut Context<Casework>,
) -> ShellPage {
    let page = ShellPage::new().fill();
    let Some(map) = &app.open.map else { return page };
    if map.state.read(cx).selected() != chosen.as_ref() {
        map.state.update(cx, |map, cx| map.select(chosen, cx));
    }
    let t = tokens(window, cx);
    let sites: Vec<_> = view
        .entities
        .iter()
        .filter_map(|row| Some((row, row.position?)))
        .collect();
    let tracks = view.placed();
    let vessels = tracks.iter().filter(|track| track.kind == TrackKind::Vessel).count();
    let aircraft = tracks.len() - vessels;

    let count = format!(
        "{}, {}, {aircraft} aircraft",
        counted(sites.len(), "site", "sites"),
        counted(vessels, "vessel", "vessels")
    );
    let header = PageHeader::new("header", "Map").count(count).description(
        "Sites where the record puts them, and vessels and aircraft where their latest captures do. Drawn from the \
         map the app carries, with no network.",
    );
    let switch = |id: &'static str, label: &'static str, on: bool, turn: fn(&mut Map, bool)| {
        let turn = hand.hear(move |app: &mut Casework, on: &bool, _, _| {
            if let Some(map) = &mut app.open.map {
                turn(map, *on);
            }
        });
        div()
            .flex_none()
            .child(SwitchField::new(id, label).checked(on).on_change(turn))
    };
    let switches = row()
        .gap(px(16.0))
        .child(switch("zones", "Zones", map.zones, |map, on| map.zones = on))
        .child(switch("trails", "Trails", map.trails, |map, on| map.trails = on));

    let zones = sites.iter().map(|(row, at)| {
        let around = (0..=48).map(|step| destination(*at, f64::from(step) * 7.5, REACH));
        Zone::new(format!("zone-{}", row.id), around).tone(MapTone::Plain)
    });
    let points = sites
        .iter()
        .map(|(row, at)| MapFeature::point(row.id.clone(), *at).label(row.name.clone()));
    let points: Vec<_> = points.collect();
    let (vessel, plane) = (t.color("kind-teal"), t.color("kind-violet"));
    let entry = |label: &'static str, color| LegendEntry::new(label, color).shape(LegendShape::Point);
    let listed = [
        (entry("Sites", t.color("primary")), sites.len()),
        (entry("Vessels", vessel), vessels),
        (entry("Aircraft", plane), aircraft),
    ];
    let (entries, counts): (Vec<_>, Vec<_>) = listed.into_iter().filter(|(_, count)| *count > 0).unzip();
    let legend = MapLegend::new()
        .title("On the map")
        .entries(entries)
        .counts(counts)
        .width(px(176.0))
        .corner(MapCorner::BottomRight);
    let tracks = TrackLayer::new(tracks.iter().cloned())
        .trails(map.trails)
        .labels(true)
        .motion(None)
        .color(TrackAffiliation::Unknown, vessel)
        .color(TrackAffiliation::Neutral, plane);
    let drawn = MapView::new(&map.state, format!("The map of {}", view.row.name))
        .basemap(Basemap::world())
        .controls(MapControls {
            globe: false,
            export: true,
            ..MapControls::default()
        })
        .note(format!(
            "Zones reach {} km round each site: a vessel or aircraft inside one goes on the timeline.",
            REACH / 1000.0
        ))
        .file(format!("{}-map", view.row.id))
        .with(
            ZoneLayer::new(zones)
                .visible(map.zones)
                .interactive(false)
                .labels(false),
        )
        .with(PointLayer::new(points).color("primary").radius(7.0).labels(true))
        .with(tracks)
        .with(MapRuler::new())
        .with(MapCompass::new())
        .with(MapCoordinates::new())
        .with(legend);
    page.child(header).child(
        col()
            .flex_1()
            .min_h_0()
            .gap(px(16.0))
            .child(
                div()
                    .flex_none()
                    .child(Toolbar::new("bar", []).lead(switches, px(SWITCHES))),
            )
            .child(div().flex_1().min_h(px(320.0)).child(drawn)),
    )
}
