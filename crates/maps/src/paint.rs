//! The drawing tools of the map layers: lines and shapes cut to the view, soft circles, and small
//! text tags.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Bounds, BoxShadow, Corners, FontFeatures, Hsla, LineCap, LineJoin, Path, PathBuilder, PathStyle, Pixels,
    Point, RenderImage, ScaledPixels, ShapedLine, SharedString, Size, StrokeOptions, TextAlign, TransformationMatrix,
    Window, fill, point, px, radians, size,
};
use sokkel_gpui::{Paint, TextSpec, Tokens, TrackKind, one_line};

/// How far past the view a shape is cut, so its cut edge never shows.
const PAST: f32 = 64.0;

/// Lines or a shape ready to be painted, with what they were made of: gpui does not say what is in a
/// path, and a picture of the map is written from it.
#[derive(Clone)]
pub(crate) struct Sketch {
    path: Path,
    pub lines: Rc<[Vec<Point<Pixels>>]>,
    /// How they are stroked; a filled shape without.
    pub stroke: Option<Stroke>,
}

/// One thing painted on the map, as a picture of it is made from.
pub(crate) enum Mark {
    Sketch(Sketch, Hsla),
    /// A circle filled, or stroked where it has a width.
    Circle(Point<Pixels>, f32, Option<f32>, Hsla),
    /// A circle and how far its edge is blurred.
    Halo(Point<Pixels>, f32, f32, Hsla),
    Box(Bounds<Pixels>, f32, Hsla),
    /// The part of a picture that shows, and where the whole of it would lie.
    Image(Bounds<Pixels>, Bounds<Pixels>, Arc<RenderImage>),
}

/// What the ground and the layers paint with: the window, and a list of it all while a picture of the
/// map is wanted.
pub(crate) struct Brush<'a> {
    pub window: &'a mut Window,
    pub cx: &'a mut App,
    pub kept: Option<Vec<Mark>>,
    symbols: HashMap<(TrackKind, i32), Symbol>,
}

/// The room around a symbol's 48 square in its sprites, for its halo.
const SPRITE_PAST: f32 = 6.0;

/// A track's symbol and the halo under it as sprites of one size, each by its name in gpui's atlas:
/// a path would be cut into triangles again for every track of every frame.
#[derive(Clone)]
struct Symbol {
    halo: (SharedString, Rc<str>),
    face: (SharedString, Rc<str>),
}

impl Symbol {
    /// For a symbol `side` device pixels wide with a halo `width` of them out from it.
    fn new(kind: TrackKind, side: i32, width: f32) -> Self {
        let edge = width * 2.0 * 48.0 / side as f32;
        let outline = kind.outline();
        let svg = |halo: bool| {
            let drawn = if outline.is_empty() {
                // a ring 5 wide round a dot
                let out = if halo { edge } else { 0.0 };
                format!(
                    r#"<circle cx="24" cy="24" r="14" fill="none" stroke="black" stroke-width="{}"/><circle cx="24" cy="24" r="{}"/>"#,
                    5.0 + out,
                    4.5 + out / 2.0
                )
            } else {
                let points: Vec<_> = outline.iter().map(|[x, y]| format!("{x},{y}")).collect();
                let stroke = match halo {
                    true => format!(r#" stroke="black" stroke-linejoin="round" stroke-width="{edge}""#),
                    false => String::new(),
                };
                format!(r#"<polygon points="{}"{stroke}/>"#, points.join(" "))
            };
            let (from, whole) = (-SPRITE_PAST, 48.0 + SPRITE_PAST * 2.0);
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{from} {from} {whole} {whole}">{drawn}</svg>"#
            );
            let part = if halo { format!("halo-{width}") } else { "face".into() };
            (format!("sokkel-map/{kind:?}-{side}-{part}.svg").into(), svg.into())
        };
        Self {
            halo: svg(true),
            face: svg(false),
        }
    }
}

impl<'a> Brush<'a> {
    pub fn new(window: &'a mut Window, cx: &'a mut App) -> Self {
        Self {
            window,
            cx,
            kept: None,
            symbols: HashMap::new(),
        }
    }

