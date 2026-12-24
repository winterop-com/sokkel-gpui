use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Window, point, px};
use sokkel_gpui::{TrackAffiliation, TrackKind};
use sokkel_gpui_maps::{
    ARC_HEIGHT, CoverageLayer, CoverageSweep, LinkLayer, LinkPath, MapControls, MapLink, MapState, MapTone, MapView,
    Position, RangeRings, SensorCone, Track, TrackCluster, TrackEffects, TrackLayer, TrackMark, ZoneLayer,
};

use super::fleet::{dense_routes, routes, watch_at, zones};
use super::scene::{DrawnTiles, HARBOR, JUNIPER, LARKSPUR, coast, on_map};
use crate::{Stage, Story};

const ROOM: (f32, f32) = (820.0, 560.0);
const WATCH: (Position, f64) = ((60.85, 4.6), 5.4);

fn watched(map: MapView) -> MapView {
    map.basemap(coast()).controls(MapControls::none())
}

/// Every kind in a row, one of each affiliation, with a mark on some.
fn lineup() -> Vec<Track> {
    let marks = [
        None,
        Some(TrackMark::Circle),
        Some(TrackMark::Square),
        Some(TrackMark::Diamond),
    ];
    let mut all = Vec::new();
    for (row, affiliation) in TrackAffiliation::ALL.into_iter().enumerate() {
        for (column, kind) in TrackKind::ALL.into_iter().enumerate() {
            let at = (61.4 - 0.4 * row as f64, 2.0 + 0.9 * column as f64);
            let mut track = Track::new(format!("{row}-{column}"), at, affiliation, kind).heading(column as f32 * 30.0);
            track.mark = marks[(row + column) % marks.len()];
            all.push(track);
        }
    }
    all
}

fn cones() -> [SensorCone; 3] {
    [
        SensorCone::new("radar-harbor", HARBOR, 90_000.0)
            .wedge(270.0, 140.0)
            .tone(MapTone::Friend),
        SensorCone::new("radar-juniper", JUNIPER, 80_000.0)
            .wedge(255.0, 120.0)
            .tone(MapTone::Friend),
        SensorCone::new("radar-larkspur", LARKSPUR, 100_000.0)
            .wedge(290.0, 110.0)
            .tone(MapTone::Friend),
    ]
}

fn links(tracks: &[Track]) -> Vec<MapLink> {
    let at = |id: &str| tracks.iter().find(|track| track.id == id);
    let mut links = vec![
        MapLink::new("harbor-juniper", HARBOR, JUNIPER)
            .tone(MapTone::Friend)
            .measure(true),
        MapLink::new("harbor-larkspur", HARBOR, LARKSPUR)
            .tone(MapTone::Friend)
            .measure(true),
    ];
    for (from, to) in [
        ("patrol-7", "contact-14"),
        ("survey-1", "track-21"),
        ("pilot-2", "new-33"),
    ] {
        let (Some(from), Some(to)) = (at(from), at(to)) else {
            continue;
        };
        let link = MapLink::new(format!("{}-{}", from.id, to.id), from.position, to.position)
            .tone(to.affiliation.into())
            .path(LinkPath::Straight)
            .dashed(true)
            .measure(true);
        links.push(link);
    }
    links
}

/// Links from the harbor to twelve places round it, each busier than the one before.
fn busy() -> Vec<MapLink> {
    (0..12)
        .map(|i| {
            let to = sokkel_gpui_maps::destination(HARBOR, 30.0 * i as f64, 90_000.0 + 14_000.0 * (i % 4) as f64);
            let tone = [MapTone::Friend, MapTone::Neutral, MapTone::Unknown, MapTone::Primary][i % 4];
            MapLink::new(format!("site-{i}"), HARBOR, to)
                .tone(tone)
                .rate(i as f32 / 11.0)
        })
        .collect()
}

/// Where a place lies in a story's picture, whose map fills the page.
fn spot(s: &mut Stage, center: Position, zoom: f64, at: Position) -> gpui::Point<gpui::Pixels> {
    let size = s.update(|window, _| window.viewport_size());
    let bounds = gpui::Bounds::new(point(px(16.0), px(16.0)), size - gpui::size(px(32.0), px(32.0)));
    sokkel_gpui_maps::Projection::new(sokkel_gpui_maps::Camera::new(center, zoom), bounds).at(at)
}

fn place_of(id: &str, tracks: &[Track]) -> Position {
    tracks
        .iter()
        .find(|track| track.id == id)
        .map_or(HARBOR, |track| track.position)
}

