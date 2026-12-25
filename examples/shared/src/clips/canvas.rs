//! The part of the web's 2D canvas the scenes are drawn on, over a pixel map, with the library's
//! faces for what is written. An app paints pictures of its own on it too.

use std::sync::{Arc, OnceLock};

use gpui::{AssetSource, RenderImage};
use image::{Frame, RgbaImage};
use sokkel_gpui::Assets;
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, RadialGradient, Rect, Shader,
    SpreadMode, Stroke, StrokeDash, Transform,
};
use ttf_parser::{Face, GlyphId, OutlineBuilder};

/// The faces the scenes write with, by their places in the library's own files.
#[derive(Clone, Copy)]
pub enum Hand {
    /// Weight 600 of the sans face.
    Sans,
    /// Weight 500 of the code face.
    Mono,
}

impl Hand {
    fn face(self) -> &'static Face<'static> {
        static SANS: OnceLock<Face<'static>> = OnceLock::new();
        static MONO: OnceLock<Face<'static>> = OnceLock::new();
        let (kept, path, cut) = match self {
            Self::Sans => (&SANS, "fonts/ibm-plex-sans/IBMPlexSans-Regular.ttf", 3),
            Self::Mono => (&MONO, "fonts/lilex/Lilex-Regular.ttf", 1),
        };
        kept.get_or_init(|| {
            let file = Assets::new().load(path).ok().flatten().expect("the library's own face");
            Face::parse(Vec::leak(file.into_owned()), cut).expect("a face that reads")
        })
    }

    /// How wide `text` is at `size`.
    pub fn width(self, text: &str, size: f64) -> f64 {
        let face = self.face();
        let units: f64 = glyphs(face, text).map(|(_, wide)| wide).sum();
        units * size / f64::from(face.units_per_em())
    }

    /// `text` in lines no wider than `width`, a longer word on one of its own.
    pub fn wrap(self, text: &str, size: f64, width: f64) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for word in text.split(' ') {
            match lines.last_mut() {
                Some(line) if self.width(&format!("{line} {word}"), size) <= width => {
                    line.push(' ');
                    line.push_str(word);
                }
                _ => lines.push(word.to_owned()),
            }
        }
        lines
    }
}

fn glyphs<'a>(face: &'a Face<'static>, text: &'a str) -> impl Iterator<Item = (GlyphId, f64)> + 'a {
    text.chars().map(|letter| {
        let glyph = face.glyph_index(letter).unwrap_or(GlyphId(0));
        (glyph, f64::from(face.glyph_hor_advance(glyph).unwrap_or(0)))
    })
}

/// `hsla(hue, saturation%, lightness%, alpha)`, the hue rounded first as the web's scenes do.
pub fn hsla(hue: f64, saturation: f64, lightness: f64, alpha: f64) -> Color {
    let hue = (hue + 0.5).floor().rem_euclid(360.0) / 30.0;
    let (s, l) = (
        (saturation / 100.0).clamp(0.0, 1.0),
        (lightness / 100.0).clamp(0.0, 1.0),
    );
    let reach = s * l.min(1.0 - l);
    let channel = |from: f64| {
        let k = (from + hue) % 12.0;
        l - reach * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    color(channel(0.0), channel(8.0), channel(4.0), alpha)
}

pub fn hsl(hue: f64, saturation: f64, lightness: f64) -> Color {
    hsla(hue, saturation, lightness, 1.0)
}

pub fn white(alpha: f64) -> Color {
    color(1.0, 1.0, 1.0, alpha)
}

/// Every part from 0 to 1.
pub fn color(r: f64, g: f64, b: f64, alpha: f64) -> Color {
    let [r, g, b, alpha] = [r, g, b, alpha].map(|part| part.clamp(0.0, 1.0) as f32);
    Color::from_rgba(r, g, b, alpha).unwrap_or(Color::TRANSPARENT)
}

type Stops<'a> = &'a [(f64, Color)];

fn stops(stops: Stops) -> Vec<GradientStop> {
    stops
        .iter()
        .map(|(at, color)| GradientStop::new(*at as f32, *color))
        .collect()
}

pub fn spot((x, y): (f64, f64)) -> Point {
    Point::from_xy(x as f32, y as f32)
}

/// A gradient along a line.
pub fn linear(from: (f64, f64), to: (f64, f64), colors: Stops) -> Shader<'static> {
    let shader = LinearGradient::new(
        spot(from),
        spot(to),
        stops(colors),
        SpreadMode::Pad,
        Transform::identity(),
    );
    shader.unwrap_or(Shader::SolidColor(colors[0].1))
}

