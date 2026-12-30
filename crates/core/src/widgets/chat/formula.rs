//! Formulas in LaTeX. RaTeX does the layout with KaTeX's rules, and the formulas use KaTeX's own fonts.

use std::borrow::Cow;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, Background, Bounds, FontStyle, FontWeight, Global, Hsla, PathBuilder, Pixels, Point, Rgba, TextRun, Window,
    fill, point, px, size,
};
use ratex_layout::{LayoutOptions, layout, to_display_list, validate_layout};
use ratex_types::color::Color;
use ratex_types::display_item::{DisplayItem, DisplayList};
use ratex_types::math_style::MathStyle;
use ratex_types::path_command::PathCommand;

/// How much larger than the words around it a formula is set, as KaTeX does.
const SCALE: f32 = 1.21;
/// What a formula that names no color is laid out in: no color can be named so.
const INK: Color = Color::new(-1.0, -1.0, -1.0, 1.0);
/// The widest and the highest a formula and its lines are, in em. What someone else wrote can ask for more.
const MOST: f64 = 10_000.0;
/// So many formulas are kept laid out.
const KEPT: usize = 512;

const FACES: [&str; 20] = [
    "AMS-Regular",
    "Caligraphic-Bold",
    "Caligraphic-Regular",
    "Fraktur-Bold",
    "Fraktur-Regular",
    "Main-Bold",
    "Main-BoldItalic",
    "Main-Italic",
    "Main-Regular",
    "Math-BoldItalic",
    "Math-Italic",
    "SansSerif-Bold",
    "SansSerif-Italic",
    "SansSerif-Regular",
    "Script-Regular",
    "Size1-Regular",
    "Size2-Regular",
    "Size3-Regular",
    "Size4-Regular",
    "Typewriter-Regular",
];

/// The formulas laid out so far, by their source and whether they stand on lines of their own;
/// none for one that is not LaTeX. The faces are loaded with the first.
struct Laid(HashMap<(String, bool), Option<Rc<DisplayList>>>);

impl Global for Laid {}

/// A formula in a text of `size`.
#[derive(Clone)]
pub(crate) struct Formula {
    list: Rc<DisplayList>,
    em: f32,
}

impl Formula {
    /// `display` sets it as one on lines of its own; none when `source` is not LaTeX.
    pub fn read(source: &str, display: bool, size: f32, cx: &mut App) -> Option<Self> {
        if !cx.has_global::<Laid>() {
            let faces = FACES.iter().filter_map(|face| face_file(face).map(Cow::Owned));
            let faces = faces.collect();
            cx.text_system().add_fonts(faces).expect("KaTeX's own faces load");
            cx.set_global(Laid(HashMap::new()));
        }
        let laid = &mut cx.global_mut::<Laid>().0;
        if laid.len() >= KEPT {
            laid.clear();
        }
        let list = laid
            .entry((source.to_owned(), display))
            .or_insert_with(|| lay_out(source, display).map(Rc::new));
        Some(Self {
            list: list.clone()?,
            em: size * SCALE,
        })
    }

    pub fn width(&self) -> f32 {
        self.list.width as f32 * self.em
    }

    /// How far it reaches over its baseline and under it.
    pub fn reach(&self) -> (f32, f32) {
        (self.list.height as f32 * self.em, self.list.depth as f32 * self.em)
    }

