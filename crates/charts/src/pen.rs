//! The drawing tools of a chart: plain `f32` geometry, and a [`Painter`]. The painter records the
//! marks during the layout of the chart, and paints them when its element is painted. The marks are
//! known before the paint, so the tooltip and the keyboard stops of the chart come from the same
//! pass.

use std::cell::RefCell;
use std::ops::{Add, Sub};
use std::rc::Rc;

use gpui::{
    App, BorderStyle, Bounds, ContentMask, Corners, Edges, FontFeatures, Hsla, PathBuilder, Pixels, Rgba, SharedString,
    TextAlign, TextRun, TransformationMatrix, Window, WindowTextSystem, font, linear_color_stop, linear_gradient,
    point, px, size,
};
use sokkel_gpui::{TextRole, Tokens, Weight, one_line};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pos2 {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Vec2 {
    pub x: f32,
    pub y: f32,
}

pub(crate) const fn pos2(x: f32, y: f32) -> Pos2 {
    Pos2 { x, y }
}

pub(crate) const fn vec2(x: f32, y: f32) -> Vec2 {
    Vec2 { x, y }
}

impl Pos2 {
    pub fn distance(self, to: Pos2) -> f32 {
        (self.x - to.x).hypot(self.y - to.y)
    }

    fn point(self) -> gpui::Point<Pixels> {
        point(px(self.x), px(self.y))
    }
}

impl From<gpui::Point<Pixels>> for Pos2 {
    fn from(at: gpui::Point<Pixels>) -> Self {
        pos2(at.x.into(), at.y.into())
    }
}

impl From<Pos2> for gpui::Point<Pixels> {
    fn from(at: Pos2) -> Self {
        at.point()
    }
}

impl Add<Vec2> for Pos2 {
    type Output = Pos2;
    fn add(self, by: Vec2) -> Pos2 {
        pos2(self.x + by.x, self.y + by.y)
    }
}

impl Sub<Vec2> for Pos2 {
    type Output = Pos2;
    fn sub(self, by: Vec2) -> Pos2 {
        pos2(self.x - by.x, self.y - by.y)
    }
}

impl std::ops::Mul<f32> for Vec2 {
    type Output = Vec2;
    fn mul(self, by: f32) -> Vec2 {
        vec2(self.x * by, self.y * by)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Rect {
    pub min: Pos2,
    pub max: Pos2,
}

impl Rect {
    pub fn from_min_max(min: Pos2, max: Pos2) -> Self {
        Self { min, max }
    }

    pub fn from_min_size(min: Pos2, size: Vec2) -> Self {
        Self { min, max: min + size }
    }

    pub fn from_center_size(center: Pos2, size: Vec2) -> Self {
        Self::from_min_size(center - vec2(size.x / 2.0, size.y / 2.0), size)
    }

    pub fn left(&self) -> f32 {
        self.min.x
    }

    pub fn right(&self) -> f32 {
        self.max.x
    }

    pub fn top(&self) -> f32 {
        self.min.y
    }

    pub fn bottom(&self) -> f32 {
        self.max.y
    }

    pub fn width(&self) -> f32 {
        self.max.x - self.min.x
    }

    pub fn height(&self) -> f32 {
        self.max.y - self.min.y
    }

    pub fn center(&self) -> Pos2 {
        pos2((self.min.x + self.max.x) / 2.0, (self.min.y + self.max.y) / 2.0)
    }

    /// Its left and right, as a line across it runs.
    pub fn x_range(&self) -> (f32, f32) {
        (self.min.x, self.max.x)
    }

    pub fn y_range(&self) -> (f32, f32) {
        (self.min.y, self.max.y)
    }

    pub fn expand2(&self, by: Vec2) -> Self {
        Self {
            min: self.min - by,
            max: self.max + by,
        }
    }

    pub fn expand(&self, by: f32) -> Self {
        self.expand2(vec2(by, by))
    }

    pub fn shrink2(&self, by: Vec2) -> Self {
        self.expand2(vec2(-by.x, -by.y))
    }

    pub fn shrink(&self, by: f32) -> Self {
        self.expand(-by)
    }

    pub fn contains(&self, at: Pos2) -> bool {
        at.x >= self.min.x && at.x <= self.max.x && at.y >= self.min.y && at.y <= self.max.y
    }

    pub fn intersects(&self, other: Rect) -> bool {
        self.min.x < other.max.x && other.min.x < self.max.x && self.min.y < other.max.y && other.min.y < self.max.y
    }

    pub fn intersect(&self, other: Rect) -> Self {
        Self {
            min: pos2(self.min.x.max(other.min.x), self.min.y.max(other.min.y)),
            max: pos2(self.max.x.min(other.max.x), self.max.y.min(other.max.y)),
        }
    }

    pub fn union(&self, other: Rect) -> Self {
        Self {
            min: pos2(self.min.x.min(other.min.x), self.min.y.min(other.min.y)),
            max: pos2(self.max.x.max(other.max.x), self.max.y.max(other.max.y)),
        }
    }

    pub fn bounds(&self) -> Bounds<Pixels> {
        Bounds::new(
            self.min.point(),
            size(px(self.width().max(0.0)), px(self.height().max(0.0))),
        )
    }
}

impl From<Bounds<Pixels>> for Rect {
    fn from(at: Bounds<Pixels>) -> Self {
        Self::from_min_size(at.origin.into(), vec2(at.size.width.into(), at.size.height.into()))
    }
}

/// The corners of a mark, clockwise from the top left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Corner(pub [f32; 4]);

impl Corner {
    pub const ZERO: Corner = Corner([0.0; 4]);

    pub fn same(radius: f32) -> Self {
        Self([radius; 4])
    }

    /// The top ones alone, as a bar standing up from its base is rounded.
    pub fn top(self) -> Self {
        Self([self.0[0], self.0[1], 0.0, 0.0])
    }

    pub fn right(self) -> Self {
        Self([0.0, self.0[1], self.0[2], 0.0])
    }

    pub fn bottom(self) -> Self {
        Self([0.0, 0.0, self.0[2], self.0[3]])
    }

    pub fn left(self) -> Self {
        Self([self.0[0], 0.0, 0.0, self.0[3]])
    }

    fn corners(self) -> Corners<Pixels> {
        let [top_left, top_right, bottom_right, bottom_left] = self.0.map(px);
        Corners {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        }
    }
}

impl From<f32> for Corner {
    fn from(radius: f32) -> Self {
        Self::same(radius)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stroke {
    pub width: f32,
    pub color: Hsla,
}

impl Stroke {
    pub fn new(width: f32, color: Hsla) -> Self {
        Self { width, color }
    }

    pub fn none() -> Self {
        Self::new(0.0, gpui::transparent_black())
    }
}

/// Where a text stands against the point it is placed at: 0 starts there, 0.5 is centered on it
/// and 1 ends there, across and down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Anchor(pub f32, pub f32);

#[allow(non_upper_case_globals)]
impl Anchor {
    pub const LeftTop: Self = Self(0.0, 0.0);
    pub const CenterTop: Self = Self(0.5, 0.0);
    pub const RightTop: Self = Self(1.0, 0.0);
    pub const LeftCenter: Self = Self(0.0, 0.5);
    pub const Center: Self = Self(0.5, 0.5);
    pub const RightCenter: Self = Self(1.0, 0.5);
    pub const LeftBottom: Self = Self(0.0, 1.0);
    pub const CenterBottom: Self = Self(0.5, 1.0);
    pub const RightBottom: Self = Self(1.0, 1.0);

    /// Where a box of `size` stands against `at`.
    pub fn place(self, at: Pos2, size: Vec2) -> Rect {
        Rect::from_min_size(at - vec2(size.x * self.0, size.y * self.1), size)
    }
}

/// A family at a size, with figures all as wide as each other or not.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Face {
    pub family: SharedString,
    pub size: f32,
    pub tabular: bool,
}

impl Face {
    pub fn sans(t: &Tokens, size: f32, weight: f32) -> Self {
        Self {
            family: t.sans(weight),
            size,
            tabular: false,
        }
    }

    /// The code face, as large as words of `size` in the reading face look.
    pub fn mono(t: &Tokens, size: f32, weight: f32) -> Self {
        Self {
            family: t.mono(weight),
            size: size * t.mono_scale(size),
            tabular: true,
        }
    }

    pub fn role(t: &Tokens, role: TextRole) -> Self {
        let spec = t.role(role);
        Self::sans(t, spec.size, spec.weight)
    }

    /// A chart's own size of text by its token, such as `chart-text-size`.
    pub fn chart(t: &Tokens, size: &str) -> Self {
        Self::sans(t, len(t, size), t.weight(Weight::Regular))
    }

    pub fn semibold(t: &Tokens, size: f32) -> Self {
        Self::sans(t, size, t.weight(Weight::Semibold))
    }

    fn run(&self, len: usize, color: Hsla) -> TextRun {
        let mut face = font(self.family.clone());
        if self.tabular {
            face.features = FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]));
        }
        TextRun {
            len,
            font: face,
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        }
    }

    /// The faces' ascent and descent together.
    fn line(&self) -> f32 {
        1.3 * self.size
    }
}

/// A length token as a plain number.
pub(crate) fn len(t: &Tokens, key: &str) -> f32 {
    t.length(key).into()
}

/// A line of text with its size known, to be placed with [`Painter::galley`].
#[derive(Clone, Debug)]
pub(crate) struct Galley {
    text: SharedString,
    face: Face,
    width: f32,
}

impl Galley {
    pub fn size(&self) -> Vec2 {
        vec2(self.width, self.face.line())
    }
}

#[derive(Clone, Debug)]
enum Mark {
    Quad {
        rect: Rect,
        corner: Corner,
        fill: Ground,
        edge: Stroke,
    },
    Line {
        points: Vec<Pos2>,
        closed: bool,
        stroke: Stroke,
        dash: Option<(f32, f32)>,
    },
    Fill {
        points: Vec<Pos2>,
        fill: Ground,
    },
    Text {
        at: Pos2,
        galley: Galley,
        color: Hsla,
    },
    /// A line of text turned about its own center.
    Turned {
        center: Pos2,
        galley: Galley,
        color: Hsla,
        degrees: f32,
    },
}

impl Mark {
    fn has_place(&self) -> bool {
        let finite = |at: &Pos2| at.x.is_finite() && at.y.is_finite();
        match self {
            Self::Quad { rect, .. } => finite(&rect.min) && finite(&rect.max),
            Self::Line { points, .. } | Self::Fill { points, .. } => points.iter().all(finite),
            Self::Text { at, .. } | Self::Turned { center: at, .. } => finite(at),
        }
    }
}

/// A list of marks, each with the box it is cut to; a clone writes to the same list.
#[derive(Clone)]
pub(crate) struct Painter {
    marks: Rc<RefCell<Vec<(Option<Rect>, Mark)>>>,
    text: Rc<WindowTextSystem>,
    clip: Option<Rect>,
    /// How many pixels of the screen one of ours has.
    pub scale: f32,
}

impl Painter {
    pub fn new(window: &Window) -> Self {
        Self {
            marks: Rc::default(),
            text: window.text_system().clone(),
            clip: None,
            scale: window.scale_factor(),
        }
    }

    pub fn with_clip_rect(&self, clip: Rect) -> Self {
        Self {
            clip: Some(clip),
            ..self.clone()
        }
    }

    /// A mark with no place, as figures too far apart to count between can give, is left out:
    /// gpui's paths panic on it.
    fn add(&self, mark: Mark) {
        if !mark.has_place() {
            return;
        }
        self.marks.borrow_mut().push((self.clip, mark));
    }

    pub fn layout(&self, text: impl AsRef<str>, face: &Face) -> Galley {
        // a shaped line is one line
        let text = one_line(&text.as_ref().to_owned().into());
        let run = face.run(text.len(), gpui::black());
        let line = self.text.shape_line(text.clone(), px(face.size), &[run], None);
        Galley {
            text,
            face: face.clone(),
            width: line.width().into(),
        }
    }

    pub fn width_of(&self, text: &str, face: &Face) -> f32 {
        self.layout(text, face).width
    }

    pub fn text(&self, at: Pos2, anchor: Anchor, text: impl AsRef<str>, face: &Face, color: Hsla) {
        let galley = self.layout(text, face);
        let size = galley.size();
        self.galley(anchor.place(at, size).min, galley, color);
    }

    pub fn galley(&self, at: Pos2, galley: Galley, color: Hsla) {
        self.add(Mark::Text { at, galley, color });
    }

    /// Text turned `degrees` clockwise about its center.
    pub fn turned(&self, center: Pos2, galley: Galley, color: Hsla, degrees: f32) {
        self.add(Mark::Turned {
            center,
            galley,
            color,
            degrees,
        });
    }

    pub fn rect(&self, rect: Rect, corner: impl Into<Corner>, fill: impl Into<Ground>, edge: Stroke) {
        self.add(Mark::Quad {
            rect,
            corner: corner.into(),
            fill: fill.into(),
            edge,
        });
    }

    pub fn rect_filled(&self, rect: Rect, corner: impl Into<Corner>, fill: impl Into<Ground>) {
        self.rect(rect, corner, fill, Stroke::none());
    }

    /// An edge inside `rect`.
    pub fn rect_stroke(&self, rect: Rect, corner: impl Into<Corner>, edge: Stroke) {
        self.rect(rect, corner, gpui::transparent_black(), edge);
    }

    pub fn hline(&self, (from, to): (f32, f32), y: f32, stroke: Stroke) {
        let half = stroke.width / 2.0;
        self.rect_filled(
            Rect::from_min_max(pos2(from.min(to), y - half), pos2(from.max(to), y + half)),
            0.0,
            stroke.color,
        );
    }

    pub fn vline(&self, x: f32, (from, to): (f32, f32), stroke: Stroke) {
        let half = stroke.width / 2.0;
        self.rect_filled(
            Rect::from_min_max(pos2(x - half, from.min(to)), pos2(x + half, from.max(to))),
            0.0,
            stroke.color,
        );
    }

    pub fn circle(&self, center: Pos2, radius: f32, fill: Hsla, edge: Stroke) {
        // the edge lies half over the circle's own rim, as a stroked path's does
        let out = radius + edge.width / 2.0;
        self.rect(
            Rect::from_center_size(center, vec2(out * 2.0, out * 2.0)),
            out,
            fill,
            edge,
        );
    }

    pub fn circle_filled(&self, center: Pos2, radius: f32, fill: Hsla) {
        self.circle(center, radius, fill, Stroke::none());
    }

    pub fn circle_stroke(&self, center: Pos2, radius: f32, edge: Stroke) {
        self.circle(center, radius, gpui::transparent_black(), edge);
    }

    pub fn line(&self, points: Vec<Pos2>, stroke: Stroke) {
        self.add(Mark::Line {
            points,
            closed: false,
            stroke,
            dash: None,
        });
    }

    pub fn closed_line(&self, points: Vec<Pos2>, stroke: Stroke) {
        self.add(Mark::Line {
            points,
            closed: true,
            stroke,
            dash: None,
        });
    }

    pub fn dashed(&self, points: &[Pos2], stroke: Stroke, dash: f32, gap: f32) {
        self.add(Mark::Line {
            points: points.to_vec(),
            closed: false,
            stroke,
            dash: Some((dash, gap)),
        });
    }

    /// A closed shape of any form, filled.
    pub fn polygon(&self, points: Vec<Pos2>, fill: impl Into<Ground>) {
        self.add(Mark::Fill {
            points,
            fill: fill.into(),
        });
    }

    /// The marks of `other` after these.
    pub fn add_all(&self, other: Painter) {
        self.marks.borrow_mut().append(&mut other.marks.borrow_mut());
    }

    /// Paints the marks in the order they were written.
    pub fn paint(self, window: &mut Window, cx: &mut App) {
        for (clip, mark) in self.marks.take() {
            let mask = clip.map(|clip| ContentMask { bounds: clip.bounds() });
            window.with_content_mask(mask, |window| mark.paint(window, cx));
        }
    }
}

impl Mark {
    fn paint(self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Quad {
                rect,
                corner,
                fill,
                edge,
            } => window.paint_quad(gpui::quad(
                rect.bounds(),
                corner.corners(),
                fill,
                Edges::all(px(edge.width)),
                edge.color,
                BorderStyle::Solid,
            )),
            Self::Line {
                points,
                closed,
                stroke,
                dash,
            } => {
                if points.len() < 2 || stroke.width <= 0.0 {
                    return;
                }
                let mut path = PathBuilder::stroke(px(stroke.width));
                if let Some((dash, gap)) = dash {
                    path = path.dash_array(&[px(dash), px(gap)]);
                }
                let points: Vec<_> = points.into_iter().map(Pos2::point).collect();
                path.add_polygon(&points, closed);
                if let Ok(path) = path.build() {
                    window.paint_path(path, stroke.color);
                }
            }
            Self::Fill { points, fill } => {
                if points.len() < 3 {
                    return;
                }
                let mut path = PathBuilder::fill();
                let points: Vec<_> = points.into_iter().map(Pos2::point).collect();
                path.add_polygon(&points, true);
                if let Ok(path) = path.build() {
                    window.paint_path(path, fill);
                }
            }
            Self::Text { at, galley, color } => {
                let run = galley.face.run(galley.text.len(), color);
                let line = window
                    .text_system()
                    .shape_line(galley.text, px(galley.face.size), &[run], None);
                line.paint(at.point(), px(galley.face.line()), TextAlign::Left, None, window, cx)
                    .ok();
            }
            Self::Turned {
                center,
                galley,
                color,
                degrees,
            } => turned_text(center, &galley, color, degrees, window, cx),
        }
    }
}

