//! What a map draws under everything else: tiles, land drawn from outlines, or a plain ground.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use anyhow::{Context as _, Result};
use gpui::{AnyElement, Hsla, Pixels, RenderImage, SharedString, canvas, div, img, prelude::*, px};
use serde_json::Value;
use sokkel_gpui::Tokens;

use crate::camera::{mercator, unmercator};
use crate::geodesy::joined_bounds;
use crate::globe::{paint_air, paint_space};
use crate::paint::{Brush, Sketch, Stroke, disc, lines, shape};
use crate::tiles::{Tiles, render_image};
use crate::{Camera, Credit, MapBounds, Position, Projection, TileSource};

/// Countries, coasts or any other outlines, as a basemap draws them.
#[derive(Debug, Default)]
pub struct Outlines {
    /// Each a polygon, its holes after its outside, on the world's square.
    shapes: Vec<Vec<Vec<(f64, f64)>>>,
}

impl Outlines {
    /// The polygons of a GeoJSON feature collection.
    pub fn from_geojson(text: &str) -> Result<Self> {
        let value: Value = serde_json::from_str(text).context("the outlines are no JSON")?;
        let features = value["features"].as_array().context("the outlines have no features")?;
        Ok(Self {
            shapes: features.iter().flat_map(|one| polygons(&one["geometry"])).collect(),
        })
    }

    /// The world's countries at a continent's scale: Natural Earth's, in the public domain.
    pub fn world() -> Rc<Self> {
        thread_local! {
            static WORLD: Rc<Outlines> = Rc::new(
                Outlines::from_geojson(include_str!("../assets/world.json")).expect("the world the crate carries"),
            );
        }
        WORLD.with(Rc::clone)
    }

    fn bounds(&self) -> Option<MapBounds> {
        joined_bounds(self.shapes.iter().map(|shape| {
            let (from, upto) = extent(&shape[0]);
            let ((north, west), (south, east)) = (unmercator(from), unmercator(upto));
            [west, south, east, north]
        }))
    }

    /// Its land and its borders as a globe shows them.
    fn round(&self, map: &Projection) -> (Option<Sketch>, Option<Sketch>) {
        let middle = (map.camera.center.1 + 180.0) / 360.0;
        let (mut fills, mut edges) = (Vec::new(), Vec::new());
        for shape in &self.shapes {
            let (from, upto) = extent(&shape[0]);
            let turn = (middle - (from.0 + upto.0) / 2.0).round();
            for (nth, ring) in shape.iter().enumerate() {
                let mut ring: Vec<_> = ring.iter().map(|&(x, y)| (x + turn, y)).collect();
                let fill = map.world_ring(&ring);
                if fill.is_empty() && nth == 0 {
                    break;
                }
                fills.push(fill);
                ring.extend(ring.first().copied());
                edges.extend(map.seen_parts(&ring));
            }
        }
        (
            shape(fills.iter().map(Vec::as_slice), map.bounds),
            lines(edges.iter().map(Vec::as_slice), Stroke::new(0.75), map.bounds),
        )
    }

    fn drawn(&self, map: &Projection) -> (Option<Sketch>, Option<Sketch>) {
        if map.roundness() > 0.0 {
            return self.round(map);
        }
        let [left, top, right, bottom] = map.world_box();
        let mut rings = Vec::new();
        for turn in left.floor() as i64..=right.floor() as i64 {
            let turn = turn as f64;
            for shape in &self.shapes {
                let outside = &shape[0];
                let (from, upto) = extent(outside);
                if upto.0 + turn < left || from.0 + turn > right || upto.1 < top || from.1 > bottom {
                    continue;
                }
                rings.extend(
                    shape
                        .iter()
                        .map(|ring| ring.iter().map(|&(x, y)| map.world((x + turn, y))).collect::<Vec<_>>()),
                );
            }
        }
        (
            shape(rings.iter().map(Vec::as_slice), map.bounds),
            lines(rings.iter().map(Vec::as_slice), Stroke::new(0.75), map.bounds),
        )
    }
}

fn extent(ring: &[(f64, f64)]) -> ((f64, f64), (f64, f64)) {
    ring.iter()
        .fold(((f64::MAX, f64::MAX), (f64::MIN, f64::MIN)), |(a, b), &(x, y)| {
            ((a.0.min(x), a.1.min(y)), (b.0.max(x), b.1.max(y)))
        })
}

/// A GeoJSON geometry's polygons, on the world's square.
fn polygons(geometry: &Value) -> Vec<Vec<Vec<(f64, f64)>>> {
    let ring = |ring: &Value| -> Vec<(f64, f64)> {
        let points = ring.as_array().into_iter().flatten();
        points
            .filter_map(|at| Some(mercator((at[1].as_f64()?, at[0].as_f64()?))))
            .collect()
    };
    let polygon =
        |rings: &Value| -> Vec<Vec<(f64, f64)>> { rings.as_array().into_iter().flatten().map(ring).collect() };
    let all = match geometry["type"].as_str() {
        Some("Polygon") => vec![polygon(&geometry["coordinates"])],
        Some("MultiPolygon") => geometry["coordinates"]
            .as_array()
            .into_iter()
            .flatten()
            .map(polygon)
            .collect(),
        _ => Vec::new(),
    };
    all.into_iter()
        .filter(|rings| rings.first().is_some_and(|outside| outside.len() > 2))
        .collect()
}

