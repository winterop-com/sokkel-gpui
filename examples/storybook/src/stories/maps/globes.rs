use std::time::Duration;

use sokkel_gpui_maps::{Basemap, Camera, LinkLayer, MapControls, MapState, TrackLayer};

use super::fleet::{routes, watch_at};
use super::scene::{DrawnTiles, HARBOR, on_map};
use crate::Story;

const ROOM: (f32, f32) = (760.0, 520.0);

fn globe_controls() -> MapControls {
    MapControls {
        globe: true,
        export: true,
        ..MapControls::default()
    }
}

/// Flights from the harbor to places all round the earth.
fn far() -> LinkLayer {
    let to = [
        (40.7, -74.0),
        (-33.9, 18.4),
        (35.7, 139.7),
        (-23.5, -46.6),
        (1.35, 103.8),
        (64.1, -21.9),
    ];
    LinkLayer::new(to.into_iter().enumerate().map(|(i, to)| {
        sokkel_gpui_maps::MapLink::new(format!("flight-{i}"), HARBOR, to).tone(sokkel_gpui_maps::MapTone::Friend)
    }))
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Map", "globe", ROOM, |_, cx| {
            on_map(
                cx,
                MapState::looking(Camera::new((38.0, 0.0), 1.4)).as_globe(),
                |map, _, _| {
                    map.controls(globe_controls()).with(far()).with(
                        TrackLayer::new(watch_at(0.0, false, &routes()))
                            .labels(false)
                            .size(14.0),
                    )
                },
            )
        })
        .act("dragged", |s| {
            let from = s.find("Zoom in").center() - gpui::point(gpui::px(400.0), gpui::px(-200.0));
            s.drag(from, from + gpui::point(gpui::px(160.0), gpui::px(90.0)));
        })
        .act("flat", |s| {
            s.click("View as a flat map");
            s.settle();
            s.advance(Duration::from_secs(2));
        }),
        Story::new("Map", "globe tiles", ROOM, |_, cx| {
            on_map(
                cx,
                MapState::looking(Camera::new((38.0, 0.0), 1.6)).as_globe(),
                |map, _, _| map.basemap(DrawnTiles::globe_basemap()).controls(globe_controls()),
            )
        })
        .light_only(),
        Story::new("Map", "globe lines", (420.0, 340.0), |_, cx| {
            on_map(
                cx,
                MapState::looking(Camera::new((60.0, 20.0), 1.0).bearing(20.0)).as_globe(),
                |map, _, _| map.basemap(Basemap::blank()).controls(MapControls::none()),
            )
        })
        .light_only(),
    ]
}
