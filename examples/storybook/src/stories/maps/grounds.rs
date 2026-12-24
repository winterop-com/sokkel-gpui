use gpui::{App, Modifiers, Task, point, px};
use image::RgbaImage;
use sokkel_gpui_maps::{Basemap, Camera, Credit, MapControls, MapState, TileId, TileSource};

use super::scene::{DrawnTiles, HARBOR, coast, on_map};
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
