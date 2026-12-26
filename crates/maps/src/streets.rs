//! A street map from vector tiles, with a small fixed look in the colors of the theme.
//!
//! Each square of the map is drawn to a picture outside the UI thread. The map then keeps this
//! picture and uses it as any other tile. The pictures do not contain the names of places, which
//! are drawn upright on top of the map.

use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use anyhow::{Result, anyhow};
use futures_util::FutureExt as _;
use futures_util::future::{LocalBoxFuture, Shared, WeakShared};
use gpui::{App, Bounds, Hsla, Pixels, Point, Rgba, ShapedLine, SharedString, Task, TextAlign, Window, point, px};
use image::RgbaImage;
use sokkel_gpui::{Tokens, one_line};
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, StrokeDash, Transform};

use crate::chart::{Chart, Feature, Kind, PlaceName, PlaceSize, RoadClass, StreetName};
use crate::layer::MapFrame;
use crate::paint::lengths;
use crate::street_names::{
    Lettered, Lettering, Spot, laid as laid_along, letters_at, named_from, painted as painted_along, room,
};
use crate::street_plan::StreetPlan;
use crate::tiles::wanted;
use crate::{Credit, Projection, TileError, TileId, TileSource};

/// The source of the vector tiles of a street map: Mapbox Vector Tiles in the OpenMapTiles schema,
/// plain or compressed with gzip. It can be the web, a file of tiles, or the app itself.
pub trait VectorSource: 'static {
    /// The bytes of a tile, or the reason why there are none: a [`TileError`] when the reason is
    /// known.
    fn vector_tile(&self, id: TileId, cx: &mut App) -> Task<Result<Vec<u8>>>;

    /// The makers of the tiles. The map always shows them.
    fn credits(&self) -> Vec<Credit>;

    /// The maximum zoom of the tiles. At a higher zoom, the map is drawn again from these tiles,
    /// with the same sharpness.
    fn max_zoom(&self) -> u8 {
        14
    }

    /// The number of tiles that the map requests at a time. The middle of the view is first.
    fn at_once(&self) -> usize {
        usize::MAX
    }

    /// A key that is different from that of another source with the same basemap id, such as its
    /// address.
    fn key(&self) -> SharedString {
        SharedString::default()
    }
}

/// What a street map is drawn from.
#[derive(Clone)]
pub(crate) enum Source {
    Tiles(Rc<dyn VectorSource>),
    Plan(StreetPlan),
}

impl Source {
    pub fn credits(&self) -> Vec<Credit> {
        match self {
            Self::Tiles(source) => source.credits(),
            Self::Plan(plan) => plan.credits().to_vec(),
        }
    }

    pub fn max_zoom(&self) -> u8 {
        match self {
            Self::Tiles(source) => source.max_zoom(),
            Self::Plan(_) => 14,
        }
    }

    fn at_once(&self) -> usize {
        match self {
            Self::Tiles(source) => source.at_once(),
            // each goes through the whole plan, and there are only so many cores
            Self::Plan(_) => 8,
        }
    }

    fn key(&self) -> SharedString {
        match self {
            Self::Tiles(source) => source.key(),
            Self::Plan(plan) => plan.key(),
        }
    }

    fn chart(&self, id: TileId, cx: &mut App) -> Task<Result<Chart>> {
        let work = cx.background_executor().clone();
        match self {
            Self::Tiles(source) => {
                let bytes = source.vector_tile(id, cx);
                cx.spawn(async move |_| {
                    let bytes = bytes.await?;
                    work.spawn(async move { Chart::read(&bytes) }).await
                })
            }
            Self::Plan(plan) => {
                let plan = plan.clone();
                work.spawn(async move { Ok(plan.chart(id)) })
            }
        }
    }
}

/// The deepest pictures drawn: those of the closest zoom there is.
pub(crate) const DEEPEST: u8 = 23;
/// How wide a picture is on the map, in points.
const SIDE: f32 = 256.0;
/// How much memory the tiles read may take before the least used go, and how many keep their names
/// longer: more than there are pictures held.
const HELD: usize = 48 * 1024 * 1024;
const NAMED: usize = 512;
/// About how far along a street its name is said again, how near two of the same may be, and the
/// most names of streets on a map.
const AGAIN: f32 = 320.0;
const APART: f64 = 200.0;
const WRITTEN: usize = 400;

/// The colors of a street map on a theme, and how many pixels a point has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    ground: Hsla,
    park: Hsla,
    wood: Hsla,
    water: Hsla,
    border: Hsla,
    path: Hsla,
    street: Hsla,
    casing: Hsla,
    road: Hsla,
    tunnel: Hsla,
    dense: u8,
}