    fn keep(&mut self, mark: impl FnOnce() -> Mark) {
        if let Some(kept) = &mut self.kept {
            kept.push(mark());
        }
    }

    pub fn sketch(&mut self, sketch: Sketch, color: Hsla) {
        self.keep(|| Mark::Sketch(sketch.clone(), color));
        self.window.paint_path(sketch.path, color);
    }

    /// A track's symbol inside its halo.
    pub fn glyph(
        &mut self,
        kind: TrackKind,
        at: Point<Pixels>,
        side: f32,
        heading: f32,
        halo: (f32, Hsla),
        color: Hsla,
    ) {
        let (width, edge) = halo;
        self.sprites(kind, at, side, heading, halo, color);
        let Some(kept) = &mut self.kept else {
            return;
        };
        let unit = side / 48.0;
        let outline = kind.outline();
        if outline.is_empty() {
            // a ring 5 wide round a dot
            kept.extend([
                Mark::Circle(at, unit * 14.0, Some(unit * 5.0 + width * 2.0), edge),
                Mark::Circle(at, unit * 4.5 + width, None, edge),
                Mark::Circle(at, unit * 14.0, Some(unit * 5.0), color),
                Mark::Circle(at, unit * 4.5, None, color),
            ]);
            return;
        }
        let (sin, cos) = heading.to_radians().sin_cos();
        let ring: Vec<_> = outline
            .iter()
            .map(|[x, y]| ((x - 24.0) * unit, (y - 24.0) * unit))
            .map(|(x, y)| at + point(px(x * cos - y * sin), px(x * sin + y * cos)))
            .collect();
        let view = around(at, side);
        let halo = lines([closed(&ring).as_slice()], Stroke::new(width * 2.0).round(), view);
        kept.extend(halo.map(|halo| Mark::Sketch(halo, edge)));
        kept.extend(shape([ring.as_slice()], view).map(|shape| Mark::Sketch(shape, color)));
    }

    fn sprites(
        &mut self,
        kind: TrackKind,
        at: Point<Pixels>,
        side: f32,
        heading: f32,
        (width, edge): (f32, Hsla),
        color: Hsla,
    ) {
        let dense = self.window.scale_factor();
        // a whole number of pixels, so a zoom draws few sprites anew; the transform takes the rest
        let whole = (side * dense).ceil().max(1.0) as i32;
        let symbol = self
            .symbols
            .entry((kind, whole))
            .or_insert_with(|| Symbol::new(kind, whole, width * dense))
            .clone();
        let reach = (whole as f32 * (1.0 + SPRITE_PAST / 24.0)).ceil();
        // gpui puts a sprite on whole pixels
        let corner = at.map(|along| (along.as_f32() * dense - reach / 2.0).round());
        let middle = corner.map(|along| ScaledPixels::from(along + reach / 2.0));
        let share = side * dense / whole as f32;
        let turned = if kind.outline().is_empty() { 0.0 } else { heading };
        let turn = TransformationMatrix::unit()
            .translate(at.scale(dense))
            .rotate(radians(turned.to_radians()))
            .scale(size(share, share))
            .translate(middle.map(|along| -along));
        let bounds = Bounds::new(
            corner.map(|along| px(along / dense)),
            size(px(reach / dense), px(reach / dense)),
        );
        for ((name, svg), color) in [(symbol.halo, edge), (symbol.face, color)] {
            let drawn = self
                .window
                .paint_svg(bounds, name, Some(svg.as_bytes()), turn, color, self.cx);
            drawn.ok();
        }
    }

    pub fn fill(&mut self, bounds: Bounds<Pixels>, radius: f32, color: Hsla) {
        self.keep(|| Mark::Box(bounds, radius, color));
        self.window.paint_quad(fill(bounds, color).corner_radii(px(radius)));
    }

