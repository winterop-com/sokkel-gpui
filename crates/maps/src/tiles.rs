//! Raster tiles: their sources, the tiles in memory, and their layout below a view.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use gpui::{App, Bounds, Context, Pixels, Point, RenderImage, SharedString, Task, Window, point, px, size};
use image::{Frame, RgbaImage};

use crate::Projection;
use crate::globe::{cover, globe_box};
use crate::paint::Brush;

/// One square of the world. At depth `z`, the world is 2^z squares wide. `x` is counted from the
/// west, and `y` from the north.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TileId {
    pub z: u8,
    pub x: u32,
    pub y: u32,
}

impl TileId {
    pub(crate) fn parent(self) -> Option<Self> {
        (self.z > 0).then(|| Self {
            z: self.z - 1,
            x: self.x / 2,
            y: self.y / 2,
        })
    }
}

/// The owner of the data of a map. The map always shows it in its corner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Credit {
    pub label: SharedString,
    pub href: Option<SharedString>,
}

impl Credit {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            href: None,
        }
    }

    pub fn href(mut self, href: impl Into<SharedString>) -> Self {
        self.href = Some(href.into());
        self
    }
}

/// The reason why a tile did not come, from a [`TileSource`] that knows it. After any other error,
/// the map requests the tile again, with longer and longer pauses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileError {
    /// There is no such tile. The map does not request it again.
    Missing,
    /// The source is busy for this time. The map requests nothing from it during this time.
    Busy(Duration),
}

impl std::fmt::Display for TileError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Missing => write!(f, "there is no such tile"),
            Self::Busy(pause) => write!(f, "the source is busy for {} s", pause.as_secs()),
        }
    }
}

impl std::error::Error for TileError {}

/// The source of the pictures of a basemap: the web, a file of tiles, or a drawing. The map
/// requests each tile one time and keeps it while it is useful. If a tile leaves the view before it
/// arrives, its task is dropped.
pub trait TileSource: 'static {
    /// The picture of a tile, or the reason why there is none: a [`TileError`] when the reason is
    /// known.
    fn tile(&self, id: TileId, cx: &mut App) -> Task<Result<RgbaImage>>;

    /// The makers of the tiles. The map always shows them.
    fn credits(&self) -> Vec<Credit>;

    /// The maximum zoom of the tiles. At a higher zoom, these tiles are drawn larger.
    fn max_zoom(&self) -> u8 {
        19
    }

    /// The number of tiles that the map requests at a time. The middle of the view is first.
    fn at_once(&self) -> usize {
        usize::MAX
    }

    /// A key that is different from that of another source with the same basemap id, such as its
    /// address. When the key changes, the map removes the tiles of the previous source.
    fn key(&self) -> SharedString {
        SharedString::default()
    }
}

/// How much memory the tiles held may take before the least used go.
const HELD: usize = 96 * 1024 * 1024;
/// How long a tile that failed is left alone, doubled each time up to the longest.
const PATIENCE: Duration = Duration::from_secs(2);
const LONGEST: Duration = Duration::from_secs(60);
/// The longest a source is left alone, whatever it says.
const QUIET: Duration = Duration::from_secs(24 * 60 * 60);
/// How many times a tile fails before the map says so.
const TRIES: u32 = 4;

fn patience(tries: u32) -> Duration {
    (PATIENCE * 2u32.pow(tries.min(8))).min(LONGEST)
}

enum Tile {
    Asked { tries: u32, _task: Task<()> },
    Ready(Arc<RenderImage>),
    Failed { at: Instant, tries: u32 },
    Missing,
}

type Key = (SharedString, TileId);

/// What is known of a basemap's source.
#[derive(Default)]
struct Known {
    key: SharedString,
    /// Until when it wants to be left alone.
    quiet: Option<Instant>,
    /// Whether an error of its has been logged.
    told: bool,
}

/// The tiles of a turned view in one picture.
struct Turned {
    /// The view it was drawn for, and the one it shows: a coarse one reaches past the map's edges.
    view: Projection,
    of: Projection,
    coarse: bool,
    basemap: SharedString,
    come: usize,
    image: Arc<RenderImage>,
}