/// A gradient straight down, from `top` to `foot`.
pub fn down(top: f64, foot: f64, colors: Stops) -> Shader<'static> {
    linear((0.0, top), (0.0, foot), colors)
}

/// A gradient out from a point.
pub fn radial(center: (f64, f64), radius: f64, colors: Stops) -> Shader<'static> {
    let (at, still) = (spot(center), Transform::identity());
    let shader = RadialGradient::new(at, 0.0, at, radius as f32, stops(colors), SpreadMode::Pad, still);
    shader.unwrap_or(Shader::SolidColor(colors[0].1))
}

pub fn plain(color: Color) -> Shader<'static> {
    Shader::SolidColor(color)
}

/// A shape being drawn, as the canvas's current path.
#[derive(Default)]
pub struct Shape(PathBuilder);

impl Shape {
    pub fn new() -> Self {
        Self::default()
    }

    /// A closed one through `points`.
    pub fn closed(points: impl IntoIterator<Item = (f64, f64)>) -> Self {
        let mut shape = Self::open(points);
        shape.0.close();
        shape
    }

    pub fn open(points: impl IntoIterator<Item = (f64, f64)>) -> Self {
        let mut shape = Self::new();
        shape.through(points);
        shape
    }

    /// Another line through `points`.
    pub fn through(&mut self, points: impl IntoIterator<Item = (f64, f64)>) {
        for (nth, (x, y)) in points.into_iter().enumerate() {
            match nth {
                0 => self.0.move_to(x as f32, y as f32),
                _ => self.0.line_to(x as f32, y as f32),
            }
        }
    }

    /// On from where it is to `to`, bent toward `control`.
    pub fn bend(&mut self, control: (f64, f64), to: (f64, f64)) {
        self.0
            .quad_to(control.0 as f32, control.1 as f32, to.0 as f32, to.1 as f32);
    }

    pub fn on(&mut self, (x, y): (f64, f64)) {
        self.0.line_to(x as f32, y as f32);
    }

    pub fn circle((x, y): (f64, f64), radius: f64) -> Self {
        let mut shape = Self::new();
        shape.0.push_circle(x as f32, y as f32, radius as f32);
        shape
    }
}

/// `w` by `h` pixels, painted over from the back to the front.
pub struct Canvas {
    map: Pixmap,
    pub w: f64,
    pub h: f64,
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Self {
        let (width, height) = (width.max(1), height.max(1));
        let mut map = Pixmap::new(width, height).expect("a clip's frame fits in memory");
        map.fill(Color::BLACK);
        Self {
            map,
            w: width.into(),
            h: height.into(),
        }
    }

    /// Goes on over a picture painted before.
    pub fn over(image: RgbaImage) -> Self {
        let (width, height) = image.dimensions();
        let mut canvas = Self::new(width, height);
        canvas.map.data_mut().copy_from_slice(&image);
        canvas
    }

    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, fill: impl Into<Fill>) {
        // a side below zero runs the other way, as on the web
        let (left, top) = (x.min(x + w), y.min(y + h));
        let Some(rect) = Rect::from_xywh(left as f32, top as f32, w.abs() as f32, h.abs() as f32) else {
            return;
        };
        self.map
            .fill_rect(rect, &fill.into().paint(), Transform::identity(), None);
    }

    pub fn fill(&mut self, shape: Shape, fill: impl Into<Fill>) {
        self.fill_turned(shape, fill, (0.0, 0.0), 0.0, 1.0);
    }

    /// A shape drawn round `at`, turned by `angle` and scaled.
    pub fn fill_turned(&mut self, shape: Shape, fill: impl Into<Fill>, at: (f64, f64), angle: f64, scale: f64) {
        let Some(path) = shape.0.finish() else { return };
        let turn = Transform::from_translate(at.0 as f32, at.1 as f32)
            .pre_rotate(angle.to_degrees() as f32)
            .pre_scale(scale as f32, scale as f32);
        self.map
            .fill_path(&path, &fill.into().paint(), FillRule::Winding, turn, None);
    }

    pub fn stroke(&mut self, shape: Shape, width: f64, color: Color) {
        self.stroked(shape, width, color, None);
    }

    /// In dashes as long as the gaps between them.
    pub fn dashed(&mut self, shape: Shape, width: f64, color: Color, dash: f64) {
        self.stroked(shape, width, color, StrokeDash::new(vec![dash as f32; 2], 0.0));
    }

    fn stroked(&mut self, shape: Shape, width: f64, color: Color, dash: Option<StrokeDash>) {
        let Some(path) = shape.0.finish() else { return };
        let stroke = Stroke {
            width: width as f32,
            miter_limit: 10.0,
            dash,
            ..Default::default()
        };
        let paint = Fill::from(color).paint();
        self.map
            .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    /// `text` from `x`, its baseline at `y`.
    pub fn text(&mut self, (x, y): (f64, f64), text: &str, hand: Hand, size: f64, color: Color) {
        let face = hand.face();
        let scale = size / f64::from(face.units_per_em());
        let mut letters = Letters {
            path: PathBuilder::new(),
            x: 0.0,
        };
        let mut along = 0.0;
        for (glyph, wide) in glyphs(face, text) {
            letters.x = along as f32;
            face.outline_glyph(glyph, &mut letters);
            along += wide;
        }
        let Some(path) = letters.path.finish() else { return };
        // a face's heights run up
        let place = Transform::from_row(scale as f32, 0.0, 0.0, -scale as f32, x as f32, y as f32);
        self.map
            .fill_path(&path, &Fill::from(color).paint(), FillRule::Winding, place, None);
    }

    /// What was painted, every pixel opaque.
    pub fn image(self) -> RgbaImage {
        let (width, height) = (self.map.width(), self.map.height());
        RgbaImage::from_raw(width, height, self.map.take()).expect("a pixel for each place")
    }
}