    pub fn image(&mut self, part: Bounds<Pixels>, whole: Bounds<Pixels>, image: Arc<RenderImage>) {
        self.keep(|| Mark::Image(part, whole, image.clone()));
        self.window
            .paint_image(part, whole, Corners::default(), image, 0, false)
            .ok();
    }
}

/// A circle's box.
pub(crate) fn around(center: Point<Pixels>, radius: f32) -> Bounds<Pixels> {
    let radius = px(radius);
    Bounds::from_corners(center - point(radius, radius), center + point(radius, radius))
}

pub(crate) fn disc(center: Point<Pixels>, radius: f32, color: Hsla, brush: &mut Brush) {
    brush.keep(|| Mark::Circle(center, radius, None, color));
    brush
        .window
        .paint_quad(fill(around(center, radius), color).corner_radii(px(radius)));
}

/// A circle's line, its middle at `radius`.
pub(crate) fn circle(center: Point<Pixels>, radius: f32, width: f32, color: Hsla, brush: &mut Brush) {
    brush.keep(|| Mark::Circle(center, radius, Some(width), color));
    let outer = radius + width / 2.0;
    brush.window.paint_quad(
        fill(around(center, outer), gpui::transparent_black())
            .corner_radii(px(outer))
            .border_widths(px(width))
            .border_color(color),
    );
}

/// A soft disc: full in the middle, gone at `radius`.
pub(crate) fn glow(center: Point<Pixels>, radius: f32, color: Hsla, brush: &mut Brush) {
    halo(center, radius * 0.45, radius * 0.28, color, brush);
}

/// A disc whose edge is blurred.
pub(crate) fn halo(center: Point<Pixels>, core: f32, blur: f32, color: Hsla, brush: &mut Brush) {
    brush.keep(|| Mark::Halo(center, core, blur, color));
    let shadow = BoxShadow {
        blur_radius: px(blur),
        ..BoxShadow::new(px(0.0), px(0.0), color)
    };
    brush
        .window
        .paint_drop_shadows(around(center, core), Corners::all(px(core)), &[shadow]);
}

/// The part of a ring inside a box, by the four edges in turn.
pub(crate) fn cut_ring(ring: &[Point<Pixels>], to: Bounds<Pixels>) -> Vec<Point<Pixels>> {
    type P = Point<Pixels>;
    let between = |a: P, b: P, share: f32| a + (b - a) * share;
    let sides: [(&dyn Fn(P) -> bool, &dyn Fn(P, P) -> P); 4] = [
        (&|p| p.x >= to.left(), &|a, b| {
            between(a, b, (to.left() - a.x) / (b.x - a.x))
        }),
        (&|p| p.x <= to.right(), &|a, b| {
            between(a, b, (to.right() - a.x) / (b.x - a.x))
        }),
        (&|p| p.y >= to.top(), &|a, b| {
            between(a, b, (to.top() - a.y) / (b.y - a.y))
        }),
        (&|p| p.y <= to.bottom(), &|a, b| {
            between(a, b, (to.bottom() - a.y) / (b.y - a.y))
        }),
    ];
    let mut ring = ring.to_vec();
    for (inside, cross) in sides {
        let mut kept = Vec::with_capacity(ring.len());
        for (i, &here) in ring.iter().enumerate() {
            let before = ring[(i + ring.len() - 1) % ring.len()];
            if inside(here) != inside(before) {
                kept.push(cross(before, here));
            }
            if inside(here) {
                kept.push(here);
            }
        }
        ring = kept;
    }
    ring
}

/// The parts of a line inside a box.
pub(crate) fn cut_line(line: &[Point<Pixels>], to: Bounds<Pixels>) -> Vec<Vec<Point<Pixels>>> {
    let mut parts: Vec<Vec<Point<Pixels>>> = Vec::new();
    for pair in line.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let (mut from, mut upto) = (0.0f32, 1.0f32);
        let mut out = false;
        for (step, room) in [
            (-dx, a.x - to.left()),
            (dx, to.right() - a.x),
            (-dy, a.y - to.top()),
            (dy, to.bottom() - a.y),
        ] {
            if step == px(0.0) {
                out |= room < px(0.0);
            } else if step < px(0.0) {
                from = from.max(room / step);
            } else {
                upto = upto.min(room / step);
            }
        }
        if out || from > upto {
            continue;
        }
        // an uncut end is the point itself, so that the parts of one line join
        let start = if from > 0.0 { a + point(dx, dy) * from } else { a };
        let end = if upto < 1.0 { a + point(dx, dy) * upto } else { b };
        match parts.last_mut() {
            Some(part) if from == 0.0 && part.last() == Some(&a) => part.push(end),
            _ => parts.push(vec![start, end]),
        }
    }
    parts
}