impl Look {
    pub fn new(t: &Tokens, scale: f32) -> Self {
        let ink = |share: f32| t.color("card").blend(t.color_at("foreground", share));
        let [ground, park, wood, water, border, path, street, casing, road, tunnel] = if t.dark {
            [0.0, 0.05, 0.08, 0.11, 0.3, 0.07, 0.09, 0.2, 0.05, 0.03]
        } else {
            [0.06, 0.1, 0.14, 0.24, 0.32, 0.09, 0.13, 0.18, 0.0, 0.08]
        };
        Self {
            ground: ink(ground),
            park: ink(park),
            wood: ink(wood),
            water: ink(water),
            border: ink(border),
            path: ink(path),
            street: ink(street),
            casing: ink(casing),
            road: ink(road),
            tunnel: ink(tunnel),
            dense: scale.ceil().clamp(1.0, 3.0) as u8,
        }
    }

    pub fn ground(&self) -> Hsla {
        self.ground
    }

    /// The strokes or the fill of a kind of feature at a zoom, each under all of the next; widths in
    /// points.
    pub fn coats(&self, kind: Kind, zoom: f32) -> Vec<Coat> {
        let fill = |color| {
            vec![Coat {
                color,
                width: 0.0,
                dash: false,
            }]
        };
        let line = |color, width| Coat {
            color,
            width,
            dash: false,
        };
        match kind {
            Kind::Park => fill(self.park),
            Kind::Wood => fill(self.wood),
            Kind::Water => fill(self.water),
            Kind::Stream => vec![line(self.water, grown(zoom, 1.3, (10.0, 0.8), (20.0, 8.0)))],
            Kind::Road(road) | Kind::Tunnel(road) => {
                let under = matches!(kind, Kind::Tunnel(_));
                let inside = if under { self.tunnel } else { self.road };
                match road {
                    RoadClass::Path => vec![line(self.path, grown(zoom, 1.2, (13.0, 1.0), (20.0, 10.0)))],
                    RoadClass::Street => {
                        let color = if under { self.tunnel } else { self.street };
                        vec![line(color, grown(zoom, 1.55, (13.0, 1.8), (20.0, 20.0)))]
                    }
                    RoadClass::Main if zoom < 11.0 => vec![line(self.street, 2.0)],
                    RoadClass::Main => vec![
                        line(self.casing, grown(zoom, 1.3, (10.0, 3.0), (20.0, 23.0))),
                        line(inside, grown(zoom, 1.3, (10.0, 2.0), (20.0, 20.0))),
                    ],
                    RoadClass::Motorway if zoom < 6.0 => vec![line(self.street, 1.3)],
                    RoadClass::Motorway => vec![
                        line(self.casing, grown(zoom, 1.4, (6.0, 3.0), (20.0, 40.0))),
                        line(inside, grown(zoom, 1.4, (6.0, 1.3), (20.0, 30.0))),
                    ],
                }
            }
            Kind::Region => vec![Coat {
                color: self.border,
                width: grown(zoom, 1.0, (7.0, 0.8), (11.0, 1.5)),
                dash: true,
            }],
            Kind::Country => vec![line(self.border, grown(zoom, 1.0, (3.0, 1.0), (12.0, 2.5)))],
        }
    }
}

/// One stroke of a feature, or its fill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Coat {
    pub color: Hsla,
    pub width: f32,
    pub dash: bool,
}

/// A width between two zooms, growing by `base` with each.
fn grown(zoom: f32, base: f32, (from, thin): (f32, f32), (upto, thick): (f32, f32)) -> f32 {
    let (at, whole) = ((zoom - from).clamp(0.0, upto - from), upto - from);
    let share = if base == 1.0 {
        at / whole
    } else {
        (base.powf(at) - 1.0) / (base.powf(whole) - 1.0)
    };
    thin + (thick - thin) * share
}

/// The tile a picture is drawn from: one covers what 512 points do at its own depth, so four
/// pictures share it, and all those further in share the deepest.
pub(crate) fn from_tile(id: TileId, deepest: u8) -> TileId {
    let z = id.z.saturating_sub(1).min(deepest);
    let by = id.z - z;
    TileId {
        z,
        x: id.x >> by,
        y: id.y >> by,
    }
}

/// Where in its tile a picture lies: its corner, and how much of the tile it is wide.
fn within(id: TileId, of: TileId) -> ([f32; 2], f32) {
    let across = 1u32 << (id.z - of.z);
    let along = |at: u32, from: u32| (at - from * across) as f32 / across as f32;
    ([along(id.x, of.x), along(id.y, of.y)], 1.0 / across as f32)
}

