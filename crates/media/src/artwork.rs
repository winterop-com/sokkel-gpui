//! The cover of a record: a picture from the app, or a drawn cover in the hues of the theme. A
//! drawn cover is a gradient between two hues with one motif on top. It comes from a stable seed.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{App, Bounds, Global, ImageSource, Pixels, RenderImage, Window, canvas, div, prelude::*, px, size};
use sokkel_gpui::{Outline, Tokens, hex, ring, tokens};

use crate::picture::{aspect_of, frame, loaded};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArtworkMotif {
    Sun,
    Rings,
    Bands,
    Dots,
    Wave,
    Peaks,
}

impl ArtworkMotif {
    pub const ALL: [Self; 6] = [Self::Sun, Self::Rings, Self::Bands, Self::Dots, Self::Wave, Self::Peaks];
}

/// The hues of a drawn cover. Each is a token, so a theme can change it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArtworkHue {
    Blue,
    Teal,
    Green,
    Jade,
    Violet,
    Pink,
    Amber,
    Coral,
}

impl ArtworkHue {
    pub const ALL: [Self; 8] = [
        Self::Blue,
        Self::Teal,
        Self::Green,
        Self::Jade,
        Self::Violet,
        Self::Pink,
        Self::Amber,
        Self::Coral,
    ];

    /// The color token of the hue.
    pub fn token(self) -> &'static str {
        match self {
            Self::Blue => "kind-blue",
            Self::Teal => "kind-teal",
            Self::Green => "kind-green",
            Self::Jade => "kind-jade",
            Self::Violet => "kind-violet",
            Self::Pink => "kind-pink",
            Self::Amber => "chart-4",
            Self::Coral => "chart-5",
        }
    }
}

/// A drawn cover: a motif on top of a gradient from one hue to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ArtworkCover {
    pub motif: ArtworkMotif,
    pub from: ArtworkHue,
    pub to: ArtworkHue,
}

/// Changes a string into a number, which is the same in every build and on the web. It is FNV-1a
/// over the UTF-16 units, then mixed so that every bit depends on every character.
pub fn seed_hash(seed: &str) -> u32 {
    let mut hash = seed.encode_utf16().fold(0x811c_9dc5_u32, |hash, unit| {
        (hash ^ u32::from(unit)).wrapping_mul(0x0100_0193)
    });
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x85eb_ca6b);
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(0xc2b2_ae35);
    hash ^ (hash >> 16)
}

/// The cover for a seed. Its two hues are always different.
pub fn cover_for(seed: &str) -> ArtworkCover {
    let hash = seed_hash(seed);
    let hues = ArtworkHue::ALL.len() as u32;
    let first = (hash >> 8) % hues;
    let second = (first + 1 + (hash >> 16) % (hues - 1)) % hues;
    ArtworkCover {
        motif: ArtworkMotif::ALL[hash as usize % ArtworkMotif::ALL.len()],
        from: ArtworkHue::ALL[first as usize],
        to: ArtworkHue::ALL[second as usize],
    }
}

