//! Values on a regular grid, such as rainfall, as `GridLayer` of sokkel-ui.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{App, Bounds, Hsla, Pixels, Point, RenderImage, Rgba, Window, point, px, size};
use image::{Rgba as Pixel, RgbaImage};

use crate::camera::{mercator, unmercator};
use crate::geodesy::across;
use crate::paint::{Brush, Sketch, shape};
use crate::tiles::{edged, is_plain, render_image};
use crate::{ColorScale, Drawn, MapBounds, MapFrame, MapPart, Position, Projection};

/// Values on a regular grid of latitude and longitude, row after row. The northernmost row is
/// first, and each row goes from west to east.
#[derive(Clone, Debug, PartialEq)]
pub struct MapGrid {
    bounds: MapBounds,
    columns: usize,
    rows: usize,
    values: Vec<Option<f64>>,
}

impl MapGrid {
    /// Makes a grid. If values are missing at the end, those cells have no value.
    pub fn new(
        bounds: MapBounds,
        columns: usize,
        rows: usize,
        values: impl IntoIterator<Item = impl Into<Option<f64>>>,
    ) -> Self {
        Self {
            bounds,
            columns,
            rows,
            values: values.into_iter().map(Into::into).collect(),
        }
    }

    pub fn bounds(&self) -> MapBounds {
        self.bounds
    }

    fn get(&self, row: usize, column: usize) -> Option<f64> {
        self.values.get(row * self.columns + column).copied().flatten()
    }

    /// The value of the cell that contains a position. It is `None` outside the grid.
    pub fn value_at(&self, (lat, lon): Position) -> Option<f64> {
        let [west, south, east, north] = self.bounds;
        let (wide, along) = (across(west, east), (lon - west).rem_euclid(360.0));
        if along >= wide || lat <= south || lat > north {
            return None;
        }
        let column = (along / wide * self.columns as f64) as usize;
        self.get(self.row_of(lat), column)
    }

    fn row_of(&self, lat: f64) -> usize {
        let [_, south, _, north] = self.bounds;
        let row = (north - lat) / (north - south) * self.rows as f64;
        (row.max(0.0) as usize).min(self.rows.saturating_sub(1))
    }

    /// Whether it has cells, and a place on the map.
    fn is_there(&self) -> bool {
        let [west, south, east, north] = self.bounds;
        let told = self.bounds.iter().all(|side| side.is_finite());
        told && self.columns > 0 && self.rows > 0 && north > south && across(west, east) > 0.0
    }

    /// Its west, north, east and south on the world's square.
    fn square(&self) -> [f64; 4] {
        let [west, south, east, north] = self.bounds;
        let ((left, top), (_, bottom)) = (mercator((north, west)), mercator((south, west)));
        [left, top, left + across(west, east) / 360.0, bottom]
    }

    /// How far down the world's square each line between its rows stands, its ends too.
    fn lines(&self) -> Vec<f64> {
        let [_, south, _, north] = self.bounds;
        let lat = |row: usize| north + (south - north) * row as f64 / self.rows as f64;
        (0..=self.rows).map(|row| mercator((lat(row), 0.0)).1).collect()
    }