/// How many pixels a point of a coarse picture spans, and how far it reaches past the map's edges.
const COARSE: f32 = 2.0;
const REACH: f32 = 64.0;

/// The tiles a map holds.
#[derive(Default)]
pub(crate) struct Tiles {
    held: HashMap<Key, (Tile, u64)>,
    sources: HashMap<SharedString, Known>,
    frame: u64,
    /// How many have come, by which a picture made of them knows itself stale.
    come: usize,
    /// Looks again when the first tile that failed may be asked for anew.
    wake: Option<(Instant, Task<()>)>,
    turned: Option<Turned>,
    turning: Option<Task<()>>,
}

/// Whether a view has anything of its ground yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Standing {
    Shown,
    Waiting,
    Failed,
}

/// A tile, or the part of a shallower one that stands in for it, and where it goes.
struct Laid {
    image: Arc<RenderImage>,
    /// Where the whole tile would lie, and how much of the world a pixel of it spans: its picture
    /// has a pixel more on every side.
    whole: [f64; 4],
    edge: f64,
    /// The part shown, in the world's square; past its sides on the next turn of the world.
    part: [f64; 4],
}

impl Tiles {
    /// The depth whose tiles are nearest their own size at this zoom.
    fn depth(zoom: f64, most: u8) -> u8 {
        // a 256 tile covers what the 512 world covers one zoom further out
        (zoom + 1.0).round().clamp(0.0, f64::from(most)) as u8
    }

    /// How the view stands.
    pub fn standing(&self, basemap: &SharedString, map: &Projection, most: u8) -> Standing {
        let mut failed = false;
        let quiet = self.sources.get(basemap).is_some_and(|known| known.quiet.is_some());
        for (id, _) in wanted(map, most) {
            let mut here = Some(id);
            while let Some(id) = here {
                if let Some((Tile::Ready(_), _)) = self.held.get(&(basemap.clone(), id)) {
                    return Standing::Shown;
                }
                here = id.parent();
            }
            match self.held.get(&(basemap.clone(), id)) {
                Some((Tile::Failed { tries, .. } | Tile::Asked { tries, .. }, _)) if *tries >= TRIES => failed = true,
                Some((Tile::Missing, _)) => failed = true,
                None if quiet => failed = true,
                _ => return Standing::Waiting,
            }
        }
        if failed { Standing::Failed } else { Standing::Shown }
    }

    /// Forgets which tiles failed, so they are asked for again.
    pub fn retry(&mut self) {
        self.held
            .retain(|_, (tile, _)| !matches!(tile, Tile::Failed { .. } | Tile::Missing));
        self.sources.values_mut().for_each(|known| known.quiet = None);
    }

    /// Forgets a basemap's tiles when its source is another than before.
    fn know(&mut self, basemap: &SharedString, key: SharedString, window: &mut Window) {
        if self.sources.get(basemap).is_some_and(|known| known.key == key) {
            return;
        }
        let gone = self.held.extract_if(|(of, _), _| of == basemap);
        for (_, (tile, _)) in gone {
            if let Tile::Ready(image) = tile {
                window.drop_image(image).ok();
            }
        }
        self.come += 1;
        let known = Known {
            key,
            ..Known::default()
        };
        self.sources.insert(basemap.clone(), known);
    }