fn skia(color: Hsla) -> Color {
    let Rgba { r, g, b, a } = color.into();
    let held = |part: f32| part.clamp(0.0, 1.0);
    Color::from_rgba(held(r), held(g), held(b), held(a)).unwrap_or(Color::BLACK)
}

/// The picture of a square of the map from the tile it lies in.
pub(crate) fn drawn(chart: &Chart, of: TileId, id: TileId, look: &Look) -> RgbaImage {
    let side = SIDE as u32 * u32::from(look.dense);
    let zoom = f32::from(id.z) - 1.0;
    let ([left, top], wide) = within(id, of);
    let scale = side as f32 / wide;
    let mut sheet = Pixmap::new(side, side).expect("a picture has a size");
    sheet.fill(skia(look.ground()));
    // so much past its edge a wide road still shows
    let past = 24.0 * f32::from(look.dense) / scale;
    let seen = |one: &&Feature| {
        let [l, t, r, b] = one.extent;
        r >= left - past && b >= top - past && l <= left + wide + past && t <= top + wide + past
    };
    let place = |[x, y]: [f32; 2]| ((x - left) * scale, (y - top) * scale);
    let kinds = chart.features.chunk_by(|a, b| a.kind == b.kind);
    let mut roads = Vec::new();
    for kind in kinds {
        let of = kind[0].kind;
        let mut path = PathBuilder::new();
        for one in kind.iter().filter(seen) {
            let [l, t, r, b] = one.extent;
            if of.is_area() && (r - l).max(b - t) * scale < 0.5 {
                continue;
            }
            for line in &one.lines {
                laid(line.iter().map(|at| place(*at)), of.is_area(), &mut path);
            }
        }
        let Some(path) = path.finish() else {
            continue;
        };
        let coats = look.coats(of, zoom);
        if let Kind::Road(_) = of {
            // the casings of all roads of a kind lie under them, and a plainer road under a grander
            roads.push((path, coats));
            continue;
        }
        if of > Kind::Road(RoadClass::Motorway) {
            finished(&mut roads, look, &mut sheet);
        }
        for coat in coats {
            painted(&path, of.is_area(), coat, look, &mut sheet);
        }
    }
    finished(&mut roads, look, &mut sheet);
    // every color is opaque, so its parts are not multiplied by how much of it there is
    RgbaImage::from_raw(side, side, sheet.take()).expect("four bytes for every pixel")
}

/// Paints the roads gathered: every casing first, so roads that cross run into each other.
fn finished(roads: &mut Vec<(tiny_skia::Path, Vec<Coat>)>, look: &Look, sheet: &mut Pixmap) {
    let last = |coats: &[Coat], nth: usize| nth + 1 == coats.len();
    for under in [true, false] {
        for (path, coats) in roads.iter() {
            for (nth, coat) in coats.iter().enumerate() {
                if last(coats, nth) != under {
                    painted(path, false, *coat, look, sheet);
                }
            }
        }
    }
    roads.clear();
}

fn painted(path: &tiny_skia::Path, area: bool, coat: Coat, look: &Look, sheet: &mut Pixmap) {
    let mut paint = Paint::default();
    paint.set_color(skia(coat.color));
    if area {
        sheet.fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
        return;
    }
    let width = coat.width * f32::from(look.dense);
    let stroke = Stroke {
        width,
        line_cap: if coat.dash { LineCap::Butt } else { LineCap::Round },
        line_join: LineJoin::Round,
        dash: coat
            .dash
            .then(|| StrokeDash::new(vec![width * 3.0, width * 2.0], 0.0))
            .flatten(),
        ..Stroke::default()
    };
    sheet.stroke_path(path, &paint, &stroke, Transform::identity(), None);
}

/// One line or ring added to a path, without the points too near the one before to be told from it.
fn laid(points: impl ExactSizeIterator<Item = (f32, f32)>, closed: bool, path: &mut PathBuilder) {
    const APART: f32 = 0.35;
    let last = points.len().saturating_sub(1);
    let mut before = (f32::MAX, f32::MAX);
    for (nth, (x, y)) in points.enumerate() {
        if nth == 0 {
            path.move_to(x, y);
        } else if nth == last || (x - before.0).abs().max((y - before.1).abs()) >= APART {
            path.line_to(x, y);
        } else {
            continue;
        }
        before = (x, y);
    }
    if closed {
        path.close();
    }
}

/// Why a tile did not come, told to every picture that waits for it.
#[derive(Clone)]
enum Why {
    Known(TileError),
    Other(SharedString),
}

impl From<anyhow::Error> for Why {
    fn from(error: anyhow::Error) -> Self {
        match error.downcast_ref::<TileError>() {
            Some(known) => Self::Known(*known),
            None => Self::Other(format!("{error:#}").into()),
        }
    }
}