/// An image as gpui draws a picture. One is kept on the graphics card until the app drops it by
/// [`gpui::App::drop_image`], as a player does with the frame before.
pub fn as_picture(mut image: RgbaImage) -> Arc<RenderImage> {
    // gpui takes blue first
    image.pixels_mut().for_each(|pixel| pixel.0.swap(0, 2));
    Arc::new(RenderImage::new(vec![Frame::new(image)]))
}

/// What a shape is filled with.
pub struct Fill(Shader<'static>);

impl From<Color> for Fill {
    fn from(color: Color) -> Self {
        Self(plain(color))
    }
}

impl From<Shader<'static>> for Fill {
    fn from(shader: Shader<'static>) -> Self {
        Self(shader)
    }
}

impl Fill {
    fn paint(self) -> Paint<'static> {
        Paint {
            shader: self.0,
            anti_alias: true,
            ..Default::default()
        }
    }
}

/// Letters side by side as one path, in the face's own units.
struct Letters {
    path: PathBuilder,
    x: f32,
}

impl OutlineBuilder for Letters {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.x + x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.x + x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.path.quad_to(self.x + x1, y1, self.x + x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.path.cubic_to(self.x + x1, y1, self.x + x2, y2, self.x + x, y);
    }

    fn close(&mut self) {
        self.path.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsl_is_the_css_one() {
        let bytes = |color: Color| {
            let color = color.to_color_u8();
            (color.red(), color.green(), color.blue())
        };
        assert_eq!(bytes(hsl(0.0, 100.0, 50.0)), (255, 0, 0));
        assert_eq!(bytes(hsl(120.0, 100.0, 25.0)), (0, 128, 0));
        assert_eq!(bytes(hsl(480.0, 100.0, 50.0)), (0, 255, 0));
        assert_eq!(bytes(hsl(212.0, 55.0, 22.0)), (25, 54, 87));
    }

    #[test]
    fn text_is_as_wide_as_its_letters() {
        assert_eq!(Hand::Mono.width("0:40", 10.0), 4.0 * Hand::Mono.width("0", 10.0));
        assert!(Hand::Sans.width("Tidevann", 20.0) > Hand::Sans.width("Tide", 20.0));
        let room = Hand::Sans.width("High water", 20.0);
        assert_eq!(
            Hand::Sans.wrap("High water at 06:40", 20.0, room),
            ["High water", "at 06:40"]
        );
        assert_eq!(Hand::Sans.wrap("Breakwater", 20.0, 1.0), ["Breakwater"]);
    }

    #[test]
    fn a_picture_is_painted_on() {
        let mut first = Canvas::new(4, 2);
        first.rect(0.0, 0.0, 2.0, 2.0, color(1.0, 0.0, 0.0, 1.0));
        let mut then = Canvas::over(first.image());
        then.rect(3.0, 0.0, 1.0, 2.0, white(1.0));
        let image = then.image();
        assert_eq!(image.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(image.get_pixel(2, 1).0, [0, 0, 0, 255]);
        assert_eq!(image.get_pixel(3, 1).0, [255; 4]);
    }
}
