//! The watch's map: its zones, the radars' cover, the lines of running tasks and the tracks, with
//! the ruler, the compass, go to, the cursor's position and the legend. Beside the zones' table it
//! has none of the tools, and its legend names the zones.

use gpui::{App, AppContext as _, Context, SharedString, px};
use sokkel_gpui::TaskState;
use sokkel_gpui_maps::{
    Basemap, CoverageLayer, DistanceUnit, LegendEntry, LegendShape, LinkLayer, LinkPath, MapCompass, MapCoordinates,
    MapCorner, MapEvent, MapFollow, MapFollowRelease, MapGoTo, MapLegend, MapLink, MapRuler, MapState, MapTone,
    MapView, Position, RangeRings, SensorCone, Track, TrackLayer, Zone, ZoneLayer, ZoomPitch, affiliation_counts,
};
use sokkel_gpui_tracking::simulate::{COAST_CENTER, COAST_HARBORS};

use crate::app::{Hand, Harbor, name_of};
use crate::data::{Coordinates, Degrees, Settings, ZoneRow};
use crate::format;

const ZOOM: f64 = 5.6;

/// The three harbors' radars, each a wedge out to sea: its bearing, its width and its range.
const RADARS: [(&str, f64, f64, f64); 3] = [
    ("radar-harbor", 270.0, 140.0, 90_000.0),
    ("radar-juniper", 255.0, 120.0, 80_000.0),
    ("radar-larkspur", 290.0, 110.0, 100_000.0),
];

/// Where harbor is, the one the rings stand round and the facts measure from.
pub const HARBOR: Position = COAST_HARBORS[0].1;

/// A zone as the maps draw it.
pub fn zone(row: &ZoneRow) -> Zone {
    Zone::new(row.id.clone(), row.outline.iter().copied())
        .label(row.label.clone())
        .tone(row.tone)
        .fill(row.fill)
        .edge(row.edge)
}

/// Rings round harbor at round distances in the unit: every 10 NM or mi, every 20 km.
fn rings(unit: DistanceUnit) -> RangeRings {
    let step = if unit == DistanceUnit::Km { 20.0 } else { 10.0 };
    let distances = [1.0, 2.0, 3.0, 4.0].map(|times| times * step * unit.meters());
    RangeRings::new("harbor-rings", HARBOR, distances).label_bearing(250.0)
}

/// Opens the map at the harbors as its page comes, and has it show what the app has picked. What
/// was picked beside it is brought into view, unless a track is followed.
pub fn open(app: &mut Harbor, cx: &mut Context<Harbor>) {
    let picked = app.picked().cloned();
    let Some(map) = &app.desk.map else {
        let state = MapState::at(COAST_CENTER, ZOOM);
        let map = cx.new(|_| match picked {
            Some(picked) => state.selecting(picked),
            None => state,
        });
        cx.subscribe(&map, |app: &mut Harbor, _, event, cx| {
            if let MapEvent::Selected(chosen) = event {
                app.pick(chosen.clone());
                cx.notify();
            }
        })
        .detach();
        app.desk.map = Some(map);
        return;
    };
    if map.read(cx).selected() == picked.as_ref() {
        return;
    }
    let to = app.picked_at().filter(|_| app.following().is_none());
    map.update(cx, |map, cx| {
        map.select(picked, cx);
        if let Some(to) = to {
            map.reveal(to, 0.0, cx);
        }
    });
}

/// A track as the maps draw it.
fn track(track: &sokkel_gpui_tracking::Track) -> Track {
    let mut drawn = Track::new(track.id.clone(), track.position, track.affiliation, track.kind);
    if let Some(heading) = track.heading {
        drawn = drawn.heading(heading as f32);
    }
    if let Some(label) = &track.label {
        drawn = drawn.label(label.clone());
    }
    drawn.trail(track.trail.iter().copied())
}