    /// Paints it from `left`, the end of its baseline there.
    pub fn paint(&self, left: Point<Pixels>, ink: Hsla, window: &mut Window) {
        let em = self.em;
        let corner = left - point(px(0.0), px(self.reach().0));
        let at = |x: f64, y: f64| corner + point(px(x as f32 * em), px(y as f32 * em));
        // a rule stays one that is seen
        let hair = 1.0 / window.scale_factor();
        let rule = |thickness: f64| px((thickness as f32 * em).max(hair));
        for item in &self.list.items {
            match item {
                DisplayItem::GlyphPath {
                    x,
                    y,
                    scale,
                    font,
                    char_code,
                    color,
                } => {
                    let Some(letter) = char::from_u32(*char_code) else {
                        continue;
                    };
                    paint_letter(at(*x, *y), letter, font, *scale as f32 * em, inked(color, ink), window);
                }
                DisplayItem::Line {
                    x,
                    y,
                    width,
                    thickness,
                    color,
                    dashed,
                } => {
                    let (from, high, ink) = (at(*x, *y), rule(*thickness), inked(color, ink));
                    let width = px(*width as f32 * em);
                    let dash = if *dashed { high * 4.0 } else { width };
                    let line = Bounds::new(from - point(px(0.0), high / 2.0), size(width, high));
                    let seen = line.intersect(&window.content_mask().bounds);
                    if seen.is_empty() {
                        continue;
                    }
                    // the dashes out of sight take no time
                    let mut done = dash * 2.0 * ((seen.left() - from.x) / (dash * 2.0)).floor();
                    while done < seen.right() - from.x {
                        let part = Bounds::new(from + point(done, -high / 2.0), size(dash.min(width - done), high));
                        window.paint_quad(fill(part, ink));
                        done += dash * 2.0;
                    }
                }
                DisplayItem::Rect {
                    x,
                    y,
                    width,
                    height,
                    color,
                } => {
                    let area = size(rule(*width), rule(*height));
                    window.paint_quad(fill(Bounds::new(at(*x, *y), area), inked(color, ink)));
                }
                DisplayItem::Path {
                    x,
                    y,
                    commands,
                    fill,
                    color,
                } => {
                    let mut path = if *fill {
                        PathBuilder::fill()
                    } else {
                        PathBuilder::stroke(rule(0.04))
                    };
                    let to = |dx: f64, dy: f64| at(x + dx, y + dy);
                    for command in commands {
                        match *command {
                            PathCommand::MoveTo { x, y } => path.move_to(to(x, y)),
                            PathCommand::LineTo { x, y } => path.line_to(to(x, y)),
                            PathCommand::QuadTo { x1, y1, x, y } => path.curve_to(to(x, y), to(x1, y1)),
                            PathCommand::CubicTo { x1, y1, x2, y2, x, y } => {
                                path.cubic_bezier_to(to(x, y), to(x1, y1), to(x2, y2));
                            }
                            PathCommand::Close => path.close(),
                        }
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, Background::from(inked(color, ink)));
                    }
                }
            }
        }
    }
}

/// A face's file. gpui measures with an `m` and leaves out a face that has none, as KaTeX's of tall
/// brackets, so there the no-break space, which no formula writes, gives its place to one.
fn face_file(face: &str) -> Option<Vec<u8>> {
    const M: u16 = 0x6d;
    const NO_BREAK: u16 = 0xa0;
    let mut file = ratex_katex_fonts::ttf_bytes(&format!("KaTeX_{face}.ttf"))?.into_owned();
    let u16_at = |file: &[u8], at: usize| Some(u16::from_be_bytes(file.get(at..at + 2)?.try_into().ok()?));
    let u32_at = |file: &[u8], at: usize| {
        let bytes = file.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_be_bytes(bytes) as usize)
    };
    let tables = usize::from(u16_at(&file, 4)?);
    let entry = (0..tables)
        .map(|n| 12 + n * 16)
        .find(|at| file[*at..].starts_with(b"cmap"))?;
    let map = u32_at(&file, entry + 8)?;
    for table in 0..usize::from(u16_at(&file, map + 2)?) {
        let start = map + u32_at(&file, map + 4 + table * 8 + 4)?;
        if u16_at(&file, start)? != 4 {
            continue;
        }
        // four lists one after another: each stretch's last letter, its first, what to add to a
        // letter for its glyph, and a place in a list of glyphs, which none here uses
        let count = usize::from(u16_at(&file, start + 6)?) / 2;
        let lists = [14, 16 + 2 * count, 16 + 4 * count, 16 + 6 * count].map(|at| start + at);
        let stretch = |file: &[u8], n: usize| {
            let of = |list: usize| u16_at(file, lists[list] + 2 * n);
            Some([of(0)?, of(1)?, of(2)?, of(3)?])
        };
        let mut stretches = (0..count).map(|n| stretch(&file, n)).collect::<Option<Vec<_>>>()?;
        if stretches.iter().any(|[last, first, ..]| (*first..=*last).contains(&M)) {
            continue;
        }
        let space = stretches
            .iter()
            .position(|[last, first, ..]| [*last, *first] == [NO_BREAK; 2])?;
        let [_, _, add, place] = stretches.remove(space);
        let at = stretches.partition_point(|[last, ..]| *last < M);
        stretches.insert(at, [M, M, add.wrapping_add(NO_BREAK - M), place]);
        for (n, stretch) in stretches.iter().enumerate() {
            for (list, value) in lists.iter().zip(stretch) {
                file[list + 2 * n..][..2].copy_from_slice(&value.to_be_bytes());
            }
        }
    }
    Some(file)
}