    /// Its cells as a picture, a pixel wide each, its rows of pixels even on the map rather than in
    /// latitude. gpui blends a pixel that is clear with those beside it by their colors too, so it
    /// has a neighbor's.
    fn picture(&self, color_of: impl Fn(Option<f64>) -> Option<Hsla>) -> RgbaImage {
        let [_, top, _, bottom] = self.square();
        let tall = self.rows.max((self.rows * 4).min(4096));
        let shown = |row: usize, column: i64| {
            let column = usize::try_from(column).ok().filter(|column| *column < self.columns)?;
            color_of(self.get(row, column)).map(Rgba::from)
        };
        let row_at = |pixel: i64| {
            let down = (pixel as f64 + 0.5) / tall as f64;
            self.row_of(unmercator((0.0, top + (bottom - top) * down)).0)
        };
        RgbaImage::from_fn(self.columns as u32, tall as u32, |x, y| {
            let (x, y) = (i64::from(x), i64::from(y));
            let byte = |part: f32| (part * 255.0).round() as u8;
            let pixel = |color: Rgba, alpha: f32| Pixel([color.r, color.g, color.b, alpha].map(byte));
            let row = row_at(y);
            if let Some(color) = shown(row, x) {
                return pixel(color, color.a);
            }
            let (up, down) = (row_at((y - 1).max(0)), row_at((y + 1).min(tall as i64 - 1)));
            let beside = [
                (row, x - 1),
                (row, x + 1),
                (up, x),
                (down, x),
                (up, x - 1),
                (up, x + 1),
                (down, x - 1),
                (down, x + 1),
            ];
            let near = beside.into_iter().find_map(|(row, column)| shown(row, column));
            near.map_or(Pixel([0; 4]), |color| pixel(color, 0.0))
        })
    }
}

/// Values on a grid. Each cell has the color of its class, and a cell without a value is clear.
#[derive(Clone)]
pub struct GridLayer {
    grid: Rc<MapGrid>,
    scale: ColorScale,
    opacity: f32,
    visible: bool,
    smooth: bool,
}

impl GridLayer {
    pub fn new(grid: impl Into<Rc<MapGrid>>, scale: ColorScale) -> Self {
        Self {
            grid: grid.into(),
            scale,
            opacity: 0.85,
            visible: true,
            smooth: false,
        }
    }

    /// The opacity of the layer. The default is 0.85.
    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Blends each cell into the cells beside it, and does not draw squares. On a turned map and on
    /// a globe, the cells are always squares.
    pub fn smooth(mut self, smooth: bool) -> Self {
        self.smooth = smooth;
        self
    }

    /// The grid's picture, made again when what it shows changes.
    fn image(&self, colors: &[Hsla], window: &mut Window, cx: &mut App) -> Arc<RenderImage> {
        let held = window.use_keyed_state("grid", cx, |_, cx| {
            cx.on_release(|held: &mut Held, cx| held.let_go(cx)).detach();
            Held::default()
        });
        held.update(cx, |held, cx| {
            let same = |(grid, scale, of, _): &(Rc<MapGrid>, ColorScale, Vec<Hsla>, _)| {
                Rc::ptr_eq(grid, &self.grid) && scale.classes_as(&self.scale) && of == colors
            };
            if let Some((.., image)) = held.0.as_ref().filter(|held| same(held)) {
                return image.clone();
            }
            held.let_go(cx);
            let class = |value: Option<f64>| self.scale.class_of(&value.into()).map(|class| colors[class]);
            // blended past its edge too, where gpui would find another picture
            let image = Arc::new(render_image(edged(&self.grid.picture(class))));
            let kept = (self.grid.clone(), self.scale.clone(), colors.to_vec(), image.clone());
            held.0 = Some(kept);
            image
        })
    }
}

/// What the grid was last drawn from, and its picture.
#[derive(Default)]
struct Held(Option<(Rc<MapGrid>, ColorScale, Vec<Hsla>, Arc<RenderImage>)>);

impl Held {
    fn let_go(&mut self, cx: &mut App) {
        if let Some((.., image)) = self.0.take() {
            cx.drop_image(image, None);
        }
    }
}

/// The part of the grid in view, on one turn of the world.
struct Part {
    left: f64,
    rows: std::ops::Range<usize>,
    columns: std::ops::Range<usize>,
}

