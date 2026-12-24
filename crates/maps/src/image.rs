//! A map as a picture to keep, with who its data comes from in the corner.

use std::fmt::Write as _;
use std::path::PathBuf;

use gpui::{
    App, AppContext as _, Bounds, DevicePixels, Hsla, Pixels, Point, RenderImage, Rgba, SharedString, Size, SvgSize,
    Task, Window, px, size,
};
use sokkel_gpui::{TextRole, Tokens};

use crate::paint::{Mark, Tag};

/// A map as it is on the screen: its ground and its layers, without the labels and the controls over
/// them, as the web's. [`MapState::picture`](crate::MapState::picture) makes one.
#[derive(Clone, Debug)]
pub struct MapImage {
    svg: String,
    size: Size<Pixels>,
    scale: f32,
}

impl MapImage {
    pub(crate) fn new(
        marks: &[Mark],
        view: Bounds<Pixels>,
        credits: &[SharedString],
        t: &Tokens,
        window: &Window,
    ) -> Self {
        let mut sheet = Sheet::default();
        let (wide, high) = (view.size.width.as_f32(), view.size.height.as_f32());
        let _ = write!(
            sheet.body,
            r#"<g transform="translate({} {})">"#,
            -view.origin.x.as_f32(),
            -view.origin.y.as_f32()
        );
        sheet.rect(view, 0.0, t.color("card"));
        for mark in marks {
            sheet.mark(mark);
        }
        if !credits.is_empty() {
            let text = credits.join(" ");
            let role = t.role(TextRole::TwoXs);
            let words = Tag::new(text.clone(), role, sokkel_gpui::Paint::default(), t, window).size();
            let (width, height) = (words.width.as_f32() + 4.0, role.line_height + 4.0);
            let corner = view.bottom_right() - gpui::point(px(width), px(height));
            let ground = Bounds::from_corners(corner, view.bottom_right());
            sheet.rect(ground, 0.0, t.color_at("card", 0.85));
            let _ = write!(
                sheet.body,
                r#"<text x="{}" y="{}" font-family="{}, sans-serif" font-size="{}"{}>{}</text>"#,
                corner.x.as_f32() + 6.0,
                corner.y.as_f32() + height / 2.0 + role.size * 0.36,
                escaped(&t.sans(role.weight)),
                role.size,
                filled(t.color("muted-foreground")),
                escaped(&text),
            );
        }
        sheet.body.push_str("</g>");
        Self {
            svg: format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{wide}" height="{high}" viewBox="0 0 {wide} {high}"><defs>{}</defs>{}</svg>"#,
                sheet.defs, sheet.body
            ),
            size: view.size,
            scale: window.scale_factor(),
        }
    }

    /// The picture as a PNG, as fine as the screen it was on.
    pub fn png(&self, cx: &App) -> gpui::Result<Vec<u8>> {
        let renderer = cx.svg_renderer();
        let parsed = renderer.parse_svg(self.svg.as_bytes())?;
        let pixels = |length: Pixels| DevicePixels((length.as_f32() * self.scale).round() as i32);
        let exact = SvgSize::ExactSize(size(pixels(self.size.width), pixels(self.size.height)));
        png_of(renderer.render_parsed(&parsed, exact)?.as_ref())
    }

    /// Asks where to, offering the home folder and `name` with its ending, and writes the PNG: the
    /// path, or `None` where the reader left it.
    pub fn save(&self, name: &str, cx: &App) -> Task<gpui::Result<Option<PathBuf>>> {
        let bytes = match self.png(cx) {
            Ok(bytes) => bytes,
            Err(error) => return Task::ready(Err(error)),
        };
        let home = std::env::home_dir().unwrap_or_default();
        let asked = cx.prompt_for_new_path(&home, Some(&format!("{name}.png")));
        cx.background_spawn(async move {
            let Some(path) = asked.await?? else {
                return Ok(None);
            };
            std::fs::write(&path, bytes)?;
            Ok(Some(path))
        })
    }
}

/// gpui keeps a picture blue first.
fn png_of(image: &RenderImage) -> gpui::Result<Vec<u8>> {
    let mut colors = image.as_bytes(0).unwrap_or_default().to_vec();
    colors
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .for_each(|pixel| pixel.swap(0, 2));
    let (width, height) = (image.size(0).width.0 as u32, image.size(0).height.0 as u32);
    let mut png = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut png);
    image::ImageEncoder::write_image(encoder, &colors, width, height, image::ExtendedColorType::Rgba8)?;
    Ok(png)
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn painted(what: &str, color: Hsla) -> String {
    let c = Rgba::from(color);
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        r##" {what}="#{:02x}{:02x}{:02x}" {what}-opacity="{:.4}""##,
        byte(c.r),
        byte(c.g),
        byte(c.b),
        c.a
    )
}

fn filled(color: Hsla) -> String {
    painted("fill", color)
}