/// A small look at a basemap, for the choice between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapPreview {
    Light,
    Dark,
    Satellite,
}

impl MapPreview {
    fn image(self) -> Arc<RenderImage> {
        static HELD: [OnceLock<Arc<RenderImage>>; 3] = [const { OnceLock::new() }; 3];
        let bytes: &[u8] = match self {
            Self::Light => include_bytes!("../assets/previews/light.jpg"),
            Self::Dark => include_bytes!("../assets/previews/dark.jpg"),
            Self::Satellite => include_bytes!("../assets/previews/satellite.jpg"),
        };
        HELD[self as usize]
            .get_or_init(|| {
                let image = image::load_from_memory(bytes).expect("a preview the crate carries");
                Arc::new(render_image(image.into_rgba8()))
            })
            .clone()
    }
}

#[derive(Clone)]
enum Ground {
    Blank,
    Tiles(Rc<dyn TileSource>),
    Land(Rc<Outlines>),
}

/// One ground a map can be drawn on.
#[derive(Clone)]
pub struct Basemap {
    pub id: SharedString,
    pub name: SharedString,
    ground: Ground,
    preview: Option<MapPreview>,
    dark: bool,
    graticule: bool,
    credits: Vec<Credit>,
}

impl Basemap {
    fn new(id: impl Into<SharedString>, name: impl Into<SharedString>, ground: Ground) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            ground,
            preview: None,
            dark: false,
            graticule: false,
            credits: Vec::new(),
        }
    }

    /// No ground but the page's own color, with the lines of the globe on it.
    pub fn blank() -> Self {
        Self::new("blank", "Blank", Ground::Blank).graticule(true)
    }

    /// The world's countries drawn as land in the theme's colors: it needs no network.
    pub fn world() -> Self {
        Self::outlines("world", "World", Outlines::world())
    }

    /// Land drawn from outlines of the app's own.
    pub fn outlines(id: impl Into<SharedString>, name: impl Into<SharedString>, outlines: Rc<Outlines>) -> Self {
        Self::new(id, name, Ground::Land(outlines))
    }

    pub fn tiles(id: impl Into<SharedString>, name: impl Into<SharedString>, source: impl TileSource) -> Self {
        let credits = source.credits();
        let mut map = Self::new(id, name, Ground::Tiles(Rc::new(source)));
        map.credits = credits;
        map
    }

    /// Its tiles are dark: what is drawn over them wears the dark scheme, whatever the page does.
    pub fn dark(mut self) -> Self {
        self.dark = true;
        self
    }

    pub fn preview(mut self, preview: MapPreview) -> Self {
        self.preview = Some(preview);
        self
    }

    /// Lines of latitude and longitude over it.
    pub fn graticule(mut self, shown: bool) -> Self {
        self.graticule = shown;
        self
    }

    pub fn credit(mut self, credit: Credit) -> Self {
        self.credits.push(credit);
        self
    }

    pub fn is_dark(&self) -> bool {
        self.dark
    }

    pub(crate) fn credits(&self) -> &[Credit] {
        &self.credits
    }

    pub(crate) fn source(&self) -> Option<&Rc<dyn TileSource>> {
        match &self.ground {
            Ground::Tiles(source) => Some(source),
            _ => None,
        }
    }

    /// Draws it under a view.
    pub(crate) fn paint(&self, map: &Projection, tiles: &mut Tiles, land: &Land, t: &Tokens, brush: &mut Brush) {
        paint_space(map, t, brush);
        match &self.ground {
            Ground::Blank => {}
            Ground::Land(outlines) => land.paint(outlines, map, t, brush),
            Ground::Tiles(source) => {
                tiles.paint(&self.id, map, source.max_zoom(), brush);
                if t.dark && !self.dark {
                    // light tiles are too bright in the dark
                    let veil = t.color_at("card", 0.2);
                    match map.globe() {
                        Some(radius) => disc(map.bounds.center(), radius, veil, brush),
                        None => brush.fill(map.bounds, 0.0, veil),
                    }
                }
            }
        }
        if self.graticule {
            paint_graticule(map, t.color("border"), brush);
        }
        paint_air(map, t, brush);
    }

    /// The 44 by 32 look at it in the choice of basemaps.
    pub(crate) fn swatch(&self, t: &Tokens) -> AnyElement {
        let frame = div()
            .flex_none()
            .w(px(44.0))
            .h(px(32.0))
            .rounded(t.radius("mini"))
            .overflow_hidden()
            .bg(t.color("card"))
            .border_1()
            .border_color(t.color_at("foreground", 0.15));
        if let Some(preview) = self.preview {
            return frame
                .child(img(preview.image()).size_full().object_fit(gpui::ObjectFit::Cover))
                .into_any_element();
        }
        let land = match &self.ground {
            Ground::Land(outlines) => Some(outlines.clone()),
            _ => None,
        };
        let colors = land_colors(t);
        let line = t.color("border");
        frame
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        let whole = land.as_ref().and_then(|land| land.bounds());
                        let view = match whole {
                            Some(whole) => Camera::framing(whole, bounds.size, 0.0, 22.0),
                            None => Camera::new((50.0, 8.0), 0.2),
                        };
                        let look = Projection::new(view, bounds);
                        let brush = &mut Brush::new(window, cx);
                        match land {
                            Some(land) => paint_land(&land.drawn(&look), colors, brush),
                            None => paint_graticule(&look, line, brush),
                        }
                    },
                )
                .size_full(),
            )
            .into_any_element()
    }
}