/// The motif's shapes in a frame `width` wide and 100 tall.
fn motif(motif: ArtworkMotif, width: f32, light: &str, dark: &str) -> String {
    let middle = width / 2.0;
    match motif {
        ArtworkMotif::Sun => format!(
            r#"<circle cx="{}" cy="36" r="16" fill="{light}" opacity="0.5"/>
<path d="M0 74 28 56 50 66 74 48 {width} 64V100H0Z" fill="{dark}" opacity="0.18"/>
<path d="M0 86 34 72 62 80 {width} 70V100H0Z" fill="{dark}" opacity="0.16"/>"#,
            middle + 18.0
        ),
        ArtworkMotif::Rings => (0..5)
            .map(|nth| {
                let (r, opacity) = (10 + nth * 10, 0.5 - nth as f32 * 0.08);
                format!(
                    r#"<circle cx="{middle}" cy="50" r="{r}" fill="none" stroke="{light}" stroke-width="3" opacity="{opacity}"/>"#
                )
            })
            .collect(),
        ArtworkMotif::Bands => (0..5)
            .map(|nth| {
                let (y, opacity) = (18 + nth * 14, 0.14 + nth as f32 * 0.07);
                format!(r#"<path d="M0 {y}H{width}v6H0Z" fill="{light}" opacity="{opacity}"/>"#)
            })
            .collect(),
        ArtworkMotif::Dots => (0..36)
            .map(|nth| {
                let (column, row) = (nth % 6, nth / 6);
                let (x, y) = (middle - 40.0 + column as f32 * 16.0, 10 + row * 16);
                let r = 1.5 + ((column + row) % 4) as f32 * 0.9;
                format!(r#"<circle cx="{x}" cy="{y}" r="{r}" fill="{light}" opacity="0.55"/>"#)
            })
            .collect(),
        ArtworkMotif::Wave => (0..3)
            .map(|nth| {
                let (y, opacity) = (38 + nth * 14, 0.6 - nth as f32 * 0.15);
                let (turn, end) = (width * 0.25, width + 4.0);
                format!(
                    r#"<path d="M-4 {y}Q{turn} {} {middle} {y}T{end} {y}" fill="none" stroke="{light}" stroke-width="3" opacity="{opacity}"/>"#,
                    y - 14
                )
            })
            .collect(),
        ArtworkMotif::Peaks => {
            let at = |x: f32| middle + x;
            format!(
                r#"<path d="M0 100 {} 30 {} 62 {} 42 {width} 100Z" fill="{dark}" opacity="0.22"/>
<path d="M{} 30 {} 41 {} 39Z" fill="{light}" opacity="0.7"/>
<circle cx="{}" cy="22" r="5" fill="{light}" opacity="0.6"/>"#,
                at(-20.0),
                at(4.0),
                at(24.0),
                at(-20.0),
                at(-11.0),
                at(-27.0),
                at(-26.0)
            )
        }
    }
}

fn svg(cover: ArtworkCover, width: f32, t: &Tokens) -> String {
    let ink = |key: &str| hex(t.color(key));
    let shapes = motif(cover.motif, width, &ink("terminal-foreground"), &ink("terminal"));
    let (from, to) = (ink(cover.from.token()), ink(cover.to.token()));
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="100" viewBox="0 0 {width} 100">
<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{from}"/><stop offset="1" stop-color="{to}"/></linearGradient></defs>
<path d="M0 0H{width}V100H0Z" fill="url(#g)"/>{shapes}</svg>"#
    )
}

/// The covers drawn so far, by what they show, the svg's colors in it, and how many pixels wide.
#[derive(Default)]
struct Covers {
    drawn: HashMap<(String, i32), Arc<RenderImage>>,
    bytes: usize,
}

impl Global for Covers {}

/// How much the covers kept may take; more, and the store starts over.
const KEPT: usize = 128 * 1024 * 1024;

/// The widths covers are drawn at. One is drawn at the next of these and scaled down, so that a
/// window dragged wider does not draw every cover anew at each step.
const WIDTHS: [i32; 6] = [48, 96, 192, 384, 768, 1536];

fn width_drawn(wanted: f32) -> i32 {
    let fits = WIDTHS.into_iter().find(|width| *width as f32 >= wanted);
    fits.unwrap_or(WIDTHS[WIDTHS.len() - 1])
}

fn drawn(svg: String, width: i32, window: &mut Window, cx: &mut App) -> Option<Arc<RenderImage>> {
    let key = (svg, width);
    if let Some(image) = cx.default_global::<Covers>().drawn.get(&key) {
        return Some(image.clone());
    }
    let renderer = cx.svg_renderer();
    let parsed = renderer.parse_svg(key.0.as_bytes()).ok()?;
    let side = size(width.into(), width.into());
    let image = renderer.render_parsed(&parsed, gpui::SvgSize::Size(side)).ok()?;
    let taken = image.size(0);
    let bytes = (taken.width.0 * taken.height.0 * 4).max(0) as usize;
    let covers = cx.global_mut::<Covers>();
    let old = match covers.bytes + bytes > KEPT {
        true => std::mem::take(covers).drawn,
        false => HashMap::new(),
    };
    covers.bytes += bytes;
    covers.drawn.insert(key, image.clone());
    for image in old.into_values() {
        cx.drop_image(image, Some(window));
    }
    Some(image)
}

/// A cover that fills its box. If the shapes are different, the cover is cut to the box.
#[derive(Clone, IntoElement)]
pub struct Artwork {
    cover: ArtworkCover,
    picture: Option<ImageSource>,
    wide: bool,
    radius: Pixels,
    framed: bool,
}

impl Artwork {
    /// The drawn cover for `seed`, such as the id of the record.
    pub fn new(seed: &str) -> Self {
        Self::of(cover_for(seed))
    }

    /// The given drawn cover.
    pub fn of(cover: ArtworkCover) -> Self {
        Self {
            cover,
            picture: None,
            wide: false,
            radius: px(0.0),
            framed: false,
        }
    }

    /// The record's own picture, in place of a drawn cover.
    pub fn picture(source: impl Into<ImageSource>) -> Self {
        let mut artwork = Self::new("");
        artwork.picture = Some(source.into());
        artwork
    }

    /// Draws the cover for a wide frame, such as that of a video, and not for a square.
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    pub fn rounded(mut self, radius: Pixels) -> Self {
        self.radius = radius;
        self
    }

    /// Gives the cover the corners of a surface and a border, for a cover directly on a page.
    pub fn framed(mut self) -> Self {
        self.framed = true;
        self
    }
}

/// Where a picture of this shape stands when it covers all of `room`.
fn covering(room: Bounds<Pixels>, aspect: f32) -> Bounds<Pixels> {
    let width = room.size.width.max(room.size.height * aspect);
    Bounds::centered_at(room.center(), size(width, width / aspect))
}

impl RenderOnce for Artwork {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let radius = if self.framed { t.radius("surface") } else { self.radius };
        let edge = Outline {
            color: t.color("border"),
            width: px(1.0),
            offset: px(0.0),
        };
        let shown = match &self.picture {
            Some(source) => loaded(source, window, cx).map(|image| {
                let aspect = aspect_of(&image);
                frame(image, radius, move |room| covering(room, aspect)).into_any_element()
            }),
            None => {
                let width = if self.wide { 160.0 } else { 100.0 };
                let svg = svg(self.cover, width, &t);
                let cover = canvas(
                    move |room, window, cx| {
                        let whole = covering(room, width / 100.0);
                        let pixels = f32::from(whole.size.width) * window.scale_factor();
                        Some((whole, drawn(svg, width_drawn(pixels), window, cx)?))
                    },
                    move |room, cover, window, _| {
                        if let Some((whole, image)) = cover {
                            window.paint_image(room, whole, radius.into(), image, 0, false).ok();
                        }
                    },
                );
                Some(cover.absolute().inset_0().into_any_element())
            }
        };
        div()
            .relative()
            .size_full()
            .children(shown)
            .when(self.framed, |c| c.child(ring(edge, radius, px(0.0))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_are_drawn_at_a_few_widths() {
        let widths: Vec<_> = (1..1500).map(|wanted| width_drawn(wanted as f32)).collect();
        assert!(widths.iter().zip(1..).all(|(width, wanted)| *width >= wanted));
        assert!(widths.iter().collect::<std::collections::HashSet<_>>().len() <= WIDTHS.len());
        assert_eq!(width_drawn(f32::INFINITY), 1536);
    }

    #[test]
    fn a_seed_always_wears_the_same_cover() {
        assert_eq!(seed_hash("harbor"), seed_hash("harbor"));
        assert_eq!(cover_for("harbor"), cover_for("harbor"));
        assert_ne!(seed_hash("harbor"), seed_hash("juniper"));
    }

    #[test]
    fn the_two_hues_of_a_cover_differ_and_seeds_reach_every_motif() {
        let covers: Vec<_> = (0..200).map(|nth| cover_for(&format!("record-{nth}"))).collect();
        assert!(covers.iter().all(|cover| cover.from != cover.to));
        assert!(
            ArtworkMotif::ALL
                .iter()
                .all(|motif| covers.iter().any(|cover| cover.motif == *motif))
        );
    }
}