impl GridLayer {
    fn parts(&self, map: &Projection, lines: &[f64]) -> Vec<Part> {
        let [left, top, right, bottom] = map.world_box();
        let [west, _, east, _] = self.grid.square();
        let turns = if map.roundness() > 0.0 {
            let turn = ((left + right) / 2.0 - (west + east) / 2.0).round() as i64;
            turn..=turn
        } else {
            (left - east).ceil() as i64..=(right - west).floor() as i64
        };
        let cell = (east - west) / self.grid.columns as f64;
        let rows =
            lines[1..].partition_point(|at| *at < top)..lines[..self.grid.rows].partition_point(|at| *at < bottom);
        turns
            .map(|turn| {
                let left_at = west + turn as f64;
                let within = |at: f64| (at.max(0.0) as usize).min(self.grid.columns);
                let columns = if map.roundness() > 0.0 {
                    0..self.grid.columns
                } else {
                    within((left - left_at) / cell)..within(((right - left_at) / cell).ceil())
                };
                Part {
                    left: left_at,
                    rows: rows.clone(),
                    columns,
                }
            })
            .filter(|part| !part.rows.is_empty() && !part.columns.is_empty())
            .collect()
    }

    /// Hears each stretch of cells of one class in view: its class, its row, and from where to where.
    fn runs(&self, part: &Part, mut hear: impl FnMut(usize, usize, std::ops::Range<usize>)) {
        for row in part.rows.clone() {
            let class = |column: usize| self.scale.class_of(&self.grid.get(row, column).into());
            let mut from = part.columns.start;
            while from < part.columns.end {
                let of = class(from);
                let upto = (from + 1..part.columns.end).find(|column| class(*column) != of);
                let upto = upto.unwrap_or(part.columns.end);
                if let Some(of) = of {
                    hear(of, row, from..upto);
                }
                from = upto;
            }
        }
    }
}

type Laid = Vec<(Bounds<Pixels>, Hsla)>;

impl MapPart for GridLayer {
    fn draw(self: Box<Self>, frame: &mut MapFrame, window: &mut Window, cx: &mut App) -> Drawn {
        if !self.visible || self.opacity == 0.0 || !self.grid.is_there() {
            return Drawn::new();
        }
        let map = frame.map;
        let colors: Vec<_> = self
            .scale
            .class_colors()
            .iter()
            .map(|color| color.resolve(&frame.t).opacity(self.opacity))
            .collect();
        let lines = self.grid.lines();
        let parts = self.parts(&map, &lines);
        let [west, top, east, bottom] = self.grid.square();
        let cell = (east - west) / self.grid.columns as f64;

        if !is_plain(&map) {
            let mut rings: Vec<Vec<Vec<Point<Pixels>>>> = vec![Vec::new(); colors.len()];
            for part in &parts {
                self.runs(part, |class, row, columns| {
                    let (from, upto) = (
                        part.left + columns.start as f64 * cell,
                        part.left + columns.end as f64 * cell,
                    );
                    let (top, bottom) = (lines[row], lines[row + 1]);
                    let ring = map.world_ring(&[(from, top), (upto, top), (upto, bottom), (from, bottom)]);
                    rings[class].extend((!ring.is_empty()).then_some(ring));
                });
            }
            let filled = |rings: &Vec<Vec<Point<Pixels>>>| shape(rings.iter().map(Vec::as_slice), map.bounds);
            let shapes: Vec<(Sketch, Hsla)> = rings
                .iter()
                .zip(colors)
                .filter_map(|(rings, color)| Some((filled(rings)?, color)))
                .collect();
            return Drawn::new().ink(move |brush: &mut Brush| {
                for (shape, color) in shapes {
                    brush.sketch(shape, color);
                }
            });
        }

        let on_screen =
            |left: f64| Bounds::from_corners(map.world((left, top)), map.world((left + east - west, bottom)));
        let whole = on_screen(west).size;
        let small = |side: Pixels, count: usize| side < px(2.0) * count as f32;
        if self.smooth || small(whole.width, self.grid.columns) || small(whole.height, self.grid.rows) {
            let image = self.image(&colors, window, cx);
            let places: Vec<_> = parts.iter().map(|part| on_screen(part.left)).collect();
            return Drawn::new().ink(move |brush: &mut Brush| {
                let of = image.size(0).map(|side| side.0 as f32);
                for place in places {
                    // the picture has a pixel more on every side
                    let pixel = size(
                        place.size.width / (of.width - 2.0),
                        place.size.height / (of.height - 2.0),
                    );
                    let all = Bounds::new(
                        place.origin - point(pixel.width, pixel.height),
                        size(pixel.width * of.width, pixel.height * of.height),
                    );
                    brush.image(place.intersect(&map.bounds), all, image.clone());
                }
            });
        }

        // on whole device pixels, so no line shows between two cells
        let dense = window.scale_factor();
        let snap = |at: Pixels| px((at.as_f32() * dense).round() / dense);
        let downs: Vec<_> = lines.iter().map(|y| snap(map.world((west, *y)).y)).collect();
        let mut laid = Laid::new();
        for part in &parts {
            let along = |column: usize| snap(map.world((part.left + column as f64 * cell, top)).x);
            self.runs(part, |class, row, columns| {
                let from = point(along(columns.start), downs[row]);
                laid.push((
                    Bounds::from_corners(from, point(along(columns.end), downs[row + 1])),
                    colors[class],
                ));
            });
        }
        Drawn::new().ink(move |brush: &mut Brush| {
            for (cells, color) in laid {
                brush.fill(cells, 0.0, color);
            }
        })
    }