/// Rings, holes among them, as one shape cut to the view.
pub(crate) fn shape<'a>(rings: impl IntoIterator<Item = &'a [Point<Pixels>]>, view: Bounds<Pixels>) -> Option<Sketch> {
    let room = view.dilate(px(PAST));
    let mut path = PathBuilder::fill();
    let mut kept = Vec::new();
    for ring in rings {
        let ring = cut_ring(ring, room);
        if ring.len() > 2 {
            path.add_polygon(&ring, true);
            kept.push(ring);
        }
    }
    if kept.is_empty() {
        return None;
    }
    Some(Sketch {
        path: path.build().ok()?,
        lines: kept.into(),
        stroke: None,
    })
}

/// How a line is drawn.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stroke {
    pub width: f32,
    /// Dash and gap, in times the width; whole without.
    pub dash: Option<[f32; 2]>,
    pub round: bool,
}

impl Stroke {
    pub fn new(width: f32) -> Self {
        Self {
            width,
            dash: None,
            round: false,
        }
    }

    pub fn dash(mut self, dash: impl Into<Option<[f32; 2]>>) -> Self {
        self.dash = dash.into();
        self
    }

    pub fn round(mut self) -> Self {
        self.round = true;
        self
    }
}

/// Lines as one stroke cut to the view.
pub(crate) fn lines<'a>(
    lines: impl IntoIterator<Item = &'a [Point<Pixels>]>,
    stroke: Stroke,
    view: Bounds<Pixels>,
) -> Option<Sketch> {
    let room = view.dilate(px(PAST));
    let mut options = StrokeOptions {
        line_width: stroke.width,
        line_join: LineJoin::Round,
        ..StrokeOptions::default()
    };
    if stroke.round {
        options.line_cap = LineCap::Round;
    }
    let mut path = PathBuilder::fill().with_style(PathStyle::Stroke(options));
    if let Some(dash) = stroke.dash {
        path = path.dash_array(&dash.map(|part| px(part * stroke.width)));
    }
    let mut kept = Vec::new();
    for line in lines {
        for part in cut_line(line, room) {
            match part.as_slice() {
                // a ring joins at its first point as at any other
                [first, middle @ .., last] if first == last && middle.len() > 1 => {
                    path.add_polygon(&part[..part.len() - 1], true)
                }
                _ => path.add_polygon(&part, false),
            }
            kept.push(part);
        }
    }
    if kept.is_empty() {
        return None;
    }
    Some(Sketch {
        path: path.build().ok()?,
        lines: kept.into(),
        stroke: Some(stroke),
    })
}

/// A ring with its first point said again at its end.
pub(crate) fn closed(ring: &[Point<Pixels>]) -> Vec<Point<Pixels>> {
    let mut ring = ring.to_vec();
    ring.extend(ring.first().copied());
    ring
}

/// How far along a line each of its points stands.
pub(crate) fn lengths(line: &[Point<Pixels>]) -> Vec<f32> {
    let mut along = vec![0.0];
    for pair in line.windows(2) {
        along.push(along[along.len() - 1] + (pair[1] - pair[0]).magnitude() as f32);
    }
    along
}

/// The part of a line between two distances along it.
pub(crate) fn stretch(line: &[Point<Pixels>], along: &[f32], from: f32, upto: f32) -> Vec<Point<Pixels>> {
    let mut part = Vec::new();
    for (pair, reach) in line.windows(2).zip(along.windows(2)) {
        let (start, end) = (reach[0].max(from), reach[1].min(upto));
        if end <= start {
            continue;
        }
        let at = |length: f32| pair[0] + (pair[1] - pair[0]) * ((length - reach[0]) / (reach[1] - reach[0]));
        if part.is_empty() {
            part.push(at(start));
        }
        part.push(at(end));
    }
    part
}