fn land_colors(t: &Tokens) -> (Hsla, Hsla) {
    (
        t.color("card").blend(t.color_at("foreground", 0.08)),
        t.color("card").blend(t.color_at("foreground", 0.24)),
    )
}

fn paint_land((land, borders): &(Option<Sketch>, Option<Sketch>), (fill, line): (Hsla, Hsla), brush: &mut Brush) {
    if let Some(land) = land {
        brush.sketch(land.clone(), fill);
    }
    if let Some(borders) = borders {
        brush.sketch(borders.clone(), line);
    }
}

type Drawn = (Projection, *const Outlines, (Option<Sketch>, Option<Sketch>));

/// The land as last drawn, kept while the view stands still.
#[derive(Default)]
pub(crate) struct Land(RefCell<Option<Drawn>>);

impl Land {
    fn paint(&self, outlines: &Rc<Outlines>, map: &Projection, t: &Tokens, brush: &mut Brush) {
        let mut held = self.0.borrow_mut();
        let of = Rc::as_ptr(outlines);
        if held.as_ref().is_none_or(|(at, one, _)| at != map || *one != of) {
            *held = Some((*map, of, outlines.drawn(map)));
        }
        if let Some((_, _, drawn)) = held.as_ref() {
            paint_land(drawn, land_colors(t), brush);
        }
    }
}

/// The least spacing of the globe's lines, in degrees, that keeps them apart.
fn graticule_step(degrees_per_pixel: f64) -> f64 {
    const APART: f64 = 64.0;
    [0.01, 0.02, 0.05, 0.1, 0.2, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0]
        .into_iter()
        .find(|step| step / degrees_per_pixel >= APART)
        .unwrap_or(45.0)
}

fn paint_graticule(map: &Projection, color: Hsla, brush: &mut Brush) {
    let [left, top, right, bottom] = map.world_box();
    let step = graticule_step(map.degrees_per_pixel());
    let [west, south, east, north]: MapBounds = {
        let (north, west): Position = unmercator((left, top.max(0.0)));
        let (south, east) = unmercator((right, bottom.min(1.0)));
        [west, south, east, north]
    };
    let marks =
        |from: f64, to: f64| ((from / step).ceil() as i64..=(to / step).floor() as i64).map(move |at| at as f64 * step);
    let across_at = |lat: f64| {
        let y = mercator((lat, 0.0)).1;
        [(left, y), (right, y)]
    };
    let down_at = |lon: f64| {
        let x = mercator((0.0, lon)).0;
        [(x, top.max(0.0)), (x, bottom.min(1.0))]
    };
    let all: Vec<Vec<gpui::Point<Pixels>>> = marks(south, north)
        .map(across_at)
        .chain(marks(west, east).map(down_at))
        .flat_map(|line| map.seen_parts(&line))
        .collect();
    if let Some(path) = lines(all.iter().map(Vec::as_slice), Stroke::new(1.0), map.bounds) {
        brush.sketch(path, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Bounds, point, size};

    #[test]
    fn the_world_is_read_and_drawn() {
        let world = Outlines::world();
        assert!(world.shapes.len() > 170);
        let room = Bounds::new(point(px(0.0), px(0.0)), size(px(400.0), px(300.0)));
        let (land, borders) = world.drawn(&Projection::new(Camera::new((60.0, 8.0), 3.0), room));
        assert!(land.is_some() && borders.is_some());
        let (land, _) = world.drawn(&Projection::new(Camera::new((-40.0, -120.0), 5.0), room));
        assert!(land.is_none(), "open sea");
    }

    #[test]
    fn the_globes_lines_keep_apart() {
        assert_eq!(graticule_step(0.5), 45.0);
        assert_eq!(graticule_step(0.1), 10.0);
        assert_eq!(graticule_step(0.005), 0.5);
    }

    #[test]
    fn the_previews_are_pictures() {
        for preview in [MapPreview::Light, MapPreview::Dark, MapPreview::Satellite] {
            assert!(preview.image().size(0).width.0 > 40);
        }
    }
}