/// gpui's glyphs stand upright, so turned words are drawn as a picture, its text in the same faces.
fn turned_text(center: Pos2, galley: &Galley, color: Hsla, degrees: f32, window: &mut Window, cx: &mut App) {
    let side = (galley.width.hypot(galley.face.line())).ceil() + 2.0;
    let half = side / 2.0;
    let turn = format!(" transform=\"rotate({degrees} {half} {half})\"");
    let words = galley.svg(half - galley.width / 2.0, half, gpui::black(), &turn);
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{side}\" height=\"{side}\" viewBox=\"0 0 {side} {side}\">\
         {words}</svg>",
    );
    let bounds = Rect::from_center_size(center, vec2(side, side)).bounds();
    window
        .paint_svg(
            bounds,
            svg.clone().into(),
            Some(svg.as_bytes()),
            TransformationMatrix::unit(),
            color,
            cx,
        )
        .ok();
}

/// What a shape is filled with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Ground {
    Plain(Hsla),
    /// From one color at the top of what it fills to another at its foot.
    Down(Hsla, Hsla),
}

impl From<Hsla> for Ground {
    fn from(color: Hsla) -> Self {
        Self::Plain(color)
    }
}

impl From<Ground> for gpui::Background {
    fn from(ground: Ground) -> Self {
        match ground {
            Ground::Plain(color) => color.into(),
            Ground::Down(from, to) => linear_gradient(180.0, linear_color_stop(from, 0.0), linear_color_stop(to, 1.0)),
        }
    }
}