/// The opacity to lay over `under` for both together to come to `both`.
pub(crate) fn over(under: f32, both: f32) -> f32 {
    if under >= 1.0 {
        return 0.0;
    }
    (1.0 - (1.0 - both) / (1.0 - under)).clamp(0.0, 1.0)
}

/// A line that fades from its head backward: `lit` is its color and opacity at a share of the way
/// back from the head, between two distances along it. Drawn as stretches on each other, all from
/// the head: stretches side by side would show their seams.
pub(crate) fn fading(
    line: &[Point<Pixels>],
    along: &[f32],
    (tail, head): (f32, f32),
    (width, steps): (f32, usize),
    lit: impl Fn(f32) -> Hsla,
    view: Bounds<Pixels>,
    brush: &mut Brush,
) {
    let mut under = 0.0;
    let end = along[along.len() - 1];
    for step in (0..steps).rev() {
        let back = (step as f32 + 0.5) / steps as f32;
        let color = lit(back);
        let from = head - (head - tail) * (step + 1) as f32 / steps as f32;
        let part = stretch(line, along, from.max(0.0), head.min(end));
        let alpha = over(under, color.a);
        under = color.a.max(under);
        if alpha <= 0.0 || part.len() < 2 {
            continue;
        }
        if let Some(path) = lines([part.as_slice()], Stroke::new(width).round(), view) {
            brush.sketch(path, Hsla { a: alpha, ..color });
        }
    }
}

/// How far a point stands from a line.
pub(crate) fn distance_to(line: &[Point<Pixels>], at: Point<Pixels>) -> f32 {
    let nearest = line.windows(2).map(|pair| {
        let (along, off) = (pair[1] - pair[0], at - pair[0]);
        let (ax, ay) = (along.x.as_f32(), along.y.as_f32());
        let length = ax * ax + ay * ay;
        let share = if length > 0.0 {
            ((off.x.as_f32() * ax + off.y.as_f32() * ay) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (off.x.as_f32() - ax * share).hypot(off.y.as_f32() - ay * share)
    });
    nearest.fold(f32::INFINITY, f32::min)
}

/// Whether rings hold a point; a hole does not.
pub(crate) fn holds(rings: &[Vec<Point<Pixels>>], at: Point<Pixels>) -> bool {
    let mut inside = false;
    for ring in rings {
        for (i, &a) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()];
            if (a.y > at.y) != (b.y > at.y) && at.x < a.x + (b.x - a.x) * ((at.y - a.y) / (b.y - a.y)) {
                inside = !inside;
            }
        }
    }
    inside
}

/// A line of text on a small ground, as names and measures stand on a map.
#[derive(Clone)]
pub(crate) struct Tag {
    line: ShapedLine,
    line_height: f32,
    look: Paint,
    pad: (f32, f32),
    radius: Pixels,
    shadow: Vec<BoxShadow>,
}

impl Tag {
    /// In the ink, on the ground and inside the ring of `look`, on one line.
    pub fn new(text: impl Into<SharedString>, spec: TextSpec, look: Paint, t: &Tokens, window: &Window) -> Self {
        let text = one_line(&text.into());
        let mut style = window.text_style();
        style.font_family = t.sans(spec.weight);
        style.font_features = FontFeatures(Arc::new(vec![("tnum".into(), 1)]));
        style.color = look.ink.unwrap_or(style.color);
        let runs = [style.to_run(text.len())];
        Self {
            line: window.text_system().shape_line(text, px(spec.size), &runs, None),
            line_height: spec.line_height,
            look,
            pad: (4.0, 0.0),
            radius: t.radius("mini"),
            shadow: Vec::new(),
        }
    }

    pub fn pad(mut self, x: f32, y: f32) -> Self {
        self.pad = (x, y);
        self
    }

    pub fn radius(mut self, radius: Pixels) -> Self {
        self.radius = radius;
        self
    }

    /// Standing over the map as a surface does.
    pub fn raised(mut self, t: &Tokens) -> Self {
        self.shadow = t.elevation("surface");
        self
    }

    pub fn size(&self) -> Size<Pixels> {
        size(
            self.line.width + px(self.pad.0 * 2.0),
            px(self.line_height + self.pad.1 * 2.0),
        )
    }