fn lay_out(source: &str, display: bool) -> Option<DisplayList> {
    let read = ratex_parser::parse(source).ok()?;
    let style = if display { MathStyle::Display } else { MathStyle::Text };
    let laid = layout(
        &read,
        &LayoutOptions {
            style,
            color: INK,
            ..Default::default()
        },
    );
    validate_layout(&laid).ok()?;
    let list = to_display_list(&laid);
    let fits = |side: &f64| side.abs() <= MOST;
    let lines = list.items.iter().all(|item| match item {
        DisplayItem::Line { x, y, width, .. } => [x, y, width].into_iter().all(fits),
        _ => true,
    });
    (lines && [list.width, list.height, list.depth].iter().all(fits)).then_some(list)
}

fn inked(color: &Color, ink: Hsla) -> Hsla {
    if *color == INK {
        return ink;
    }
    let Color { r, g, b, a } = *color;
    Hsla::from(Rgba { r, g, b, a }).opacity(ink.a)
}

/// Paints a letter with its baseline from `left`, in one of KaTeX's faces or, for a letter they
/// lack, in the text's.
fn paint_letter(left: Point<Pixels>, letter: char, face: &str, em: f32, ink: Hsla, window: &mut Window) {
    let mut font = match face.split_once('-').filter(|_| FACES.contains(&face)) {
        Some((family, _)) => gpui::font(format!("KaTeX_{family}")),
        None => window.text_style().font(),
    };
    if face.contains("Bold") {
        font.weight = FontWeight::BOLD;
    }
    if face.contains("Italic") {
        font.style = FontStyle::Italic;
    }
    let run = TextRun {
        len: letter.len_utf8(),
        font,
        color: ink,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let words = letter.to_string();
    let line = window.text_system().layout_line(&words, px(em), &[run], None);
    for run in &line.runs {
        for glyph in &run.glyphs {
            let at = left + glyph.position;
            let painted = if glyph.is_emoji {
                window.paint_emoji(at, run.font_id, glyph.id, px(em))
            } else {
                window.paint_glyph(at, run.font_id, glyph.id, px(em), ink)
            };
            painted.ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_formula_is_laid_out_or_is_not_latex() {
        let list = lay_out(r"\frac{n_\text{failed}}{\sqrt{n}}", true).unwrap();
        assert!(list.width > 2.0 && list.height > 1.0 && list.depth > 0.5);
        let inline = lay_out(r"\frac{n}{m}", false).unwrap();
        assert!(inline.height + inline.depth < list.height + list.depth);
        for wrong in [r"\frac{1", r"\nosuch x", "}{"] {
            assert!(lay_out(wrong, true).is_none(), "{wrong}");
        }
        // what someone else wrote cannot use up the stack
        // nor ask for more ink than a page has
        for wide in [
            r"\begin{array}{c}\hdashline\rule{100000000em}{1em}\end{array}",
            r"\rule{1em}{99999em}",
        ] {
            assert!(lay_out(wide, true).is_none(), "{wide}");
        }
        assert!(lay_out(&("{".repeat(5000) + "x" + &"}".repeat(5000)), true).is_none());
    }

    #[test]
    fn only_a_color_it_names_is_its_own() {
        let ink = gpui::white();
        let list = lay_out(r"x + \color{red} y", false).unwrap();
        let inks = list.items.iter().map(|item| match item {
            DisplayItem::GlyphPath { color, .. } => inked(color, ink) == ink,
            _ => true,
        });
        assert_eq!(inks.collect::<Vec<_>>(), [true, true, false]);
    }

    #[test]
    fn every_face_has_the_letter_gpui_measures_with() {
        for name in FACES {
            let file = face_file(name).unwrap_or_else(|| panic!("{name}"));
            let face = ttf_parser::Face::parse(&file, 0).unwrap();
            assert!(face.glyph_index('m').is_some(), "{name}");
            // and its own letters are still found
            assert!(face.glyph_index('A').or(face.glyph_index('}')).is_some(), "{name}");
        }
    }
}
