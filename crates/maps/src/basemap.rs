//! The bottom layer of a map: tiles, land drawn from outlines, or a plain background.

use std::cell::{OnceCell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use anyhow::{Context as _, Result};
use gpui::{AnyElement, Hsla, Pixels, Point, RenderImage, SharedString, canvas, div, img, prelude::*, px};
use serde_json::Value;
use sokkel_gpui::Tokens;

use crate::camera::{mercator, unmercator};
use crate::geodesy::joined_bounds;
use crate::globe::{paint_air, paint_space};
use crate::packed;
use crate::paint::{Brush, Sketch, Stroke, disc, lines, shape};
use crate::street_plan::StreetPlan;
use crate::streets::{DEEPEST, Look, Source, Streets};
use crate::tiles::{Tiles, render_image};
use crate::{Camera, Credit, MapBounds, Position, Projection, TileSource, VectorSource};

/// Countries, coasts or other outlines for a basemap.
#[derive(Debug, Default)]
pub struct Outlines {
    shapes: Vec<Shape>,
    /// What is drawn in their place from a zoom on.
    finer: Option<(f64, Rc<Outlines>)>,
}

type Ring = Vec<(f64, f64)>;

/// How far apart, in pixels, two points of a fine outline are drawn at least.
const APART: f32 = 0.5;

/// A polygon on the world's square, its holes after its outside.
#[derive(Debug)]
struct Shape {
    from: (f64, f64),
    upto: (f64, f64),
    /// Read once it is first in view.
    rings: OnceCell<Vec<Ring>>,
    packed: Option<packed::Polygon>,
}

impl Shape {
    fn new(rings: Vec<Ring>) -> Self {
        let (from, upto) = extent(&rings[0]);
        Self {
            from,
            upto,
            rings: rings.into(),
            packed: None,
        }
    }

    fn rings(&self) -> &[Ring] {
        self.rings
            .get_or_init(|| self.packed.map_or_else(Vec::new, packed::Polygon::rings))
    }

    /// A line of it on the screen. A fine one has many more points than show: without those too near
    /// the one before to be told from it.
    fn seen(&self, line: impl Iterator<Item = Point<Pixels>>) -> Vec<Point<Pixels>> {
        if self.packed.is_none() {
            return line.collect();
        }
        let mut line = line.peekable();
        let mut kept: Vec<Point<Pixels>> = Vec::new();
        while let Some(at) = line.next() {
            let near = |last: &Point<Pixels>| {
                let by = at - *last;
                by.x.abs().max(by.y.abs()) < px(APART)
            };
            if line.peek().is_none() || !kept.last().is_some_and(near) {
                kept.push(at);
            }
        }
        kept
    }
}

impl Outlines {
    /// Reads the polygons of a GeoJSON feature collection.
    pub fn from_geojson(text: &str) -> Result<Self> {
        let value: Value = serde_json::from_str(text).context("the outlines are no JSON")?;
        let features = value["features"].as_array().context("the outlines have no features")?;
        Ok(Self {
            shapes: features
                .iter()
                .flat_map(|one| polygons(&one["geometry"]))
                .map(Shape::new)
                .collect(),
            finer: None,
        })
    }

    /// Draws other outlines in place of these from `zoom` on, such as the same coasts with more
    /// detail.
    pub fn finer(mut self, zoom: f64, outlines: Rc<Self>) -> Self {
        self.finer = Some((zoom, outlines));
        self
    }

    /// The countries of the world, with more detail at a higher zoom. They are from Natural Earth:
    /// at 1:110m, from zoom 3.5 at 1:50m, and from 5 at 1:10m. They are in the public domain.
    pub fn world() -> Rc<Self> {
        thread_local! {
            static WORLD: Rc<Outlines> = {
                let coarse = Outlines::from_geojson(include_str!("../assets/world.json"));
                let near = Outlines::packed(include_bytes!("../assets/world-10m.bin"));
                let region = Outlines::packed(include_bytes!("../assets/world-50m.bin"));
                let world = coarse.expect("the world the crate carries");
                Rc::new(world.finer(3.5, Rc::new(region.finer(5.0, Rc::new(near)))))
            };
        }
        WORLD.with(Rc::clone)
    }

    fn packed(bytes: &'static [u8]) -> Self {
        let shapes = packed::polygons(bytes).map(|one| {
            let [west, south, east, north] = one.bounds;
            Shape {
                from: mercator((north, west)),
                upto: mercator((south, east)),
                rings: OnceCell::new(),
                packed: Some(one),
            }
        });
        Self {
            shapes: shapes.collect(),
            finer: None,
        }
    }

    /// The ones to draw at a zoom.
    fn at_zoom(&self, zoom: f64) -> &Self {
        match &self.finer {
            Some((from, finer)) if zoom >= *from => finer.at_zoom(zoom),
            _ => self,
        }
    }

    fn bounds(&self) -> Option<MapBounds> {
        joined_bounds(self.shapes.iter().map(|shape| {
            let ((north, west), (south, east)) = (unmercator(shape.from), unmercator(shape.upto));
            [west, south, east, north]
        }))
    }

    /// Its land and its borders as a globe shows them.
    fn round(&self, map: &Projection) -> (Option<Sketch>, Option<Sketch>) {
        let middle = (map.camera.center.1 + 180.0) / 360.0;
        let [left, top, right, bottom] = map.world_box();
        let (mut fills, mut edges) = (Vec::new(), Vec::new());
        for shape in &self.shapes {
            let (from, upto) = (shape.from, shape.upto);
            let turn = (middle - (from.0 + upto.0) / 2.0).round();
            if upto.0 + turn < left || from.0 + turn > right || upto.1 < top || from.1 > bottom {
                continue;
            }
            for (nth, ring) in shape.rings().iter().enumerate() {
                let mut ring: Vec<_> = ring.iter().map(|&(x, y)| (x + turn, y)).collect();
                let fill = map.world_ring(&ring);
                if fill.is_empty() && nth == 0 {
                    break;
                }
                fills.push(shape.seen(fill.into_iter()));
                ring.extend(ring.first().copied());
                let seen = map.seen_parts(&ring).into_iter();
                edges.extend(seen.map(|part| shape.seen(part.into_iter())));
            }
        }
        (
            shape(fills.iter().map(Vec::as_slice), map.bounds),
            lines(edges.iter().map(Vec::as_slice), Stroke::new(0.75), map.bounds),
        )
    }

    fn drawn(&self, map: &Projection) -> (Option<Sketch>, Option<Sketch>) {
        let land = self.at_zoom(map.camera.zoom);
        if map.roundness() > 0.0 {
            return land.round(map);
        }
        let [left, top, right, bottom] = map.world_box();
        let mut rings = Vec::new();
        for turn in left.floor() as i64..=right.floor() as i64 {
            let turn = turn as f64;
            for shape in &land.shapes {
                let (from, upto) = (shape.from, shape.upto);
                if upto.0 + turn < left || from.0 + turn > right || upto.1 < top || from.1 > bottom {
                    continue;
                }
                let laid = |ring: &Ring| {
                    let ring = ring.iter().map(|&(x, y)| (x + turn, y));
                    if map.leans() {
                        return shape.seen(map.world_ring(&ring.collect::<Vec<_>>()).into_iter());
                    }
                    shape.seen(ring.map(|at| map.world(at)))
                };
                rings.extend(shape.rings().iter().map(laid));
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
fn polygons(geometry: &Value) -> Vec<Vec<Ring>> {
    let ring = |ring: &Value| -> Ring {
        let points = ring.as_array().into_iter().flatten();
        points
            .filter_map(|at| Some(mercator((at[1].as_f64()?, at[0].as_f64()?))))
            .collect()
    };
    let polygon = |rings: &Value| -> Vec<Ring> { rings.as_array().into_iter().flatten().map(ring).collect() };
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

/// A small preview of a basemap, for the choice between basemaps.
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
    Streets(Source),
}

/// One background for a map.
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

    /// No basemap, only the background color of the page, with the lines of the globe on it.
    pub fn blank() -> Self {
        Self::new("blank", "Blank", Ground::Blank).graticule(true)
    }

    /// The countries of the world as land in the colors of the theme, with more detailed coasts
    /// from the zoom of a region. It needs no network.
    pub fn world() -> Self {
        Self::outlines("world", "World", Outlines::world())
    }

    /// Land from the app's own outlines.
    pub fn outlines(id: impl Into<SharedString>, name: impl Into<SharedString>, outlines: Rc<Outlines>) -> Self {
        Self::new(id, name, Ground::Land(outlines))
    }

    pub fn tiles(id: impl Into<SharedString>, name: impl Into<SharedString>, source: impl TileSource) -> Self {
        let credits = source.credits();
        let mut map = Self::new(id, name, Ground::Tiles(Rc::new(source)));
        map.credits = credits;
        map
    }

    /// A street map from vector tiles in the OpenMapTiles schema. It has water, green areas, roads,
    /// borders and names in the colors of the theme. It is light or dark as the page, or always
    /// dark with [`Basemap::dark`]. The names of places stay upright when the map turns, and the
    /// names of streets follow the streets.
    pub fn streets(id: impl Into<SharedString>, name: impl Into<SharedString>, source: impl VectorSource) -> Self {
        let credits = source.credits();
        let mut map = Self::new(id, name, Ground::Streets(Source::Tiles(Rc::new(source))));
        map.credits = credits;
        map
    }

    /// The app's own streets, without tiles or a server, with the look of [`Basemap::streets`].
    pub fn street_plan(id: impl Into<SharedString>, name: impl Into<SharedString>, plan: &StreetPlan) -> Self {
        let mut map = Self::new(id, name, Ground::Streets(Source::Plan(plan.clone())));
        map.credits = plan.credits().to_vec();
        map
    }

    /// Marks the tiles as dark. The layers on top then use the dark scheme, also on a light page.
    pub fn dark(mut self) -> Self {
        self.dark = true;
        self
    }

    pub fn preview(mut self, preview: MapPreview) -> Self {
        self.preview = Some(preview);
        self
    }

    /// Shows lines of latitude and longitude on top of the basemap.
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

    /// Where its pictures come from; a street map's are drawn in a look.
    pub(crate) fn source(&self, look: &Look, streets: &Streets) -> Option<Rc<dyn TileSource>> {
        match &self.ground {
            Ground::Tiles(source) => Some(source.clone()),
            Ground::Streets(source) => Some(streets.pictures(&self.id, source, *look)),
            _ => None,
        }
    }

    /// How deep its pictures go, of a ground that has any.
    pub(crate) fn deepest(&self) -> Option<u8> {
        match &self.ground {
            Ground::Tiles(source) => Some(source.max_zoom()),
            Ground::Streets(_) => Some(DEEPEST),
            _ => None,
        }
    }

    /// How deep the vector tiles of a street map go.
    pub(crate) fn streets_deepest(&self) -> Option<u8> {
        match &self.ground {
            Ground::Streets(source) => Some(source.max_zoom()),
            _ => None,
        }
    }

    /// Draws it under a view, so much of it.
    pub(crate) fn paint(
        &self,
        map: &Projection,
        opacity: f32,
        tiles: &mut Tiles,
        land: &Land,
        t: &Tokens,
        brush: &mut Brush,
    ) {
        paint_space(map, t, brush);
        let veil = |color: Hsla, brush: &mut Brush| match map.globe() {
            Some(radius) => disc(map.bounds.center(), radius, color, brush),
            None => brush.fill(map.bounds, 0.0, color),
        };
        match &self.ground {
            _ if opacity <= 0.0 => {}
            Ground::Blank => {}
            Ground::Land(outlines) => land.paint(outlines, map, t, brush),
            Ground::Streets(_) => {
                veil(Look::new(t, 1.0).ground(), brush);
                tiles.paint(&self.id, map, DEEPEST, brush);
            }
            Ground::Tiles(source) => {
                tiles.paint(&self.id, map, source.max_zoom(), brush);
                if t.dark && !self.dark {
                    // light tiles are too bright in the dark
                    veil(t.color_at("card", 0.2), brush);
                }
            }
        }
        if opacity > 0.0 && opacity < 1.0 {
            // what is under it is the card's color, and gpui paints no picture in part
            veil(t.color_at("card", 1.0 - opacity), brush);
        }
        if self.graticule {
            paint_graticule(map, t.color("border"), brush);
        }
        paint_air(map, t, brush);
    }

    /// The 44 by 32 look at it in the choice of basemaps.
    pub(crate) fn swatch(&self, t: &Tokens) -> AnyElement {
        div()
            .flex_none()
            .w(px(44.0))
            .h(px(32.0))
            .rounded(t.radius("mini"))
            .overflow_hidden()
            .bg(t.color("card"))
            .border_1()
            .border_color(t.color_at("foreground", 0.15))
            .child(self.look(t))
            .into_any_element()
    }

    /// A small look at it that fills its box.
    pub(crate) fn look(&self, t: &Tokens) -> AnyElement {
        let preview = self.preview.or(match self.ground {
            Ground::Streets(_) if t.dark || self.dark => Some(MapPreview::Dark),
            Ground::Streets(_) => Some(MapPreview::Light),
            _ => None,
        });
        if let Some(preview) = preview {
            let picture = img(preview.image()).size_full().rounded(t.radius("mini"));
            return picture.object_fit(gpui::ObjectFit::Cover).into_any_element();
        }
        let land = match &self.ground {
            Ground::Land(outlines) => Some(outlines.clone()),
            _ => None,
        };
        let colors = land_colors(t);
        let line = t.color("border");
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
        .size_full()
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
    fn the_coasts_are_finer_further_in() {
        let world = Outlines::world();
        // the outlines round Bergen
        let (x, y) = mercator((60.4, 5.3));
        let points = |zoom: f64| -> usize {
            let near = |one: &&Shape| one.from.0 < x && x < one.upto.0 && one.from.1 < y && y < one.upto.1;
            let shapes = world.at_zoom(zoom).shapes.iter().filter(near);
            shapes.flat_map(Shape::rings).map(Vec::len).sum()
        };
        let (coarse, region, near) = (points(3.4), points(3.5), points(5.0));
        assert!(coarse * 3 < region && region * 3 < near, "{coarse}, {region}, {near}");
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