    /// Asks for what the view lacks, and lets the least used go.
    pub fn ask<V: 'static>(
        &mut self,
        basemap: &SharedString,
        source: &Rc<dyn TileSource>,
        map: &Projection,
        window: &mut Window,
        cx: &mut Context<V>,
        tiles: fn(&mut V) -> &mut Tiles,
    ) {
        self.know(basemap, source.key(), window);
        self.frame += 1;
        let (frame, now) = (self.frame, cx.background_executor().now());
        let known = self.sources.entry(basemap.clone()).or_default();
        known.quiet = known.quiet.filter(|until| *until > now);
        let quiet = known.quiet;
        let mut due = quiet;
        let mut lacks: Vec<(Key, u32)> = Vec::new();
        for id in from_the_middle(map, source.max_zoom()) {
            let key = (basemap.clone(), id);
            let tries = match self.held.get_mut(&key) {
                Some((Tile::Failed { at, tries }, used)) => {
                    *used = frame;
                    let again = *at + patience(*tries);
                    if again > now {
                        due = Some(due.map_or(again, |due| due.min(again)));
                        continue;
                    }
                    *tries
                }
                Some((_, used)) => {
                    *used = frame;
                    continue;
                }
                None => 0,
            };
            lacks.push((key, tries));
        }
        // nobody waits for what has left the view
        self.held.retain(|_, (tile, used)| match tile {
            Tile::Asked { .. } => *used == frame,
            Tile::Failed { at, tries } => *used == frame || *at + patience(*tries) > now,
            Tile::Ready(_) | Tile::Missing => true,
        });
        let asked = self
            .held
            .values()
            .filter(|(tile, _)| matches!(tile, Tile::Asked { .. }));
        let free = source.at_once().saturating_sub(asked.count());
        for (key, tries) in lacks.into_iter().take(if quiet.is_some() { 0 } else { free }) {
            let asked = source.tile(key.1, cx);
            let landed = key.clone();
            let task = cx.spawn(async move |this, cx| {
                let image = match asked.await {
                    Ok(image) if image.width() > 0 && image.height() > 0 => {
                        let ready = async move { Arc::new(render_image(edged(&image))) };
                        Ok(cx.background_executor().spawn(ready).await)
                    }
                    Ok(_) => Err(anyhow::anyhow!("the tile has no pixels")),
                    Err(error) => Err(error),
                };
                this.update(cx, |this, cx| {
                    let now = cx.background_executor().now();
                    tiles(this).land(landed, image, tries, now);
                    cx.notify();
                })
                .ok();
            });
            self.held.insert(key, (Tile::Asked { tries, _task: task }, frame));
        }
        self.let_go(window);
        if self.wake.as_ref().map(|(at, _)| *at) != due {
            self.wake = due.map(|due| {
                let pause = due.duration_since(now) + Duration::from_millis(1);
                let task = cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(pause).await;
                    this.update(cx, |_, cx| cx.notify()).ok();
                });
                (due, task)
            });
        }
    }

    /// Takes in what came of a tile asked for.
    fn land(&mut self, key: Key, image: Result<Arc<RenderImage>>, tries: u32, now: Instant) {
        let tile = match image {
            Ok(image) => {
                self.come += 1;
                Tile::Ready(image)
            }
            Err(error) => {
                let known = self.sources.entry(key.0.clone()).or_default();
                if !std::mem::replace(&mut known.told, true) {
                    log::warn!("a tile of the basemap {} did not come: {error:#}", key.0);
                }
                match error.downcast_ref::<TileError>() {
                    Some(TileError::Missing) => Tile::Missing,
                    Some(TileError::Busy(pause)) => {
                        known.quiet = Some(now + (*pause).min(QUIET));
                        self.held.remove(&key);
                        return;
                    }
                    None => Tile::Failed {
                        at: now,
                        tries: tries + 1,
                    },
                }
            }
        };
        self.held.insert(key, (tile, self.frame));
    }

    fn let_go(&mut self, window: &mut Window) {
        let size = |tile: &Tile| match tile {
            Tile::Ready(image) => image.as_bytes(0).map_or(0, <[u8]>::len),
            _ => 0,
        };
        let mut held: usize = self.held.values().map(|(tile, _)| size(tile)).sum();
        if held <= HELD {
            return;
        }
        // what the last frame drew may be drawn again on this one
        let mut old: Vec<(u64, Key)> = self
            .held
            .iter()
            .filter(|(_, (tile, used))| *used + 1 < self.frame && size(tile) > 0)
            .map(|(key, (_, used))| (*used, key.clone()))
            .collect();
        old.sort_by_key(|(used, _)| *used);
        for (_, key) in old {
            if held <= HELD {
                break;
            }
            if let Some((tile, _)) = self.held.remove(&key) {
                held -= size(&tile);
                if let Tile::Ready(image) = tile {
                    window.drop_image(image).ok();
                }
            }
        }
    }

    /// Every tile of the view that is there, the shallower ones that stand in for the rest first.
    fn laid(&mut self, basemap: &SharedString, map: &Projection, most: u8) -> Vec<Laid> {
        let frame = self.frame;
        let mut laid = Vec::new();
        for (id, turn) in wanted(map, most) {
            let side = 1.0 / f64::from(1u32 << id.z);
            let left = f64::from(id.x) * side + turn;
            let top = f64::from(id.y) * side;
            let part = [left, top, left + side, top + side];
            let mut from = Some(id);
            while let Some(here) = from {
                if let Some((Tile::Ready(image), used)) = self.held.get_mut(&(basemap.clone(), here)) {
                    *used = frame;
                    let side = 1.0 / f64::from(1u32 << here.z);
                    let (left, top) = (f64::from(here.x) * side + turn, f64::from(here.y) * side);
                    laid.push(Laid {
                        image: image.clone(),
                        whole: [left, top, left + side, top + side],
                        edge: side / f64::from(image.size(0).width.0 - 2),
                        part,
                    });
                    break;
                }
                from = here.parent();
            }
        }
        laid
    }

    pub fn paint(&mut self, basemap: &SharedString, map: &Projection, most: u8, brush: &mut Brush) {
        if !is_plain(map) {
            self.paint_turned(basemap, map, brush);
            return;
        }
        let laid = self.laid(basemap, map, most);
        self.turning = None;
        if let Some(old) = self.turned.take() {
            brush.window.drop_image(old.image).ok();
        }
        let scale = brush.window.scale_factor();
        // on whole device pixels, so neighbors share an edge and no line shows between them
        let place = |[left, top, right, bottom]: [f64; 4]| {
            let snap = |at: Pixels| px((at.as_f32() * scale).round() / scale);
            let (from, to) = (map.world((left, top)), map.world((right, bottom)));
            Bounds::from_corners(point(snap(from.x), snap(from.y)), point(snap(to.x), snap(to.y)))
        };
        for tile in laid {
            let part = place(tile.part);
            // the picture is laid so that the part falls on whole pixels of it
            let pixels = |from: usize, upto: usize| {
                let first = (tile.part[from] - tile.whole[from]) / tile.edge + 1.0;
                (first, (tile.part[upto] - tile.part[from]) / tile.edge)
            };
            let ((left, wide), (top, tall)) = (pixels(0, 2), pixels(1, 3));
            let pixel = size(part.size.width / wide as f32, part.size.height / tall as f32);
            let of = tile.image.size(0).map(|side| side.0 as f32);
            let whole = Bounds::new(
                part.origin - point(pixel.width * left as f32, pixel.height * top as f32),
                size(pixel.width * of.width, pixel.height * of.height),
            );
            brush.image(part, whole, tile.image);
        }
    }

    /// gpui draws pictures upright only, so a turned map is drawn into one picture first, off the UI
    /// thread and one at a time: a coarse one for each new view, and a whole one once the view rests.
    pub fn turn<V: 'static>(
        &mut self,
        basemap: &SharedString,
        map: &Projection,
        most: u8,
        cx: &mut Context<V>,
        tiles: fn(&mut V) -> &mut Tiles,
    ) {
        if is_plain(map) || self.turning.is_some() {
            return;
        }
        let of_this = |one: &&Turned| one.view == *map && one.basemap == *basemap;
        let coarse = match self.turned.as_ref().filter(of_this) {
            Some(one) if !one.coarse && one.come == self.come => return,
            here => here.is_none(),
        };
        let round = map.roundness() > 0.0;
        let reach = px(if coarse && !round { REACH } else { 0.0 });
        let of = if round {
            *map
        } else {
            map.in_box(map.bounds.dilate(reach))
        };
        let laid = self.laid(basemap, map, most);
        let (view, basemap, come) = (*map, basemap.clone(), self.come);
        let drawn = cx.background_executor().spawn(async move {
            let every = if coarse { COARSE } else { 1.0 };
            Arc::new(if round || of.leans() {
                rounded(&of, &laid, every)
            } else {
                turned(&of, &laid, every)
            })
        });
        self.turning = Some(cx.spawn(async move |this, cx| {
            let image = drawn.await;
            this.update(cx, |this, cx| {
                let tiles = tiles(this);
                tiles.turning = None;
                let next = Turned {
                    view,
                    of,
                    coarse,
                    basemap,
                    come,
                    image,
                };
                if let Some(old) = tiles.turned.replace(next) {
                    cx.drop_image(old.image, None);
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// The last picture drawn, moved to where what it shows lies now.
    fn paint_turned(&self, basemap: &SharedString, map: &Projection, brush: &mut Brush) {
        let Some(turned) = self.turned.as_ref().filter(|one| one.basemap == *basemap) else {
            return;
        };
        let whole = if turned.view == *map {
            turned.of.bounds
        } else {
            map.place_of(&turned.of)
        };
        let part = whole.intersect(&map.bounds);
        if part.size.width > px(0.0) && part.size.height > px(0.0) {
            brush.image(part, whole, turned.image.clone());
        }
    }
}

/// Whether pictures can be laid under a view as they are: gpui draws them upright and flat.
pub(crate) fn is_plain(map: &Projection) -> bool {
    map.camera.bearing == 0.0 && map.roundness() == 0.0 && !map.leans()
}

/// The tiles in view, the nearest to its middle first.
fn from_the_middle(map: &Projection, most: u8) -> Vec<TileId> {
    let (x, y) = map.unworld(map.bounds.center());
    let away = |(id, turn): &(TileId, f64)| {
        let side = 1.0 / f64::from(1u32 << id.z);
        let middle = |nth: u32| (f64::from(nth) + 0.5) * side;
        (middle(id.x) + turn - x).hypot(middle(id.y) - y)
    };
    let mut tiles = wanted(map, most);
    tiles.sort_by(|a, b| away(a).total_cmp(&away(b)));
    let mut seen = HashSet::new();
    tiles
        .into_iter()
        .map(|(id, _)| id)
        .filter(|id| seen.insert(*id))
        .collect()
}

/// The tiles in view, each with the turn of the world it stands on.
pub(crate) fn wanted(map: &Projection, most: u8) -> Vec<(TileId, f64)> {
    let z = Tiles::depth(map.camera.zoom, most);
    let across = f64::from(1u32 << z);
    let [left, top, right, bottom] = map.world_box();
    let rows = (top.max(0.0) * across) as i64..=((bottom.min(1.0 - 1e-12) * across) as i64);
    let columns = (left * across).floor() as i64..=(right * across).floor() as i64;
    rows.flat_map(|y| columns.clone().map(move |x| (x, y)))
        // of the box a globe's view spans, only what is on its near side
        .filter(|(x, y)| {
            let at = |step: i64, of: i64| (of as f64 + step as f64 / 2.0) / across;
            let mut spots = (0..9).map(|nth| (at(nth % 3, *x), at(nth / 3, *y)));
            map.roundness() == 0.0 || z == 0 || spots.any(|spot| map.sees_world(spot))
        })
        .map(|(x, y)| {
            let id = TileId {
                z,
                x: x.rem_euclid(1 << z) as u32,
                y: y as u32,
            };
            (id, x.div_euclid(1 << z) as f64)
        })
        .collect()
}

/// A tile with its outermost pixels said twice. gpui samples past a picture's edge into whatever
/// lies beside it in the atlas, which would show as lines between the tiles.
pub(crate) fn edged(tile: &RgbaImage) -> RgbaImage {
    let (width, height) = tile.dimensions();
    RgbaImage::from_fn(width + 2, height + 2, |x, y| {
        *tile.get_pixel(x.saturating_sub(1).min(width - 1), y.saturating_sub(1).min(height - 1))
    })
}

/// gpui's pictures are blue first.
pub(crate) fn render_image(mut image: RgbaImage) -> RenderImage {
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    RenderImage::new(smallvec::smallvec![Frame::new(image)])
}

/// The tiles as a turned view shows them, sampled once for each `every` points of it.
fn turned(map: &Projection, laid: &[Laid], every: f32) -> RenderImage {
    let samples = |side: Pixels| (side.as_f32() / every).ceil().max(1.0) as u32;
    let (width, height) = (samples(map.bounds.size.width), samples(map.bounds.size.height));
    let mut out = vec![0u8; width as usize * height as usize * 4];
    let first = map.bounds.origin + point(px(every / 2.0), px(every / 2.0));
    let origin = map.unworld(first);
    let step = |by| {
        let to = map.unworld(first + by);
        (to.0 - origin.0, to.1 - origin.1)
    };
    let (across, down) = (step(point(px(every), px(0.0))), step(point(px(0.0), px(every))));
    for tile in laid {
        let Some(bytes) = tile.image.as_bytes(0) else {
            continue;
        };
        let of = tile.image.size(0);
        let (wide, tall) = (of.width.0 as usize, of.height.0 as usize);
        let [left, top, right, bottom] = tile.part;
        let corners = [(left, top), (right, top), (left, bottom), (right, bottom)]
            .map(|corner| map.world(corner) - map.bounds.origin);
        // the samples the part may cover, along each side
        let covered = |side: fn(&Point<Pixels>) -> Pixels, most: u32| {
            let along = corners.iter().map(|corner| side(corner).as_f32() / every);
            let (from, upto) = along.fold((f32::MAX, f32::MIN), |(a, b), at| (a.min(at), b.max(at)));
            (from - 1.0).max(0.0) as u32..((upto + 1.0).max(0.0).ceil() as u32).min(most)
        };
        let columns = covered(|corner| corner.x, width);
        let rows = covered(|corner| corner.y, height);
        let whole = tile.whole;
        // the picture's own pixels, one in from its edge, in parts of 256
        let scale = |from: f64, upto: f64, side: usize| (side - 2) as f64 / (upto - from) * 256.0;
        let (to_u, to_v) = (scale(whole[0], whole[2], wide), scale(whole[1], whole[3], tall));
        for row in rows {
            let start = (origin.0 + down.0 * f64::from(row), origin.1 + down.1 * f64::from(row));
            for column in columns.clone() {
                let x = start.0 + across.0 * f64::from(column);
                let y = start.1 + across.1 * f64::from(column);
                if x < left || x >= right || y < top || y >= bottom {
                    continue;
                }
                let u = ((x - whole[0]) * to_u) as usize + 128;
                let v = ((y - whole[1]) * to_v) as usize + 128;
                let (u0, v0) = ((u >> 8).min(wide - 2), (v >> 8).min(tall - 2));
                let (fu, fv) = ((u & 255) as u32, (v & 255) as u32);
                let upper = (v0 * wide + u0) * 4;
                let (upper, lower) = (&bytes[upper..upper + 8], &bytes[upper + wide * 4..upper + wide * 4 + 8]);
                let at = (row as usize * width as usize + column as usize) * 4;
                for (channel, out) in out[at..at + 4].iter_mut().enumerate() {
                    let mix = |line: &[u8]| u32::from(line[channel]) * (256 - fu) + u32::from(line[channel + 4]) * fu;
                    *out = ((mix(upper) * (256 - fv) + mix(lower) * fv + 32768) >> 16) as u8;
                }
            }
        }
    }
    let image = RgbaImage::from_raw(width, height, out).expect("a pixel for every point");
    RenderImage::new(smallvec::smallvec![Frame::new(image)])
}

/// The tiles as a globe or a map that leans shows them, sampled once for each `every` points of the
/// map; clear round a globe.
fn rounded(map: &Projection, laid: &[Laid], every: f32) -> RenderImage {
    let samples = |side: Pixels| (side.as_f32() / every).ceil().max(1.0) as u32;
    let (width, height) = (samples(map.bounds.size.width), samples(map.bounds.size.height));
    let mut out = RgbaImage::new(width, height);
    let radius = map.globe().unwrap_or(f32::INFINITY);
    let (middle, origin) = (map.bounds.center(), map.bounds.origin);
    // the tile over each spot of their depth, the last laid on top
    let across = laid
        .first()
        .map_or(1.0, |tile| (1.0 / (tile.part[2] - tile.part[0])).round());
    let spot = |x: f64, y: f64| ((x * across).floor() as i64, (y * across).floor() as i64);
    let half = 0.5 / across;
    let tiles: HashMap<_, _> = laid
        .iter()
        .filter_map(|tile| {
            Some((
                spot(tile.part[0] + half, tile.part[1] + half),
                (tile, tile.image.as_bytes(0)?),
            ))
        })
        .collect();
    let shown = globe_box(map, radius);
    let range = |from: Pixels, to: Pixels, first: Pixels, most: u32| {
        let at = |side: Pixels| ((side - first).as_f32() / every).max(0.0);
        at(from) as u32..(at(to).ceil() as u32).min(most)
    };
    for row in range(shown.top(), shown.bottom(), origin.y, height) {
        for column in range(shown.left(), shown.right(), origin.x, width) {
            let at = |nth: u32| px((nth as f32 + 0.5) * every);
            let here = origin + point(at(column), at(row));
            let share = cover(middle, radius, here);
            if share <= 0.0 {
                continue;
            }
            let (x, y) = map.unworld(here);
            // the poles wear the last row there is
            let y = y.clamp(0.0, 1.0 - 1e-9);
            let Some((tile, bytes)) = tiles.get(&spot(x, y)) else {
                continue;
            };
            let of = tile.image.size(0).map(|side| side.0 as usize);
            let whole = tile.whole;
            let along = |at: f64, from: f64, to: f64, side: usize| {
                let at = (at - from) / (to - from) * (side - 2) as f64 + 0.5;
                ((at as usize).min(side - 2), at.fract() as f32)
            };
            let (u, fu) = along(x, whole[0], whole[2], of.width);
            let (v, fv) = along(y, whole[1], whole[3], of.height);
            let upper = (v * of.width + u) * 4;
            let lower = upper + of.width * 4;
            let pixel = out.get_pixel_mut(column, row);
            for channel in 0..4 {
                let mix = |line: usize| {
                    let (a, b) = (bytes[line + channel], bytes[line + 4 + channel]);
                    f32::from(a) * (1.0 - fu) + f32::from(b) * fu
                };
                pixel.0[channel] = (mix(upper) * (1.0 - fv) + mix(lower) * fv).round() as u8;
            }
            pixel.0[3] = (f32::from(pixel.0[3]) * share).round() as u8;
        }
    }
    RenderImage::new(smallvec::smallvec![Frame::new(out)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Camera;

    fn map(center: (f64, f64), zoom: f64, bearing: f64) -> Projection {
        let room = Bounds::new(point(px(0.0), px(0.0)), size(px(300.0), px(200.0)));
        Projection::new(Camera::new(center, zoom).bearing(bearing), room)
    }

    #[test]
    fn a_view_asks_for_the_tiles_it_shows() {
        let tiles = wanted(&map((0.0, 0.0), 2.0, 0.0), 19);
        assert!(tiles.iter().all(|(id, turn)| id.z == 3 && *turn == 0.0));
        let mut spots: Vec<_> = tiles.iter().map(|(id, _)| (id.x, id.y)).collect();
        spots.sort();
        assert_eq!(spots, [(3, 3), (3, 4), (4, 3), (4, 4)]);
        assert!(wanted(&map((0.0, 0.0), 9.0, 0.0), 5).iter().all(|(id, _)| id.z == 5));
    }

    #[test]
    fn the_world_goes_on_past_the_date_line() {
        let tiles = wanted(&map((0.0, 179.9), 2.0, 0.0), 19);
        assert!(tiles.iter().any(|(id, turn)| id.x == 7 && *turn == 0.0));
        assert!(tiles.iter().any(|(id, turn)| id.x == 0 && *turn == 1.0));
    }

    #[test]
    fn a_turned_view_shows_the_tile_turned() {
        // white in the north of the world, black in the south
        let world = RgbaImage::from_fn(256, 256, |_, y| image::Rgba([if y < 128 { 255 } else { 0 }; 4]));
        let laid = [Laid {
            image: Arc::new(render_image(edged(&world))),
            whole: [0.0, 0.0, 1.0, 1.0],
            edge: 1.0 / 256.0,
            part: [0.0, 0.0, 1.0, 1.0],
        }];
        // with east up, north is to the left
        for every in [1, 2] {
            let image = turned(&map((0.0, 0.0), 1.0, 90.0), &laid, every as f32);
            let bytes = image.as_bytes(0).unwrap();
            let at = |x: usize, y: usize| bytes[(y / every * (300 / every) + x / every) * 4];
            assert_eq!((at(40, 100), at(260, 100)), (255, 0));
        }
    }

    #[test]
    fn a_globe_shows_its_tiles_inside_its_rim() {
        let world = RgbaImage::from_fn(256, 256, |_, y| image::Rgba([if y < 128 { 255 } else { 1 }, 0, 0, 255]));
        let laid = [Laid {
            image: Arc::new(render_image(edged(&world))),
            whole: [0.0, 0.0, 1.0, 1.0],
            edge: 1.0 / 256.0,
            part: [0.0, 0.0, 1.0, 1.0],
        }];
        let globe = map((0.0, 0.0), 0.0, 0.0).round(1.0);
        let image = rounded(&globe, &laid, 1.0);
        let bytes = image.as_bytes(0).unwrap();
        let at = |x: usize, y: usize| (bytes[(y * 300 + x) * 4 + 2], bytes[(y * 300 + x) * 4 + 3]);
        assert_eq!((at(150, 60), at(150, 140), at(2, 2)), ((255, 255), (1, 255), (0, 0)));
    }

    #[test]
    fn a_failure_is_taken_as_what_it_is() {
        let mut tiles = Tiles::default();
        let (basemap, now) = (SharedString::from("chart"), Instant::now());
        let key = |x| (basemap.clone(), TileId { z: 3, x, y: 3 });
        let mut land = |x, error: anyhow::Error, tries| tiles.land(key(x), Err(error), tries, now);
        land(1, TileError::Missing.into(), 0);
        land(2, anyhow::anyhow!("cut off"), 3);
        land(3, TileError::Busy(Duration::MAX).into(), 0);
        assert!(matches!(tiles.held[&key(1)].0, Tile::Missing));
        assert!(matches!(tiles.held[&key(2)].0, Tile::Failed { tries: 4, .. }));
        assert!(!tiles.held.contains_key(&key(3)));
        assert_eq!(tiles.sources[&basemap].quiet, Some(now + QUIET));
        let view = map((0.0, 0.0), 2.0, 0.0);
        assert_eq!(tiles.standing(&basemap, &view, 19), Standing::Failed);
        tiles.retry();
        assert_eq!(tiles.standing(&basemap, &view, 19), Standing::Waiting);
        assert_eq!([1, 4, 9].map(patience).map(|pause| pause.as_secs()), [4, 32, 60]);
    }

    #[test]
    fn the_middle_is_asked_for_first() {
        let view = map((20.0, 30.0), 4.0, 0.0);
        let tiles = from_the_middle(&view, 19);
        let side = 32.0;
        let middle = view.unworld(view.bounds.center());
        assert_eq!(
            (tiles[0].x, tiles[0].y),
            ((middle.0 * side) as u32, (middle.1 * side) as u32)
        );
        // the whole world twice over names each tile once
        let far = from_the_middle(&map((0.0, 0.0), 0.0, 0.0), 0);
        assert_eq!(far.len(), 1);
    }
}