impl From<Why> for anyhow::Error {
    fn from(why: Why) -> Self {
        match why {
            Why::Known(known) => known.into(),
            Why::Other(said) => anyhow!(said),
        }
    }
}

type Coming = LocalBoxFuture<'static, Result<Arc<Chart>, Why>>;

/// A tile on its way, for as long as a picture waits for it, or read.
enum Held {
    Coming(WeakShared<Coming>),
    Read(Arc<Chart>, usize),
}

/// What a tile names, kept longer than the tile.
struct Names {
    places: Vec<PlaceName>,
    streets: Vec<Arc<StreetName>>,
}

/// A place on a street in view where its name may stand.
struct Along {
    street: Arc<StreetName>,
    /// How far along it, in its tile.
    far: f32,
    tile: TileId,
    turn: f64,
    /// On the world's square, and on the screen.
    world: (f64, f64),
    at: Point<Pixels>,
}

#[derive(Default)]
struct Shelf {
    key: SharedString,
    charts: HashMap<TileId, (Held, u64)>,
    names: HashMap<TileId, (Names, u64)>,
    lettered: Lettered,
    /// Counts what is asked of it, so the least used can go.
    asked: u64,
}

impl Shelf {
    fn put(&mut self, id: TileId, chart: &Arc<Chart>) {
        self.asked += 1;
        let asked = self.asked;
        if let Some((Held::Read(..), used)) = self.charts.get_mut(&id) {
            *used = asked;
            return;
        }
        let names = chart
            .names
            .iter()
            .filter(|name| name.at.iter().all(|at| (0.0..1.0).contains(at)));
        let names = Names {
            places: names.cloned().collect(),
            streets: chart.streets.clone(),
        };
        self.names.insert(id, (names, asked));
        self.charts
            .insert(id, (Held::Read(chart.clone(), chart.weight()), asked));
        let weight = |held: &Held| match held {
            Held::Read(_, weight) => *weight,
            Held::Coming(_) => 0,
        };
        let mut whole: usize = self.charts.values().map(|(held, _)| weight(held)).sum();
        while whole > HELD {
            let read = self
                .charts
                .iter()
                .filter(|(of, (held, _))| **of != id && weight(held) > 0);
            let Some((oldest, less)) = read
                .min_by_key(|(_, (_, used))| *used)
                .map(|(of, (held, _))| (*of, weight(held)))
            else {
                break;
            };
            self.charts.remove(&oldest);
            whole -= less;
        }
        while self.names.len() > NAMED {
            let oldest = self.names.iter().min_by_key(|(_, (_, used))| *used).map(|(of, _)| *of);
            self.names.remove(&oldest.expect("there are some"));
        }
    }
}

/// The vector tiles a map has read.
#[derive(Clone, Default)]
pub(crate) struct Streets(Rc<RefCell<Shelf>>);

impl Streets {
    /// The pictures of a source in a look, as the map asks for any others.
    pub fn pictures(&self, basemap: &SharedString, source: &Source, look: Look) -> Rc<dyn TileSource> {
        let key = SharedString::from(format!("{basemap} {}", source.key()));
        let mut shelf = self.0.borrow_mut();
        if shelf.key != key {
            *shelf = Shelf {
                key,
                ..Shelf::default()
            };
        }
        Rc::new(Pictures {
            source: source.clone(),
            look,
            streets: self.clone(),
        })
    }

    /// A tile once it is read; those who ask for one on its way wait for the same.
    fn chart(&self, id: TileId, source: &Source, cx: &mut App) -> Shared<Coming> {
        let mut shelf = self.0.borrow_mut();
        match shelf.charts.get(&id) {
            Some((Held::Read(chart, _), _)) => return std::future::ready(Ok(chart.clone())).boxed_local().shared(),
            Some((Held::Coming(coming), _)) => {
                if let Some(coming) = coming.upgrade() {
                    return coming;
                }
            }
            None => {}
        }
        // of those nobody waited for any more
        shelf.charts.retain(|_, (held, _)| match held {
            Held::Coming(coming) => coming.upgrade().is_some(),
            Held::Read(..) => true,
        });
        let read = source.chart(id, cx);
        let coming = async move { Ok(Arc::new(read.await?)) };
        let coming = coming.boxed_local().shared();
        if let Some(weak) = coming.downgrade() {
            shelf.charts.insert(id, (Held::Coming(weak), 0));
        }
        coming
    }