    /// Its box with its middle here.
    pub fn centered(&self, at: Point<Pixels>) -> Bounds<Pixels> {
        let size = self.size();
        Bounds::new(at - point(size.width / 2.0, size.height / 2.0), size)
    }

    pub fn paint(&self, place: Bounds<Pixels>, opacity: f32, window: &mut Window, cx: &mut App) {
        let faded = |color: Hsla| color.opacity(opacity);
        let corners = Corners::all(self.radius);
        if !self.shadow.is_empty() {
            window.paint_drop_shadows(place, corners, &self.shadow);
        }
        if let Some((color, width)) = self.look.ring {
            window.paint_quad(fill(place.dilate(width), faded(color)).corner_radii(self.radius + width));
        }
        if let Some(ground) = self.look.ground {
            window.paint_quad(fill(place, faded(ground)).corner_radii(corners));
        }
        let at = place.origin + point(px(self.pad.0), px(self.pad.1));
        self.line
            .paint(at, px(self.line_height), TextAlign::Left, None, window, cx)
            .ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32) -> Point<Pixels> {
        point(px(x), px(y))
    }

    #[test]
    fn a_shape_is_cut_at_the_edges_of_the_view() {
        let view = Bounds::from_corners(at(0.0, 0.0), at(10.0, 10.0));
        let ring = [at(-5.0, 5.0), at(5.0, 5.0), at(5.0, 20.0), at(-5.0, 20.0)];
        let mut cut = cut_ring(&ring, view);
        cut.sort_by(|a, b| (a.x, a.y).partial_cmp(&(b.x, b.y)).unwrap());
        assert_eq!(cut, [at(0.0, 5.0), at(0.0, 10.0), at(5.0, 5.0), at(5.0, 10.0)]);
        assert!(cut_ring(&[at(20.0, 0.0), at(30.0, 0.0), at(30.0, 5.0)], view).is_empty());
    }

    #[test]
    fn a_line_keeps_the_parts_that_show() {
        let view = Bounds::from_corners(at(0.0, 0.0), at(10.0, 10.0));
        let line = [at(-5.0, 5.0), at(5.0, 5.0), at(5.0, 20.0), at(8.0, 20.0), at(8.0, 5.0)];
        let parts = cut_line(&line, view);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0], [at(0.0, 5.0), at(5.0, 5.0), at(5.0, 10.0)]);
        assert_eq!(parts[1], [at(8.0, 10.0), at(8.0, 5.0)]);
    }

    #[test]
    fn a_stretch_of_a_line_begins_and_ends_between_its_points() {
        let line = [at(0.0, 0.0), at(10.0, 0.0), at(10.0, 10.0)];
        let along = lengths(&line);
        assert_eq!(along, [0.0, 10.0, 20.0]);
        assert_eq!(
            stretch(&line, &along, 5.0, 14.0),
            [at(5.0, 0.0), at(10.0, 0.0), at(10.0, 4.0)]
        );
        assert!(stretch(&line, &along, 25.0, 30.0).is_empty());
    }

    #[test]
    fn a_layer_over_another_comes_to_both() {
        let alpha = over(0.2, 0.5);
        assert!((1.0 - (1.0 - 0.2) * (1.0 - alpha) - 0.5).abs() < 1e-6);
        assert_eq!(over(0.5, 0.2), 0.0);
    }

    #[test]
    fn the_pointer_finds_a_line_by_its_distance() {
        let line = [at(0.0, 0.0), at(100.0, 0.0)];
        assert_eq!(distance_to(&line, at(50.0, 3.0)), 3.0);
        assert_eq!(distance_to(&line, at(-4.0, 3.0)), 5.0);
    }

    #[test]
    fn a_hole_is_not_held() {
        let square = |from: f32, upto: f32| vec![at(from, from), at(upto, from), at(upto, upto), at(from, upto)];
        let rings = [square(0.0, 10.0), square(3.0, 7.0)];
        assert!(holds(&rings, at(1.0, 1.0)));
        assert!(!holds(&rings, at(5.0, 5.0)));
    }
}