/// An SVG under way.
#[derive(Default)]
struct Sheet {
    defs: String,
    body: String,
    /// The blurs its defs have, in hundredths of a pixel.
    blurs: Vec<u32>,
    pictures: usize,
}

impl Sheet {
    fn rect(&mut self, bounds: Bounds<Pixels>, radius: f32, color: Hsla) {
        let _ = write!(self.body, r#"<rect{} rx="{radius}"{}/>"#, placed(bounds), filled(color));
    }

    fn mark(&mut self, mark: &Mark) {
        match mark {
            Mark::Box(bounds, radius, color) => self.rect(*bounds, *radius, *color),
            Mark::Circle(at, radius, stroke, color) => {
                let ink = match stroke {
                    Some(width) => format!(r#" fill="none" stroke-width="{width}"{}"#, painted("stroke", *color)),
                    None => filled(*color),
                };
                let _ = write!(self.body, "<circle{} r=\"{radius}\"{ink}/>", centered(*at));
            }
            Mark::Halo(at, core, blur, color) => {
                let key = (blur * 100.0).round().max(1.0) as u32;
                if !self.blurs.contains(&key) {
                    self.blurs.push(key);
                    // room for the tail of the blur, however small the circle
                    let past = (blur * 3.0 / (core * 2.0).max(0.01) * 100.0).ceil();
                    let _ = write!(
                        self.defs,
                        r#"<filter id="b{key}" x="-{past}%" y="-{past}%" width="{whole}%" height="{whole}%"><feGaussianBlur stdDeviation="{blur}"/></filter>"#,
                        whole = 100.0 + past * 2.0
                    );
                }
                let _ = write!(
                    self.body,
                    "<circle{} r=\"{core}\"{} filter=\"url(#b{key})\"/>",
                    centered(*at),
                    filled(*color)
                );
            }
            Mark::Sketch(sketch, color) => {
                let mut way = String::new();
                for line in sketch.lines.iter() {
                    let shut = sketch.stroke.is_none() || line.first() == line.last();
                    for (nth, at) in line.iter().enumerate() {
                        let step = if nth == 0 { 'M' } else { 'L' };
                        let _ = write!(way, "{step}{:.2} {:.2}", at.x.as_f32(), at.y.as_f32());
                    }
                    if shut {
                        way.push('Z');
                    }
                }
                let ink = match sketch.stroke {
                    None => format!(r#" fill-rule="evenodd"{}"#, filled(*color)),
                    Some(stroke) => {
                        let cap = if stroke.round { "round" } else { "butt" };
                        let dash = stroke.dash.map_or_else(String::new, |[dash, gap]| {
                            format!(r#" stroke-dasharray="{} {}""#, dash * stroke.width, gap * stroke.width)
                        });
                        format!(
                            r#" fill="none" stroke-width="{}" stroke-linejoin="round" stroke-linecap="{cap}"{dash}{}"#,
                            stroke.width,
                            painted("stroke", *color)
                        )
                    }
                };
                let _ = write!(self.body, "<path d=\"{way}\"{ink}/>");
            }
            Mark::Image(part, whole, image) => {
                let Ok(png) = png_of(image) else {
                    return;
                };
                self.pictures += 1;
                let id = self.pictures;
                let _ = write!(self.defs, r#"<clipPath id="p{id}"><rect{}/></clipPath>"#, placed(*part));
                let _ = write!(
                    self.body,
                    r#"<image{} preserveAspectRatio="none" clip-path="url(#p{id})" xlink:href="data:image/png;base64,{}"/>"#,
                    placed(*whole),
                    base64(&png)
                );
            }
        }
    }
}

fn placed(b: Bounds<Pixels>) -> String {
    format!(
        r#" x="{}" y="{}" width="{}" height="{}""#,
        b.origin.x.as_f32(),
        b.origin.y.as_f32(),
        b.size.width.as_f32(),
        b.size.height.as_f32()
    )
}

fn centered(at: Point<Pixels>) -> String {
    format!(r#" cx="{:.2}" cy="{:.2}""#, at.x.as_f32(), at.y.as_f32())
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let all = three.iter().fold(0u32, |all, byte| all << 8 | u32::from(*byte)) << (8 * (3 - three.len()));
        for digit in 0..4 {
            text.push(if digit <= three.len() {
                char::from(DIGITS[(all >> (18 - 6 * digit)) as usize & 63])
            } else {
                '='
            });
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_are_written_in_base64() {
        let all = ["", "f", "fo", "foo", "foob"].map(|text| base64(text.as_bytes()));
        assert_eq!(all, ["", "Zg==", "Zm8=", "Zm9v", "Zm9vYg=="]);
    }

    #[test]
    fn words_are_safe_in_the_picture() {
        assert_eq!(
            escaped("(c) <Tidevann> & \"co\""),
            "(c) &lt;Tidevann&gt; &amp; &quot;co&quot;"
        );
    }
}