    /// The names of the places in view, the largest first, and where each lies; and where on the
    /// streets in view a name may stand, the grandest first.
    fn names(&self, map: &Projection, deepest: u8) -> (Vec<(PlaceName, Point<Pixels>)>, Vec<Along>) {
        let mut shelf = self.0.borrow_mut();
        shelf.asked += 1;
        let asked = shelf.asked;
        let (mut named, mut along) = (Vec::new(), Vec::new());
        let (mut seen, mut streets) = (HashSet::new(), HashSet::new());
        for (id, turn) in wanted(map, DEEPEST) {
            let id = from_tile(id, deepest);
            if !seen.insert((id, turn as i64)) {
                continue;
            }
            // those of a shallower one stand in, as its picture does
            let mut from = Some(id);
            while let Some(here) = from {
                let Some((names, used)) = shelf.names.get_mut(&here) else {
                    from = here.parent();
                    continue;
                };
                *used = asked;
                let across = f64::from(1u32 << here.z);
                let (corner, wide) = within(id, here);
                if streets.insert((here, turn as i64)) {
                    let on = names.streets.iter();
                    on.for_each(|street| stands(street, here, turn, map, &mut along));
                }
                for name in &names.places {
                    let inside = (0..2).all(|side| (corner[side]..corner[side] + wide).contains(&name.at[side]));
                    let x = (f64::from(here.x) + f64::from(name.at[0])) / across + turn;
                    let y = (f64::from(here.y) + f64::from(name.at[1])) / across;
                    let at = map.world((x, y));
                    if inside && map.sees_world((x, y)) && map.bounds.contains(&at) {
                        named.push((name.clone(), at));
                    }
                }
                break;
            }
        }
        named.sort_by(|(a, _), (b, _)| (a.size, a.rank, &a.text).cmp(&(b.size, b.rank, &b.text)));
        // told apart by where they are on the earth, so the same ones stay as the map moves
        along.sort_by(|a, b| {
            let order = |one: &Along| (Reverse(one.street.class), one.street.text.clone());
            let place = a.world.0.total_cmp(&b.world.0).then(a.world.1.total_cmp(&b.world.1));
            order(a).cmp(&order(b)).then(place)
        });
        (named, along)
    }