/// A line from each running task's unit to its target, in the target's tone, saying how far and which way.
fn links(app: &Harbor) -> Vec<MapLink> {
    let find = |id: &SharedString| app.shown().tracks.iter().find(|track| track.id == *id);
    let running = app
        .tasks
        .rows()
        .iter()
        .filter(|task| task.state == TaskState::Executing);
    let links = running.filter_map(|task| {
        let (from, to) = (find(&task.from.track)?, find(&task.to.track)?);
        let link = MapLink::new(task.id.clone(), from.position, to.position)
            .tone(to.affiliation.into())
            .path(LinkPath::Straight)
            .dashed(true)
            .measure(true);
        Some(link)
    });
    links.collect()
}

fn go_to(settings: &Settings) -> MapGoTo {
    MapGoTo::new()
        .parse(format::read_position)
        .placeholder(match settings.coordinates {
            Coordinates::Mgrs => "MGRS or lat, lon",
            Coordinates::LatLon => "Lat, lon or MGRS",
        })
        .invalid("Write a position as latitude, longitude or an MGRS reference.")
}

fn coordinates(settings: &Settings) -> MapCoordinates {
    let shown = MapCoordinates::new().unit(settings.unit);
    if settings.coordinates == Coordinates::LatLon && settings.degrees == Degrees::Decimal {
        return shown;
    }
    let settings = settings.clone();
    shown.format_position(move |at| format::position(at, &settings).into())
}

/// The map with its tools, for the watch; without them, beside the zones' table.
pub fn draw(app: &Harbor, tools: bool, hand: &Hand, cx: &App) -> Option<MapView> {
    let settings = app.settings();
    let label = if tools { "Harbor watch" } else { "Zones" };
    let zones: Vec<_> = app.zones.rows().iter().filter(|zone| zone.visible).collect();
    let picture = if tools { app.shown() } else { app.live() };
    let tracks: Vec<_> = picture.tracks.iter().map(track).collect();
    let counts = affiliation_counts(&tracks);
    let legend = |title: &'static str| {
        MapLegend::new()
            .title(title)
            .width(px(160.0))
            .corner(MapCorner::BottomRight)
    };

    let mut view = MapView::new(app.desk.map.as_ref()?, label)
        .basemap(Basemap::world())
        .turns(tools)
        .pitch_with_zoom(ZoomPitch::default())
        .with(ZoneLayer::new(zones.iter().copied().map(zone)));
    if tools && settings.coverage {
        let radars = RADARS.iter().zip(COAST_HARBORS);
        let cones = radars.map(|(&(id, bearing, width, range), (_, at))| {
            SensorCone::new(id, at, range)
                .wedge(bearing, width)
                .tone(MapTone::Friend)
        });
        let cover = CoverageLayer::new(cones)
            .rings([rings(settings.unit)])
            .unit(settings.unit);
        view = view.with(cover);
    }
    if tools && settings.links {
        view = view.with(LinkLayer::new(links(app)).unit(settings.unit));
    }
    view = view.with(
        TrackLayer::new(tracks)
            .trails(tools && settings.trails)
            .labels(tools && settings.labels),
    );
    if tools {
        let sides = legend("Affiliation")
            .entries(LegendEntry::affiliations(cx))
            .counts(counts)
            .shape(LegendShape::Point);
        view = view
            .with(MapRuler::new().unit(settings.unit))
            .with(MapCompass::new())
            .with(go_to(settings))
            .with(coordinates(settings))
            .with(sides);
        if let Some(track) = app.following() {
            let release = hand.hear(|app, _: &MapFollowRelease, _, _| app.followed = None);
            view = view.with(MapFollow::new(track.position, name_of(track)).on_release(release));
        }
    } else if !zones.is_empty() {
        let areas = zones
            .iter()
            .map(|zone| LegendEntry::zone(zone.label.clone(), zone.tone, zone.fill));
        view = view.with(legend("Zones").entries(areas).shape(LegendShape::Area));
    }
    Some(view)
}