/// A watch that hears of the pilot's boat only after a while.
fn grows(_: &mut Window, cx: &mut App) -> gpui::AnyView {
    let since: Rc<Cell<Option<std::time::Instant>>> = Rc::default();
    on_map(cx, MapState::at((60.4, 4.4), 7.0), move |map, _, cx| {
        let now = cx.background_executor().now();
        let start = since.get().unwrap_or(now);
        since.set(Some(start));
        let late = now.duration_since(start) >= Duration::from_secs(1);
        let tracks = watch_at(0.0, true, &routes());
        let tracks = tracks
            .into_iter()
            .filter(|track| late || track.id != "pilot-2")
            .map(|track| {
                let still = track.kind == TrackKind::Sensor;
                if still { track } else { track.speed(400.0) }
            });
        watched(map).with(TrackLayer::new(tracks))
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Map tracks", "watch", ROOM, |_, cx| {
            on_map(
                cx,
                MapState::at(WATCH.0, WATCH.1).selecting("contact-14"),
                |map, _, _| watched(map).with(TrackLayer::new(watch_at(0.0, true, &routes()))),
            )
        })
        .act("hover", |s| {
            let at = spot(
                s,
                WATCH.0,
                WATCH.1,
                place_of("patrol-7", &watch_at(0.0, false, &routes())),
            );
            s.move_to(at);
        })
        .act("pressed", |s| {
            let at = spot(
                s,
                WATCH.0,
                WATCH.1,
                place_of("survey-1", &watch_at(0.0, false, &routes())),
            );
            s.press_at(at, 1);
        }),
        Story::new("Map tracks", "kinds", (640.0, 460.0), |_, cx| {
            on_map(cx, MapState::at((60.6, 4.25), 6.2), |map, _, _| {
                watched(map).with(TrackLayer::new(lineup()).size(32.0))
            })
        }),
        Story::new("Map tracks", "plain", (640.0, 460.0), |_, cx| {
            on_map(
                cx,
                MapState::at(WATCH.0, WATCH.1).selecting("contact-14"),
                |map, _, _| {
                    watched(map).with(TrackLayer::new(watch_at(0.0, true, &routes())).effects(TrackEffects::NONE))
                },
            )
        })
        .light_only(),
        Story::new("Map tracks", "dense", ROOM, |_, cx| {
            on_map(cx, MapState::at((60.55, 4.8), 6.5), |map, _, _| {
                let tracks = watch_at(0.0, false, &dense_routes(240));
                watched(map).with(TrackLayer::new(tracks).cluster(TrackCluster::default()).labels(false))
            })
        })
        .act("apart", |s| {
            let middle = s.update(|window, _| window.viewport_size());
            s.press_at(point(middle.width / 2.0, middle.height / 2.0), 1);
            s.advance(Duration::from_secs(2));
        }),
        Story::new("Map tracks", "moving", ROOM, grows)
            .light_only()
            .act("later", |s| {
                s.update(|_, cx| {
                    let moving = sokkel_gpui::Appearance {
                        motion: sokkel_gpui::Motion::On,
                        ..sokkel_gpui::appearance(cx).clone()
                    };
                    sokkel_gpui::set_appearance(moving, cx)
                });
                s.advance(Duration::from_millis(1000));
                s.advance(Duration::from_millis(600));
            }),
        Story::new("Map zones", "kinds", ROOM, |_, cx| {
            on_map(
                cx,
                MapState::at((61.2, 4.4), 6.1).selecting("closed-area"),
                |map, _, _| {
                    watched(map)
                        .with(ZoneLayer::new(zones()))
                        .with(TrackLayer::new(watch_at(0.0, false, &routes())).labels(false))
                },
            )
        })
        .act("hover", |s| {
            let at = spot(s, (61.2, 4.4), 6.1, (61.65, 3.5));
            s.move_to(at);
        }),
        Story::new("Map zones", "glow", ROOM, |_, cx| {
            on_map(cx, MapState::at((61.2, 4.4), 6.1), |map, _, _| {
                watched(map).with(ZoneLayer::new(zones()).glow(true))
            })
        }),
        Story::new("Map links", "measures", ROOM, |_, cx| {
            on_map(
                cx,
                MapState::at((60.9, 4.0), 5.5).selecting("survey-1-track-21"),
                |map, _, _| {
                    let tracks = watch_at(0.0, false, &routes());
                    watched(map)
                        .with(LinkLayer::new(links(&tracks)))
                        .with(TrackLayer::new(tracks).labels(false))
                },
            )
        }),
        Story::new("Map links", "flow", ROOM, |_, cx| {
            on_map(cx, MapState::at(HARBOR, 6.2), |map, _, _| {
                watched(map).with(LinkLayer::new(busy()).arc(ARC_HEIGHT).flow(true).width(2.0))
            })
        }),
        Story::new("Map coverage", "cones", ROOM, |_, cx| {
            on_map(cx, MapState::at((60.8, 4.6), 5.5), |map, _, _| {
                watched(map)
                    .with(CoverageLayer::new(cones()).rings([
                        RangeRings::new("harbor-rings", HARBOR, [40_000.0, 80_000.0, 120_000.0]).label_bearing(120.0),
                    ]))
                    .with(TrackLayer::new(watch_at(0.0, false, &routes())).labels(false))
            })
        }),
        Story::new("Map coverage", "sweep", ROOM, |_, cx| {
            on_map(cx, MapState::at((60.8, 4.6), 5.5), |map, _, _| {
                let inland = SensorCone::new("inland", (61.4, 7.6), 70_000.0).tone(MapTone::Neutral);
                let layer = CoverageLayer::new(cones().into_iter().chain([inland])).sweep(CoverageSweep::default());
                map.basemap(DrawnTiles::dark_basemap())
                    .controls(MapControls::none())
                    .with(layer)
            })
        })
        .light_only(),
    ]
}