    /// Writes the names of places where no layer's label stands, and those of streets where neither
    /// does, `scale` times their size.
    pub fn named(
        &self,
        deepest: u8,
        scale: f32,
        frame: &mut MapFrame,
        look: &Look,
        window: &mut Window,
    ) -> impl FnOnce(&mut Window, &mut App) + use<> {
        let t = frame.t.clone();
        let zoom = frame.map.camera.zoom as f32;
        let mut words = Vec::new();
        let (places, along) = self.names(&frame.map, deepest);
        for (name, at) in places {
            let Some((size, weight, loud)) = writing(name.size, zoom) else {
                continue;
            };
            let size = t.px(size * scale);
            let text = one_line(&if loud {
                name.text.to_uppercase().into()
            } else {
                name.text
            });
            let line = |color: Hsla| -> ShapedLine {
                let mut style = window.text_style();
                style.font_family = t.sans(weight);
                style.color = color;
                let runs = [style.to_run(text.len())];
                window.text_system().shape_line(text.clone(), size, &runs, None)
            };
            let ink = line(t.color(if loud { "muted-foreground" } else { "foreground" }));
            let tall = size * 1.25;
            let place = Bounds::centered_at(at, gpui::size(ink.width, tall));
            // apart enough that two names are not read as one
            if frame.take(place.dilate(px(3.0)), false) {
                words.push((place.origin, tall, ink, line(look.ground())));
            }
        }
        let wide = t.px(1.2 * scale);
        let streets = self.along(along, scale, frame, window);
        let (ink, ground) = (t.color("muted-foreground"), look.ground());
        move |window, cx| {
            painted_along(&streets, ink, ground, window, cx);
            for (at, tall, ink, halo) in words {
                for step in 0..8 {
                    let (sin, cos) = (step as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                    let by = point(wide * cos, wide * sin);
                    halo.paint(at + by, tall, TextAlign::Left, None, window, cx).ok();
                }
                ink.paint(at, tall, TextAlign::Left, None, window, cx).ok();
            }
        }
    }
}

impl Streets {
    /// The names of streets laid along them where there is room.
    fn along(
        &self,
        stands: Vec<Along>,
        scale: f32,
        frame: &mut MapFrame,
        window: &mut Window,
    ) -> Vec<(Rc<Lettering>, Vec<Spot>)> {
        let t = frame.t.clone();
        let points = |points: f32| t.px(points * scale).as_f32();
        let (high, halo) = (points(letters_at(frame.map.camera.zoom as f32)), points(1.2));
        let mut said: HashMap<SharedString, Vec<Point<Pixels>>> = HashMap::new();
        let mut written = Vec::new();
        let mut shelf = self.0.borrow_mut();
        for one in stands {
            if written.len() >= WRITTEN {
                break;
            }
            let long = one.street.long();
            let side = across(&frame.map, one.tile);
            // no letter is so narrow that a name on so short a street would fit
            if one.street.text.chars().count() as f32 * high * 0.2 > long * side {
                continue;
            }
            let others = said.get(&one.street.text);
            if others.is_some_and(|others| others.iter().any(|at| (*at - one.at).magnitude() < APART)) {
                continue;
            }
            let name = shelf.lettered.get(&one.street.text, &t, high, halo, window);
            // twice what it needs on a flat map, as the far side of one that leans is smaller
            let around = name.wide / side;
            let (from, upto) = ((one.far - around).max(0.0), (one.far + around).min(long));
            let along = &one.street.along;
            let between = along.partition_point(|at| *at <= from)..along.partition_point(|at| *at < upto);
            let before = [one.street.at(from)].into_iter();
            let (near, far) = (one.street.at(one.far), one.street.at(upto));
            let split = between.start + along[between.clone()].partition_point(|at| *at < one.far);
            let first = before
                .chain(one.street.line[between.start..split].iter().copied())
                .chain([near]);
            let last = one.street.line[split..between.end].iter().copied().chain([far]);
            let place = |at: [f32; 2]| {
                let world = world(at, one.tile, one.turn);
                frame.map.sees_world(world).then(|| frame.map.world(world))
            };
            let Some(mut line) = first.map(place).collect::<Option<Vec<_>>>() else {
                continue;
            };
            let middle = lengths(&line).last().copied().unwrap_or_default();
            let Some(last) = last.map(place).collect::<Option<Vec<_>>>() else {
                continue;
            };
            line.extend(last);
            let Some(spots) = laid_along(&line, middle, &name) else {
                continue;
            };
            let room = room(&name, &spots);
            if room.iter().any(|one| frame.labels.touches(one)) {
                continue;
            }
            room.into_iter().for_each(|one| frame.labels.add(one));
            said.entry(one.street.text.clone()).or_default().push(one.at);
            written.push((name, spots));
        }
        written
    }
}

/// Where a point of a tile is on the world's square.
fn world(at: [f32; 2], tile: TileId, turn: f64) -> (f64, f64) {
    let across = f64::from(1u32 << tile.z);
    let x = (f64::from(tile.x) + f64::from(at[0])) / across + turn;
    (x, (f64::from(tile.y) + f64::from(at[1])) / across)
}

/// How wide a tile is on a map, in points.
fn across(map: &Projection, tile: TileId) -> f32 {
    (512.0 * (map.camera.zoom - f64::from(tile.z)).exp2()) as f32
}

/// The places on a street in view where its name may stand. They are told from the street and the
/// whole zoom alone, so a name stays where it is as the map moves.
fn stands(street: &Arc<StreetName>, tile: TileId, turn: f64, map: &Projection, out: &mut Vec<Along>) {
    if (map.camera.zoom as f32) < named_from(street.class) {
        return;
    }
    let side = across(map, tile) / (map.camera.zoom.fract()).exp2() as f32;
    let times = ((street.long() * side / AGAIN) as usize).clamp(1, 4_096);
    // one whose middle is just past the edge still shows in part
    let seen = map.bounds.dilate(px(100.0));
    for nth in 0..times {
        let far = (nth as f32 + 0.5) * street.long() / times as f32;
        let world = world(street.at(far), tile, turn);
        let at = map.world(world);
        if seen.contains(&at) && map.sees_world(world) {
            out.push(Along {
                street: street.clone(),
                far,
                tile,
                turn,
                world,
                at,
            });
        }
    }
}

/// How the name of a place is written at a zoom: its size, its weight and whether in capitals.
fn writing(place: PlaceSize, zoom: f32) -> Option<(f32, f32, bool)> {
    let shown = |from: f32, upto: f32| (from..upto).contains(&zoom);
    Some(match place {
        PlaceSize::Country if shown(0.0, 9.0) => (grown(zoom, 1.0, (2.0, 10.0), (6.0, 16.0)), 600.0, false),
        PlaceSize::State if shown(5.0, 8.0) => (grown(zoom, 1.0, (5.0, 10.0), (8.0, 13.0)), 400.0, true),
        PlaceSize::Capital if shown(3.0, 16.0) => (grown(zoom, 1.2, (4.0, 12.0), (11.0, 20.0)), 600.0, false),
        PlaceSize::City if shown(3.0, 16.0) => (grown(zoom, 1.2, (4.0, 11.0), (11.0, 18.0)), 400.0, false),
        PlaceSize::Town if shown(6.0, 17.0) => (grown(zoom, 1.2, (7.0, 12.0), (11.0, 14.0)), 400.0, false),
        PlaceSize::Village if shown(9.0, 18.0) => (grown(zoom, 1.2, (7.0, 10.0), (11.0, 12.0)), 400.0, false),
        PlaceSize::Part if shown(10.0, 24.0) => (grown(zoom, 1.0, (10.0, 9.0), (13.0, 10.5)), 400.0, true),
        _ => return None,
    })
}

/// A vector source's tiles as pictures.
struct Pictures {
    source: Source,
    look: Look,
    streets: Streets,
}

impl TileSource for Pictures {
    fn tile(&self, id: TileId, cx: &mut App) -> Task<Result<RgbaImage>> {
        let of = from_tile(id, self.source.max_zoom());
        let chart = self.streets.chart(of, &self.source, cx);
        let (streets, look) = (self.streets.clone(), self.look);
        cx.spawn(async move |cx| {
            let chart = chart.await?;
            streets.0.borrow_mut().put(of, &chart);
            let drawn = async move { drawn(&chart, of, id, &look) };
            Ok(cx.background_executor().spawn(drawn).await)
        })
    }

