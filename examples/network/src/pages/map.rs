//! Every remote host this machine talks to, placed where the lookup says, with a link from home to
//! each: colored by the state of the host's connections or by the process that moves the most with
//! it. A host or a link picked shows the host's connections in the side panel.

use std::time::Duration;

use gpui::{App, AppContext as _, Context, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{PageHeader, ShellPage, TrackAffiliation, TrackKind, tokens};
use sokkel_gpui_maps::{
    Basemap, LegendEntry, LegendShape, LinkLayer, MapCompass, MapControls, MapCoordinates, MapCorner, MapEvent,
    MapLegend, MapLink, MapRuler, MapState, MapTone, MapView, Track, TrackLayer,
};
use sokkel_gpui_tracking::flow_tracks;

use super::choose;
use crate::app::{Hand, Network};
use crate::model::{ColorBy, home_of};
use crate::tones::Coloring;

/// What a remote host's address is after on the map, so nothing else there can be one.
const FLOW: &str = "flow:";

/// Opens the map where home is, as its page comes, and has it show the host the app has picked.
pub fn open(app: &mut Network, cx: &mut Context<Network>) {
    let picked = app
        .picked
        .as_ref()
        .map(|host| SharedString::from(format!("{FLOW}{host}")));
    let Some(map) = &app.map else {
        let (_, east) = home_of(&app.prefs.home).at;
        let state = MapState::at((28.0, east - 20.0), 1.0);
        let map = cx.new(|_| match picked {
            Some(picked) => state.selecting(picked),
            None => state,
        });
        cx.subscribe(&map, |app: &mut Network, _, event, cx| {
            if let MapEvent::Selected(chosen) = event {
                let address = chosen.as_ref().and_then(|id| id.strip_prefix(FLOW));
                app.picked = address.map(|address| address.to_owned().into());
                cx.notify();
            }
        })
        .detach();
        app.map = Some(map);
        return;
    };
    if map.read(cx).selected() != picked.as_ref() {
        map.update(cx, |map, cx| map.select(picked, cx));
    }
}

pub fn draw(app: &Network, hand: &Hand, window: &mut Window, cx: &App) -> ShellPage {
    let page = ShellPage::new().fill();
    let Some(map) = &app.map else { return page };
    let t = tokens(window, cx);
    let (shown, home) = (app.shown(), home_of(&app.prefs.home).at);
    let coloring = Coloring::new(app.prefs.color_by, &shown.connections);

    let (placed, links) = flow_tracks(&shown.remotes, home);
    let host = |track: &sokkel_gpui_tracking::Track| {
        let tone = coloring.tone(shown.to(track.text("address").unwrap_or_default()));
        let place = track.text("place").unwrap_or_default();
        let city = place.split(',').next().unwrap_or(place).to_owned();
        Track::new(track.id.clone(), track.position, tone, TrackKind::Other).label(city)
    };
    let hosts: Vec<Track> = placed.iter().map(host).collect();
    let links = links.into_iter().zip(&hosts);
    let links = links.map(|(link, host)| MapLink::new(link.id, link.from, link.to).tone(host.affiliation.into()));
    let slots = &coloring.slots;
    let count = |tone| hosts.iter().filter(|host| host.affiliation == tone).count();
    let counts: Vec<_> = slots.iter().map(|slot| count(slot.tone)).collect();

    let header = PageHeader::new("header", "Map")
        .count(format!("{} of {} hosts placed", hosts.len(), shown.remotes.len()))
        .action(choose(
            "color-by",
            "Color by",
            [(ColorBy::State, "State"), (ColorBy::Process, "Process")],
            app.prefs.color_by,
            |app, by| app.prefs.color_by = by,
            hand,
        ));
    let legend = MapLegend::new()
        .title(match app.prefs.color_by {
            ColorBy::State => "State",
            ColorBy::Process => "Process",
        })
        .entries(
            slots
                .iter()
                .map(|slot| LegendEntry::new(slot.label.clone(), slot.color)),
        )
        .counts(counts)
        .shape(LegendShape::Line)
        .width(px(176.0))
        .corner(MapCorner::BottomRight);

    let mut view = MapView::new(map, "Remote hosts this machine talks to")
        .basemap(Basemap::world())
        .controls(MapControls {
            globe: true,
            ..MapControls::default()
        })
        .note("Placed by the built-in lookup, to the city at best; a host in the cloud shows where its data center is.")
        .file("network-map");
    let unplaced = shown.remotes.len() - hosts.len();
    if unplaced > 0 {
        let are = if unplaced == 1 { "host is" } else { "hosts are" };
        view = view.note(format!(
            "{unplaced} {are} not on the map: private, loopback or not known to the lookup."
        ));
    }
    let mut lines = LinkLayer::new(links);
    let mut points = TrackLayer::new(hosts)
        .trails(false)
        .size(18.0)
        .motion(None)
        .transition(Duration::ZERO);
    for slot in slots {
        let color = t.color(slot.color);
        lines = lines.color(MapTone::from(slot.tone), color);
        points = points.color(slot.tone, color);
    }
    // this machine keeps the primary color, whatever the map is colored by
    let machine = Track::new("home", home, TrackAffiliation::Friend, TrackKind::Sensor).label("This machine");
    let machine = TrackLayer::new([machine])
        .color(TrackAffiliation::Friend, t.color("primary"))
        .trails(false)
        .motion(None)
        .transition(Duration::ZERO)
        .interactive(false);
    let view = view
        .with(lines)
        .with(points)
        .with(machine)
        .with(MapRuler::new())
        .with(MapCompass::new())
        .with(MapCoordinates::new())
        .with(legend);
    page.child(header).child(div().flex_1().min_h(px(320.0)).child(view))
}