/// A color as an SVG's attribute `name` and its opacity.
fn ink(name: &str, color: Hsla) -> String {
    let Rgba { r, g, b, a } = color.to_rgb();
    let [r, g, b] = [r, g, b].map(|part| (part * 255.0).round() as u8);
    format!("{name}=\"#{r:02x}{g:02x}{b:02x}\" {name}-opacity=\"{a}\"")
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn path_of(points: &[Pos2], closed: bool) -> String {
    let steps = points
        .iter()
        .enumerate()
        .map(|(i, at)| format!("{}{} {}", if i == 0 { 'M' } else { 'L' }, at.x, at.y));
    steps.collect::<String>() + if closed { "Z" } else { "" }
}

/// The outline of a box, each of its corners as round as it is.
fn box_path(rect: Rect, corner: Corner) -> String {
    let most = rect.width().min(rect.height()) / 2.0;
    let [a, b, c, d] = corner.0.map(|radius| radius.clamp(0.0, most.max(0.0)));
    let (l, t, r, f) = (rect.left(), rect.top(), rect.right(), rect.bottom());
    format!(
        "M{} {t}H{}A{b} {b} 0 0 1 {r} {}V{}A{c} {c} 0 0 1 {} {f}H{}A{d} {d} 0 0 1 {l} {}V{}A{a} {a} 0 0 1 {} {t}Z",
        l + a,
        r - b,
        t + b,
        f - c,
        r - c,
        l + d,
        f - d,
        t + a,
        l + a,
    )
}

impl Galley {
    /// The line as an SVG's text from `left` on, centered down on `middle`.
    fn svg(&self, left: f32, middle: f32, color: Hsla, more: &str) -> String {
        let baseline = middle + self.face.size * 0.375;
        // our own cut, and where that is not at hand the family it is cut from at its weight
        let (rest, figures) = match self.face.tabular {
            true => (
                "'IBM Plex Mono', monospace",
                " style=\"font-variant-numeric:tabular-nums\"",
            ),
            false => ("'IBM Plex Sans', sans-serif", ""),
        };
        let weight = self.face.family.rsplit(' ').next().unwrap_or("400");
        format!(
            "<text x=\"{left}\" y=\"{baseline}\" font-family=\"'{}', {rest}\" font-weight=\"{weight}\" font-size=\"{}\" {}{figures}{more}>{}</text>",
            escaped(&self.face.family).replace('"', "&quot;"),
            self.face.size,
            ink("fill", color),
            escaped(&self.text),
        )
    }
}

impl Painter {
    /// The marks as an SVG of `size`.
    pub fn svg(self, size: Vec2) -> String {
        use std::fmt::Write as _;
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{0}\" height=\"{1}\" viewBox=\"0 0 {0} {1}\">",
            size.x, size.y,
        );
        for (i, (clip, mark)) in self.marks.take().into_iter().enumerate() {
            if let Some(clip) = clip {
                let outline = box_path(clip, Corner::ZERO);
                write!(
                    svg,
                    "<clipPath id=\"c{i}\"><path d=\"{outline}\"/></clipPath><g clip-path=\"url(#c{i})\">"
                )
                .ok();
            }
            mark.svg(i, &mut svg);
            if clip.is_some() {
                svg.push_str("</g>");
            }
        }
        svg + "</svg>"
    }
}