    fn credits(&self) -> Vec<Credit> {
        self.source.credits()
    }

    fn max_zoom(&self) -> u8 {
        DEEPEST
    }

    fn at_once(&self) -> usize {
        self.source.at_once()
    }

    /// Another look is another set of pictures.
    fn key(&self) -> SharedString {
        format!("{} {:?}", self.source.key(), self.look).into()
    }
}

#[cfg(test)]
mod tests {
    use sokkel_gpui::Appearance;
    use sokkel_gpui_testkit::{VectorFeature, vector_tile};

    use super::*;

    fn look(dark: bool) -> Look {
        Look::new(&Tokens::resolve(&Appearance::default(), dark, false), 1.0)
    }

    fn id(z: u8, x: u32, y: u32) -> TileId {
        TileId { z, x, y }
    }

    fn color(of: Hsla) -> [u8; 4] {
        skia(of).to_color_u8().premultiply().into_bytes()
    }

    trait Bytes {
        fn into_bytes(self) -> [u8; 4];
    }

    impl Bytes for tiny_skia::PremultipliedColorU8 {
        fn into_bytes(self) -> [u8; 4] {
            [self.red(), self.green(), self.blue(), self.alpha()]
        }
    }

    #[test]
    fn a_picture_is_drawn_from_the_tile_a_depth_above_or_the_deepest() {
        assert_eq!(from_tile(id(0, 0, 0), 14), id(0, 0, 0));
        assert_eq!(from_tile(id(12, 9, 6), 14), id(11, 4, 3));
        assert_eq!(from_tile(id(15, 9, 6), 14), id(14, 4, 3));
        assert_eq!(from_tile(id(18, 33, 17), 14), id(14, 2, 1));
        assert_eq!(
            within(id(18, 33, 17), id(14, 2, 1)),
            ([1.0 / 16.0, 1.0 / 16.0], 1.0 / 16.0)
        );
    }

    #[test]
    fn a_name_stays_where_it_is_on_its_street_as_the_map_moves() {
        let line = [[0.0, 0.5], [0.6, 0.45], [1.0, 0.5]];
        let street = StreetName::stretches(RoadClass::Street, &"Quay Street".into(), &line);
        let street = Arc::new(street[0].clone());
        let tile = id(14, 8431, 4747);
        let seen = |zoom: f64, by: f64, bearing: f64| -> Vec<(f64, f64)> {
            let center = crate::camera::unmercator(world([0.5 + by as f32, 0.5], tile, 0.0));
            let bounds = Bounds::new(point(px(0.0), px(0.0)), gpui::size(px(800.0), px(600.0)));
            let map = Projection::new(crate::Camera::new(center, zoom).bearing(bearing), bounds);
            let mut out = Vec::new();
            stands(&street, tile, 0.0, &map, &mut out);
            out.iter().map(|one| one.world).collect()
        };
        // a tile is 1024 points at 15 and 2048 at 16
        assert_eq!((seen(14.9, 0.0, 0.0).len(), seen(15.0, 0.0, 0.0).len()), (0, 3));
        assert_eq!(seen(15.0, 0.0, 0.0), seen(15.0, 0.02, 40.0));
        assert_eq!(seen(15.0, 0.0, 0.0), seen(15.3, 0.0, 0.0));
        let (here, further) = (seen(16.0, 0.0, 0.0), seen(16.0, 0.1, 0.0));
        assert!(here.iter().filter(|at| further.contains(at)).count() >= 2);
    }

