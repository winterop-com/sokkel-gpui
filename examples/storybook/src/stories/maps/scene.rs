//! What the map stories share: a map that holds its own state, and grounds that need no network.

use std::rc::Rc;
use std::sync::LazyLock;

use anyhow::Result;
use gpui::{AnyView, App, Context, Entity, IntoElement, Render, Task, Window, prelude::*};
use image::{Rgba, RgbaImage};
use sokkel_gpui_maps::{
    Basemap, Credit, MapPreview, MapState, MapView, Outlines, RoadClass, Street, StreetPlan, TileId, TileSource,
    VectorSource,
};
use sokkel_gpui_testkit::{town_streets, town_tile};

pub const HARBOR: (f64, f64) = (60.4, 5.27);
pub const JUNIPER: (f64, f64) = (59.0, 5.62);
pub const LARKSPUR: (f64, f64) = (62.48, 6.05);

type Dress = Box<dyn Fn(MapView, &mut Window, &mut App) -> MapView>;

struct OnMap {
    state: Entity<MapState>,
    dress: Dress,
}

impl Render for OnMap {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let map = MapView::new(&self.state, "Harbor watch");
        crate::page().child((self.dress)(map, window, cx))
    }
}

/// A page with one map, whose state lasts, and what `dress` puts on it each frame.
pub fn on_map(
    cx: &mut App,
    state: MapState,
    dress: impl Fn(MapView, &mut Window, &mut App) -> MapView + 'static,
) -> AnyView {
    let state = cx.new(|_| state);
    cx.new(|_| OnMap {
        state,
        dress: Box::new(dress),
    })
    .into()
}

/// The coasts round the North Sea, from Natural Earth's 1:50m countries (public domain).
pub fn coast() -> Basemap {
    thread_local! {
        static COAST: Rc<Outlines> = Rc::new(
            Outlines::from_geojson(include_str!("../../../fixtures/north-sea.json")).expect("the story's own coast"),
        );
    }
    Basemap::outlines("coast", "Coast", COAST.with(Rc::clone))
}

/// The invented town of Harbor as vector tiles.
pub struct TownTiles;

impl TownTiles {
    pub fn basemap() -> Basemap {
        Basemap::streets("streets", "Streets", Self)
    }
}

impl VectorSource for TownTiles {
    fn vector_tile(&self, id: TileId, _: &mut App) -> Task<Result<Vec<u8>>> {
        Task::ready(Ok(town_tile(HARBOR, id.z, id.x, id.y)))
    }

    fn credits(&self) -> Vec<Credit> {
        vec![Credit::new("Tidevann Charts").href("https://tidevann.example/charts")]
    }
}

/// The same town as streets an app holds itself.
pub fn town_plan() -> &'static StreetPlan {
    static PLAN: LazyLock<StreetPlan> = LazyLock::new(|| {
        let streets = town_streets(HARBOR).into_iter().map(|(class, name, tunnel, line)| {
            let class = match class {
                "motorway" => RoadClass::Motorway,
                "primary" | "secondary" => RoadClass::Main,
                "path" => RoadClass::Path,
                _ => RoadClass::Street,
            };
            let street = Street::new(class, line).name(name);
            if tunnel { street.tunnel() } else { street }
        });
        StreetPlan::new(
            streets,
            Credit::new("Tidevann Charts").href("https://tidevann.example/charts"),
        )
    });
    &PLAN
}

/// An invented land, drawn a tile at a time, for pictures of tiles without a network.
pub struct DrawnTiles {
    pub dark: bool,
    /// How many waves its hills make across the world: many for a town, few for the whole earth.
    pub fine: f64,
}

impl DrawnTiles {
    pub fn light_basemap() -> Basemap {
        Basemap::tiles(
            "light",
            "Light",
            Self {
                dark: false,
                fine: 900.0,
            },
        )
        .preview(MapPreview::Light)
    }

    pub fn dark_basemap() -> Basemap {
        Basemap::tiles(
            "dark",
            "Dark",
            Self {
                dark: true,
                fine: 900.0,
            },
        )
        .preview(MapPreview::Dark)
        .dark()
    }

    /// The same land seen from over a town.
    pub fn town_basemap() -> Basemap {
        Basemap::tiles(
            "light",
            "Light",
            Self {
                dark: false,
                fine: 20_000.0,
            },
        )
    }

    /// The same land as continents.
    pub fn globe_basemap() -> Basemap {
        Basemap::tiles(
            "light",
            "Light",
            Self {
                dark: false,
                fine: 14.0,
            },
        )
    }

    fn color(&self, height: f64) -> [u8; 3] {
        let line = (height * 12.0).fract().abs() < 0.08 && height > 0.0;
        match (self.dark, height > 0.0, line) {
            (false, false, _) => [201, 214, 222],
            (false, true, false) => [242, 243, 240],
            (false, true, true) => [222, 224, 218],
            (true, false, _) => [12, 16, 22],
            (true, true, false) => [30, 34, 40],
            (true, true, true) => [44, 49, 57],
        }
    }
}

/// How high the invented land stands at a point of the world's square.
fn height(x: f64, y: f64, fine: f64) -> f64 {
    let (x, y) = (x * fine, y * fine);
    let wave = |a: f64, b: f64, at: f64| (x * a + y * b + at).sin();
    0.5 * wave(1.0, 0.35, 1.2) + 0.3 * wave(-0.7, 1.6, 0.4) + 0.2 * wave(3.1, 2.3, 2.0) + 0.08 * wave(9.0, -7.0, 0.0)
}

impl TileSource for DrawnTiles {
    fn tile(&self, id: TileId, _: &mut App) -> Task<Result<RgbaImage>> {
        let side = 1.0 / f64::from(1u32 << id.z);
        let at = |tile: u32, pixel: u32| (f64::from(tile) + (f64::from(pixel) + 0.5) / 256.0) * side;
        let image = RgbaImage::from_fn(256, 256, |x, y| {
            let [r, g, b] = self.color(height(at(id.x, x), at(id.y, y), self.fine));
            Rgba([r, g, b, 255])
        });
        Task::ready(Ok(image))
    }

    fn credits(&self) -> Vec<Credit> {
        vec![
            Credit::new("Tidevann Charts").href("https://tidevann.example/charts"),
            Credit::new("(c) Tidevann contributors"),
        ]
    }

    fn max_zoom(&self) -> u8 {
        12
    }
}