impl Mark {
    fn svg(&self, i: usize, svg: &mut String) {
        let ground = |fill: &Ground, svg: &mut String| match fill {
            Ground::Plain(color) => ink("fill", *color),
            Ground::Down(from, to) => {
                *svg += &format!(
                    "<linearGradient id=\"g{i}\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0\" {}/>\
                     <stop offset=\"1\" {}/></linearGradient>",
                    ink("stop", *from).replace("stop=", "stop-color="),
                    ink("stop", *to).replace("stop=", "stop-color="),
                );
                format!("fill=\"url(#g{i})\"")
            }
        };
        let stroked = |stroke: &Stroke| format!("{} stroke-width=\"{}\"", ink("stroke", stroke.color), stroke.width);
        match self {
            Self::Quad {
                rect,
                corner,
                fill,
                edge,
            } => {
                let fill = ground(fill, svg);
                *svg += &format!("<path d=\"{}\" {fill}/>", box_path(*rect, *corner));
                if edge.width > 0.0 {
                    // an SVG's stroke lies half outside its path, a box's edge within it
                    let half = edge.width / 2.0;
                    let corner = Corner(corner.0.map(|radius| (radius - half).max(0.0)));
                    let outline = box_path(rect.shrink(half), corner);
                    *svg += &format!("<path d=\"{outline}\" fill=\"none\" {}/>", stroked(edge));
                }
            }
            Self::Line {
                points,
                closed,
                stroke,
                dash,
            } if points.len() > 1 && stroke.width > 0.0 => {
                let dash = dash.map_or_else(String::new, |(dash, gap)| format!(" stroke-dasharray=\"{dash} {gap}\""));
                let outline = path_of(points, *closed);
                *svg += &format!("<path d=\"{outline}\" fill=\"none\" {}{dash}/>", stroked(stroke));
            }
            Self::Fill { points, fill } if points.len() > 2 => {
                let fill = ground(fill, svg);
                *svg += &format!("<path d=\"{}\" {fill}/>", path_of(points, true));
            }
            Self::Line { .. } | Self::Fill { .. } => {}
            Self::Text { at, galley, color } => {
                *svg += &galley.svg(at.x, at.y + galley.face.line() / 2.0, *color, "");
            }
            Self::Turned {
                center,
                galley,
                color,
                degrees,
            } => {
                let turn = format!(" transform=\"rotate({degrees} {} {})\"", center.x, center.y);
                *svg += &galley.svg(center.x - galley.width / 2.0, center.y, *color, &turn);
            }
        }
    }
}