    #[test]
    fn a_picture_shows_its_part_of_the_tile() {
        // water in the east of the tile and a road down its middle
        let water = VectorFeature::area([(0.5, -0.1), (1.1, -0.1), (1.1, 1.1), (0.5, 1.1)]);
        let road = VectorFeature::line([(0.75, -0.1), (0.75, 1.1)]).text("class", "primary");
        let chart = Chart::read(&vector_tile([("water", vec![water]), ("transportation", vec![road])])).unwrap();
        for dark in [false, true] {
            let look = look(dark);
            let west = drawn(&chart, id(14, 0, 0), id(15, 0, 0), &look);
            let east = drawn(&chart, id(14, 0, 0), id(15, 1, 0), &look);
            assert_eq!(east.dimensions(), (256, 256));
            assert_eq!(west.get_pixel(100, 128).0, color(look.ground));
            assert_eq!(east.get_pixel(20, 128).0, color(look.water));
            assert_eq!(east.get_pixel(128, 128).0, color(look.road));
            // to the very edge, so no line shows between two
            assert_eq!(east.get_pixel(20, 0).0, color(look.water));
            assert_eq!(east.get_pixel(128, 255).0, color(look.road));
        }
    }

    #[test]
    fn a_picture_further_in_is_as_sharp() {
        let road = VectorFeature::line([(0.5, -0.1), (0.5, 1.1)]).text("class", "path");
        let chart = Chart::read(&vector_tile([("transportation", vec![road])])).unwrap();
        let look = look(false);
        let deep = drawn(&chart, id(14, 0, 0), id(19, 16, 3), &look);
        let between = (0..256).filter(|x| ![color(look.path), color(look.ground)].contains(&deep.get_pixel(*x, 9).0));
        assert!(between.count() <= 2, "its edge is one pixel wide");
    }

    #[test]
    fn a_width_grows_between_its_zooms() {
        let width = |zoom| grown(zoom, 1.3, (10.0, 3.0), (20.0, 23.0));
        assert_eq!(
            (width(4.0), width(10.0), width(20.0), width(23.0)),
            (3.0, 3.0, 23.0, 23.0)
        );
        assert!(width(15.0) < 13.0 && width(15.0) > 3.0);
        assert_eq!(grown(5.0, 1.0, (0.0, 0.0), (10.0, 10.0)), 5.0);
    }

    #[test]
    fn the_least_used_tiles_go_and_their_names_stay() {
        let place = VectorFeature::point((0.5, 0.5))
            .text("class", "town")
            .text("name", "Juniper");
        let chart = Arc::new(Chart::read(&vector_tile([("place", vec![place])])).unwrap());
        let mut shelf = Shelf::default();
        for x in 0..2 {
            shelf.put(id(14, x, 0), &chart);
        }
        // together as much as there may be
        for (held, _) in shelf.charts.values_mut() {
            *held = Held::Read(chart.clone(), HELD / 2);
        }
        // used again, so the other is the older
        shelf.put(id(14, 0, 0), &chart);
        shelf.put(id(14, 9, 0), &chart);
        let mut left: Vec<_> = shelf.charts.keys().map(|of| of.x).collect();
        left.sort();
        assert_eq!(left, [0, 9]);
        assert_eq!(shelf.names.len(), 3);
    }

    /// What reading a tile and drawing its pictures takes, off the UI thread: with `STREET_TILES` over
    /// a folder of real ones, `cargo test --release -p sokkel-gpui-maps --lib -- --ignored --nocapture`.
    #[test]
    #[ignore = "measures and checks nothing"]
    fn how_long_a_picture_takes() {
        let folder = std::env::var_os("STREET_TILES").expect("a folder of tiles");
        let look = Look {
            dense: 2,
            ..look(false)
        };
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            let [z, x, y] = name
                .split('-')
                .map(|part| part.parse::<u32>().unwrap())
                .collect::<Vec<_>>()[..]
            else {
                continue;
            };
            let bytes = std::fs::read(&path).unwrap();
            let began = std::time::Instant::now();
            let chart = Chart::read(&bytes).unwrap();
            let read = began.elapsed();
            let began = std::time::Instant::now();
            let of = id(z as u8, x, y);
            for nth in 0..4 {
                drawn(&chart, of, id(of.z + 1, x * 2 + nth % 2, y * 2 + nth / 2), &look);
            }
            println!(
                "{name}: {} kB read in {read:.1?}, held as {} kB, a picture in {:.1?}",
                bytes.len() / 1024,
                chart.weight() / 1024,
                began.elapsed() / 4
            );
        }
    }
}
