use gpui::{App, Modifiers, Task, point, px};
use image::RgbaImage;
use sokkel_gpui::{TrackAffiliation, TrackKind};
use sokkel_gpui_maps::{
    Basemap, Camera, CoverageLayer, Credit, MapControls, MapState, RangeRings, TileId, TileSource, Track, TrackLayer,
    Zone, ZoneLayer, ZoomPitch, arc, destination,
};

use super::scene::{DrawnTiles, HARBOR, TownTiles, coast, on_map, town_plan};
use crate::Story;

const ROOM: (f32, f32) = (760.0, 460.0);

/// A service that answers nothing.
struct Broken;

impl TileSource for Broken {
    fn tile(&self, _: TileId, _: &mut App) -> Task<anyhow::Result<RgbaImage>> {
        Task::ready(Err(anyhow::anyhow!("no answer")))
    }

    fn credits(&self) -> Vec<Credit> {
        vec![Credit::new("Tidevann Charts")]
    }
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Map", "grounds", ROOM, |_, cx| {
            on_map(cx, MapState::at((60.6, 6.0), 5.6), |map, _, _| {
                map.basemap(coast())
                    .basemap(Basemap::blank())
                    .basemap(Basemap::world())
                    .basemap(DrawnTiles::light_basemap())
                    .basemap(DrawnTiles::dark_basemap())
                    .note("Coastlines are drawn for orientation, not for navigation.")
                    .unreadable(2)
            })
        })
        .act("chosen", |s| s.click("Basemap"))
        .act("blank", |s| {
            s.click("Basemap");
            s.click("Blank");
            s.keys("escape");
            s.settle();
        })
        .act("dragged", |s| {
            let from = s.find("Zoom in").center() - point(px(400.0), px(0.0));
            s.drag(from, from + point(px(120.0), px(90.0)));
        }),
        Story::new("Map", "world", ROOM, |_, cx| {
            on_map(cx, MapState::new(), |map, _, _| map)
        })
        .act("zoomed", |s| {
            s.click("Zoom in");
            s.click("Zoom in");
            s.move_to(point(px(300.0), px(300.0)));
        }),
        Story::new("Map", "coasts", ROOM, |_, cx| {
            on_map(cx, MapState::at((60.6, 5.4), 5.6), |map, _, _| map)
        })
        .light_only()
        .act("near", |s| {
            let middle = point(px(380.0), px(230.0));
            s.press_at(middle, 2);
            s.press_at(middle, 2);
            s.press_at(middle, 2);
        }),
        Story::new("Map", "tiles", ROOM, |_, cx| {
            on_map(cx, MapState::at(HARBOR, 6.4), |map, _, _| {
                map.basemap(DrawnTiles::light_basemap())
            })
        })
        .act("wheel", |s| {
            s.scroll(
                point(px(300.0), px(300.0)),
                point(px(0.0), px(60.0)),
                Modifiers::default(),
            )
        }),
        Story::new("Map", "tiles turned", ROOM, |_, cx| {
            on_map(
                cx,
                MapState::looking(Camera::new(HARBOR, 6.4).bearing(30.0)),
                |map, _, _| map.basemap(DrawnTiles::light_basemap()),
            )
        })
        .light_only(),
        Story::new("Map", "streets", ROOM, |_, cx| {
            on_map(cx, MapState::at(HARBOR, 14.0), |map, _, _| {
                let quay = arc(destination(HARBOR, 200.0, 420.0), 130.0, 0.0, 360.0, 6);
                let boat = Track::new(
                    "PILOT 2",
                    destination(HARBOR, 255.0, 560.0),
                    TrackAffiliation::Friend,
                    TrackKind::Vessel,
                );
                map.basemap(TownTiles::basemap())
                    .with(ZoneLayer::new([Zone::new("quay", quay).label("Quay")]))
                    .with(TrackLayer::new([boat.heading(75.0).label("PILOT 2")]))
            })
        })
        .act("closer", |s| {
            s.click("Zoom in");
            s.click("Zoom in");
            s.settle();
        }),
        Story::new("Map", "streets always dark", ROOM, |_, cx| {
            on_map(cx, MapState::at(HARBOR, 13.0), |map, _, _| {
                map.basemap(TownTiles::basemap().dark())
            })
        })
        .light_only(),
        Story::new("Map", "streets on a wall", ROOM, |_, cx| {
            on_map(cx, MapState::at(HARBOR, 13.0), |map, _, _| {
                map.basemap(TownTiles::basemap()).label_scale(2.0)
            })
        })
        .light_only(),
        Story::new("Map", "streets turned", ROOM, |_, cx| {
            on_map(
                cx,
                MapState::looking(Camera::new(HARBOR, 13.3).bearing(30.0)),
                |map, _, _| map.basemap(TownTiles::basemap()),
            )
        }),
        Story::new("Map", "street names", ROOM, |_, cx| {
            on_map(cx, MapState::at(destination(HARBOR, 60.0, 600.0), 15.4), |map, _, _| {
                map.basemap(TownTiles::basemap())
            })
        }),
        Story::new("Map", "street names turned", ROOM, |_, cx| {
            let camera = Camera::new(destination(HARBOR, 60.0, 600.0), 15.4).bearing(115.0);
            on_map(cx, MapState::looking(camera), |map, _, _| {
                map.basemap(TownTiles::basemap())
            })
        })
        .light_only(),
        Story::new("Map", "own streets", ROOM, |_, cx| {
            on_map(cx, MapState::at(destination(HARBOR, 60.0, 600.0), 15.0), |map, _, _| {
                map.basemap(Basemap::street_plan("own", "Own streets", town_plan()))
            })
        }),
        Story::new("Map", "leaning", ROOM, |_, cx| {
            on_map(cx, MapState::at(HARBOR, 12.4), |map, _, _| {
                let quay = arc(HARBOR, 900.0, 0.0, 360.0, 6);
                let boat = |id: &'static str, away: f64, to: f64| {
                    Track::new(
                        id,
                        destination(HARBOR, to, away),
                        TrackAffiliation::Friend,
                        TrackKind::Vessel,
                    )
                    .heading(to as f32)
                    .label(id)
                };
                map.basemap(DrawnTiles::town_basemap())
                    .pitch_with_zoom(ZoomPitch::default())
                    .with(ZoneLayer::new([Zone::new("quay", quay).label("Quay")]))
                    .with(
                        CoverageLayer::new([])
                            .rings([RangeRings::new("rings", HARBOR, [2_000.0, 4_000.0]).label_bearing(110.0)]),
                    )
                    .with(TrackLayer::new([
                        boat("PILOT 2", 1_500.0, 75.0),
                        boat("FERRY JUNIPER", 1_400.0, 125.0),
                    ]))
            })
        })
        .light_only()
        .act("closer", |s| {
            s.click("Zoom in");
            s.settle();
        }),
        Story::new("Map", "dark tiles", ROOM, |_, cx| {
            on_map(cx, MapState::at(HARBOR, 6.4), |map, _, _| {
                map.basemap(DrawnTiles::dark_basemap())
                    .basemap(DrawnTiles::light_basemap())
            })
        })
        .light_only()
        .act("credit", |s| s.hover("Tidevann Charts")),
        Story::new("Map", "waiting", (420.0, 320.0), |_, cx| {
            on_map(cx, MapState::at(HARBOR, 6.4), |map, _, _| {
                map.basemap(Basemap::tiles("broken", "Broken", Broken))
                    .controls(MapControls::none())
            })
        })
        .light_only()
        .act("failed", |s| {
            for _ in 0..4 {
                s.advance(std::time::Duration::from_secs(40));
            }
        }),
        Story::new("Map", "phone", (390.0, 520.0), |_, cx| {
            on_map(cx, MapState::at((60.6, 6.0), 5.0), |map, _, _| {
                map.basemap(coast()).basemap(Basemap::blank())
            })
        })
        .phone()
        .light_only(),
    ]
}
