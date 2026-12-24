//! A chart as a picture to keep, with its title and legend in it.

use std::path::PathBuf;

use gpui::{App, DevicePixels, Pixels, SharedString, Size, SvgSize, Task, Window, prelude::*, size};
use sokkel_gpui::{TextRole, Weight, tokens};

use crate::chart::draw;
use crate::pen::{Anchor, Face, Painter, Rect, Stroke, pos2, vec2};
use crate::sheet::Sheet;
use crate::{ChartKind, ChartSpec, chart_legend};

const PAD: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartFormat {
    Svg,
    Png,
}

/// A chart drawn whole, as it is on the screen with nothing pointed at. An SVG names the theme's
/// faces, and is written in others where it is opened without them; a PNG has them in it.
#[derive(Clone, Debug)]
pub struct ChartImage {
    svg: String,
    size: (f32, f32),
}

impl ChartImage {
    /// `spec` drawn `room` large in the window's theme, under `title` unless it is empty and over
    /// its legend where it lists more than one thing.
    pub fn new(
        kind: ChartKind,
        spec: &ChartSpec,
        title: impl Into<SharedString>,
        subtitle: impl Into<Option<SharedString>>,
        room: Size<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let t = tokens(window, cx);
        let painter = Painter::new(window);
        let (wide, high) = (f32::from(room.width).max(1.0), f32::from(room.height).max(1.0));
        let whole = wide + 2.0 * PAD;
        let ground = Rect::from_min_size(pos2(0.0, 0.0), vec2(whole, high));
        let mut foot = PAD;
        // the ground goes under all of it, as large as what stands on it once that is known
        let marks = Painter::new(window);
        let body = Face::role(&t, TextRole::Body);
        let help = Face::role(&t, TextRole::Help);
        let title: SharedString = title.into();
        if !title.is_empty() {
            let face = Face::sans(&t, body.size, t.weight(Weight::Semibold));
            marks.text(
                pos2(PAD, foot),
                Anchor::LeftTop,
                &title,
                &face,
                t.color("card-foreground"),
            );
            foot += 1.5 * face.size;
            if let Some(subtitle) = subtitle.into() {
                marks.text(
                    pos2(PAD, foot),
                    Anchor::LeftTop,
                    &subtitle,
                    &help,
                    t.color("muted-foreground"),
                );
                foot += 1.5 * help.size;
            }
            foot += 8.0;
        }
        let spec = spec.clone().said(cx);
        let room = Rect::from_min_size(pos2(PAD, foot), vec2(wide, high));
        let sheet = Sheet::new(&t, marks.clone(), room, None);
        draw(&sheet, kind, &spec);
        foot += high;
        let items = chart_legend(kind, &spec, &t, cx);
        let items: Vec<_> = items.into_iter().filter(|item| spec.shown(&item.key)).collect();
        if items.len() > 1 {
            foot += 8.0;
            let (mut left, line) = (PAD, 1.6 * help.size);
            for item in items {
                let words = marks.layout(&item.label, &help);
                let takes = 14.0 + words.size().x;
                if left > PAD && left + takes > whole - PAD {
                    (left, foot) = (PAD, foot + line);
                }
                let middle = foot + line / 2.0;
                let swatch = Rect::from_center_size(pos2(left + 4.0, middle), vec2(8.0, 8.0));
                marks.rect(swatch, 2.0, item.color, Stroke::none());
                let top = middle - words.size().y / 2.0;
                marks.galley(pos2(left + 14.0, top), words, t.color("card-foreground"));
                left += takes + 16.0;
            }
            foot += line;
        }
        let size = (whole.ceil(), (foot + PAD).ceil());
        let ground = Rect::from_min_size(ground.min, vec2(size.0, size.1));
        painter.rect_filled(ground, 0.0, t.color("card"));
        painter.add_all(marks);
        Self {
            svg: painter.svg(vec2(size.0, size.1)),
            size,
        }
    }

    pub fn svg(&self) -> &str {
        &self.svg
    }

    /// The picture's pixels, `scale` of them to each of the chart's.
    pub fn png(&self, scale: f32, cx: &App) -> gpui::Result<Vec<u8>> {
        let renderer = cx.svg_renderer();
        let parsed = renderer.parse_svg(self.svg.as_bytes())?;
        let pixels = |length: f32| DevicePixels((length * scale).round() as i32);
        let exact = SvgSize::ExactSize(size(pixels(self.size.0), pixels(self.size.1)));
        let drawn = renderer.render_parsed(&parsed, exact)?;
        let mut colors = drawn.as_bytes(0).unwrap_or_default().to_vec();
        // gpui keeps a picture blue first
        colors
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .for_each(|pixel| pixel.swap(0, 2));
        let (width, height) = (drawn.size(0).width.0 as u32, drawn.size(0).height.0 as u32);
        let mut png = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(&mut png);
        image::ImageEncoder::write_image(encoder, &colors, width, height, image::ExtendedColorType::Rgba8)?;
        Ok(png)
    }

    /// What a file of `format` holds, a PNG at two pixels to one.
    pub fn bytes(&self, format: ChartFormat, cx: &App) -> gpui::Result<Vec<u8>> {
        match format {
            ChartFormat::Svg => Ok(self.svg.clone().into_bytes()),
            ChartFormat::Png => self.png(2.0, cx),
        }
    }
}

/// A chart its reader asked to keep.
#[derive(Clone, Debug)]
pub struct ChartExport {
    pub image: ChartImage,
    pub format: ChartFormat,
}

impl ChartExport {
    /// Asks where to, offering the home folder and `name` with the format's ending, and writes it:
    /// the path, or `None` where the reader left it.
    pub fn save(&self, name: &str, cx: &App) -> Task<gpui::Result<Option<PathBuf>>> {
        let bytes = match self.image.bytes(self.format, cx) {
            Ok(bytes) => bytes,
            Err(error) => return Task::ready(Err(error)),
        };
        let ending = match self.format {
            ChartFormat::Svg => "svg",
            ChartFormat::Png => "png",
        };
        let home = std::env::home_dir().unwrap_or_default();
        let asked = cx.prompt_for_new_path(&home, Some(&format!("{name}.{ending}")));
        cx.background_spawn(async move {
            let Some(path) = asked.await?? else {
                return Ok(None);
            };
            std::fs::write(&path, bytes)?;
            Ok(Some(path))
        })
    }
}