    fn bounds(&self) -> Option<MapBounds> {
        self.grid.is_there().then(|| self.grid.bounds())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// From the equator to 60 N in two rows.
    fn tall() -> MapGrid {
        MapGrid::new([0.0, 0.0, 10.0, 60.0], 1, 2, [1.0, 2.0])
    }

    #[test]
    fn each_row_lies_at_its_latitude() {
        // 30 N lies 58% of the way down in Mercator, not halfway
        let lines = tall().lines();
        let down = (lines[1] - lines[0]) / (lines[2] - lines[0]);
        assert!((down - 0.583).abs() < 0.001, "{down}");
        let shades = |value: Option<f64>| value.map(|value| if value == 1.0 { gpui::black() } else { gpui::white() });
        let picture = tall().picture(shades);
        assert_eq!(picture.dimensions(), (1, 8));
        let dark = picture.pixels().filter(|pixel| pixel.0[0] == 0).count();
        assert_eq!(dark, 5, "58% of eight");
    }

    #[test]
    fn a_position_has_the_value_of_its_cell() {
        assert_eq!(tall().value_at((32.0, 5.0)), Some(1.0));
        assert_eq!(tall().value_at((28.0, 5.0)), Some(2.0));
        assert_eq!(tall().value_at((28.0, 10.0)), None, "the next cell's edge");
        assert_eq!(tall().value_at((61.0, 5.0)), None);
        let fiji = MapGrid::new([175.0, -20.0, -175.0, -10.0], 2, 1, [1.0, 2.0]);
        assert_eq!(fiji.value_at((-15.0, 178.0)), Some(1.0));
        assert_eq!(fiji.value_at((-15.0, -178.0)), Some(2.0), "past the date line");
        let short = MapGrid::new([0.0, 0.0, 2.0, 1.0], 2, 1, [Some(1.0)]);
        assert_eq!(short.value_at((0.5, 1.5)), None);
    }

    #[test]
    fn a_clear_cell_takes_a_neighbors_color() {
        let grid = MapGrid::new([0.0, 0.0, 2.0, 1.0], 2, 1, [Some(1.0), None]);
        let picture = grid.picture(|value| value.map(|_| gpui::white()));
        assert_eq!(picture.get_pixel(0, 0).0, [255; 4]);
        assert_eq!(picture.get_pixel(1, 0).0, [255, 255, 255, 0]);
    }

    #[test]
    fn a_grid_of_nothing_is_not_there() {
        assert!(!MapGrid::new([0.0, 0.0, 1.0, 1.0], 0, 4, [None::<f64>; 0]).is_there());
        assert!(!MapGrid::new([0.0, 1.0, 1.0, 1.0], 1, 1, [1.0]).is_there());
        assert!(!MapGrid::new([0.0, 0.0, f64::NAN, 1.0], 1, 1, [1.0]).is_there());
    }
}
