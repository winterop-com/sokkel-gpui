//! The control site's map: every source a layer of its own over the dark world. Warned areas glow,
//! each earthquake is a disc as wide as it was strong, the radars and the station's view sweep, and
//! light runs along the machine's connections.

use std::collections::BTreeSet;
use std::time::Duration;

use gpui::{AppContext as _, Context, Entity, SharedString};
use sokkel_gpui_maps::{
    ARC_HEIGHT, Basemap, CoverageLayer, CoverageSweep, LinkLayer, LinkPath, MapEvent, MapState, MapView, PointLayer,
    ShapeLayer, TrackLayer, ZoneFill, ZoneLayer,
};
use sokkel_gpui_tracking::AltitudeBand;

use crate::app::Control;
use crate::picture::{Picture, band_key};
use crate::site::Options;

/// A layer of the map, as a list names it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Layer {
    pub id: &'static str,
    pub name: &'static str,
    pub holds: &'static str,
}

const fn layer(id: &'static str, name: &'static str, holds: &'static str) -> Layer {
    Layer { id, name, holds }
}

/// The layers, topmost first.
pub const LAYERS: [Layer; 7] = [
    layer("flights", "Flights", "Aircraft, by altitude"),
    layer("vessels", "Vessels", "Vessels and the coast’s radars"),
    layer("satellites", "Satellites", "In orbit, with the station’s view"),
    layer("machine", "Network", "Home to each host"),
    layer("disasters", "Disasters", "Where an alert holds"),
    layer("quakes", "Earthquakes", "The last day, by magnitude"),
    layer("warnings", "Weather warnings", "The areas warned"),
];

/// The color each altitude band is drawn in.
pub fn band_color(band: AltitudeBand) -> &'static str {
    match band {
        AltitudeBand::Ground => "muted-foreground",
        AltitudeBand::Low => "chart-3",
        AltitudeBand::Medium => "chart-2",
        AltitudeBand::High => "chart-4",
    }
}

/// From this many vessels on they are drawn smaller and without their names.
const CROWDED: usize = 200;

/// A page's map as it opens, which tells the site what is pressed on it.
pub fn open(state: MapState, cx: &mut Context<Control>) -> Entity<MapState> {
    let map = cx.new(|_| state);
    cx.subscribe(&map, |app: &mut Control, _, event, cx| {
        if let MapEvent::Selected(chosen) = event
            && app.site.read(cx).selected != *chosen
        {
            app.select(chosen.clone(), cx);
        }
    })
    .detach();
    map
}

/// The map with every source on it but those hidden, for a page to stand its tools on.
pub fn draw(
    map: &Entity<MapState>,
    picture: &Picture,
    options: &Options,
    labels: bool,
    hidden: &BTreeSet<&'static str>,
) -> MapView {
    let shown = |id: &str| !hidden.contains(id);
    let crowded = picture.vessels.len() >= CROWDED;
    let bands = AltitudeBand::ALL.map(|band| (SharedString::from(band_key(band)), band_color(band)));
    let sweep = CoverageSweep {
        period: Duration::from_secs(6),
        ..CoverageSweep::default()
    };
    let vessels = TrackLayer::new(picture.vessels.iter().cloned())
        .labels(labels && !crowded)
        .trails(options.trails)
        .visible(shown("vessels"));
    MapView::new(map, "Control map")
        .basemap(Basemap::world().dark())
        .framed(false)
        .turns(true)
        .with(
            ZoneLayer::new(picture.zones.iter().cloned())
                .fill(ZoneFill::Hatched)
                .glow(true)
                .labels(false)
                .visible(shown("warnings")),
        )
        .with(
            CoverageLayer::new(picture.quakes.iter().cloned())
                .bands(5)
                .visible(shown("quakes")),
        )
        .with(
            CoverageLayer::new(picture.cover.iter().cloned())
                .sweep(sweep)
                .visible(shown("satellites") || shown("vessels")),
        )
        .with(
            LinkLayer::new(picture.links.iter().cloned())
                .path(LinkPath::GreatCircle)
                .arc(ARC_HEIGHT)
                .flow(true)
                .interactive(false)
                .visible(shown("machine")),
        )
        .with(
            ShapeLayer::new(picture.path.clone())
                .color("track-friend")
                .interactive(false)
                .visible(shown("satellites")),
        )
        .with(
            PointLayer::new(picture.disasters.clone())
                .color("warning")
                .radius(7.0)
                .visible(shown("disasters")),
        )
        .with(
            TrackLayer::new(picture.hosts.iter().cloned())
                .labels(false)
                .trails(false)
                .size(14.0)
                .visible(shown("machine")),
        )
        .with(if crowded { vessels.size(12.0) } else { vessels })
        .with(
            TrackLayer::new(picture.flights.iter().cloned())
                .bands(bands)
                .labels(labels)
                .trails(options.trails)
                .visible(shown("flights")),
        )
        .with(
            TrackLayer::new(picture.satellites.iter().cloned())
                .labels(labels)
                .trails(false)
                .size(22.0)
                .visible(shown("satellites")),
        )
}
