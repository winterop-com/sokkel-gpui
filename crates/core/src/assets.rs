//! The fonts and icons of the library, compiled into the program.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::OnceLock;

use gpui::{App, AssetSource, SharedString};

const LUCIDE: &str = include_str!("../assets/lucide.tsv");

fn icons() -> &'static BTreeMap<&'static str, &'static str> {
    static ICONS: OnceLock<BTreeMap<&str, &str>> = OnceLock::new();
    ICONS.get_or_init(|| LUCIDE.lines().filter_map(|line| line.split_once('\t')).collect())
}

/// A Lucide icon's name and the shapes inside its svg, for its own name or one it had before.
pub(crate) fn lucide(name: &str) -> Option<(&'static str, &'static str)> {
    let (name, shapes) = icons().get_key_value(name)?;
    match shapes.strip_prefix('=') {
        Some(renamed) => icons().get_key_value(renamed).map(|(name, shapes)| (*name, *shapes)),
        None => Some((name, shapes)),
    }
}

/// The icons of the library, as an asset source for gpui. An app with its own assets puts them
/// first: `Assets::with(MyAssets)`.
pub struct Assets<S = ()>(S);

impl Assets {
    pub fn new() -> Self {
        Self(())
    }
}

impl Default for Assets {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: AssetSource> Assets<S> {
    pub fn with(source: S) -> Self {
        Self(source)
    }
}

impl<S: AssetSource> AssetSource for Assets<S> {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        // the two files gpui takes the faces of words in an svg from, each with every cut of ours
        match path {
            "fonts/ibm-plex-sans/IBMPlexSans-Regular.ttf" => {
                return Ok(Some(Cow::Owned(collection(&[
                    include_bytes!("../assets/fonts/SokkelSans-400.ttf"),
                    include_bytes!("../assets/fonts/SokkelSans-450.ttf"),
                    include_bytes!("../assets/fonts/SokkelSans-500.ttf"),
                    include_bytes!("../assets/fonts/SokkelSans-600.ttf"),
                ]))));
            }
            "fonts/lilex/Lilex-Regular.ttf" => {
                return Ok(Some(Cow::Owned(collection(&[
                    include_bytes!("../assets/fonts/SokkelMono-400.ttf"),
                    include_bytes!("../assets/fonts/SokkelMono-500.ttf"),
                    include_bytes!("../assets/fonts/SokkelMono-600.ttf"),
                ]))));
            }
            _ => {}
        }
        let ours = path
            .strip_prefix("sokkel/")
            .and_then(|p| p.strip_suffix(".svg"))
            .and_then(|p| p.split_once('/'));
        let Some((kind, name)) = ours else {
            return self.0.load(path);
        };
        let Some((_, shapes)) = lucide(name) else {
            return Ok(None);
        };
        let fill = if kind == "filled" { "#000" } else { "none" };
        let stroke = if kind == "thin" { 1.25 } else { 2.0 };
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="{fill}" stroke="#000" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round">{shapes}</svg>"##
        );
        Ok(Some(Cow::Owned(svg.into_bytes())))
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        self.0.list(path)
    }
}

pub(crate) fn add_fonts(cx: &App) {
    macro_rules! faces {
        ($($file:literal),* $(,)?) => {
            vec![$(Cow::Borrowed(include_bytes!(concat!("../assets/fonts/", $file)).as_slice())),*]
        };
    }
    let faces = faces![
        "SokkelSans-400.ttf",
        "SokkelSans-450.ttf",
        "SokkelSans-500.ttf",
        "SokkelSans-600.ttf",
        "SokkelSans-400-Italic.ttf",
        "SokkelSans-450-Italic.ttf",
        "SokkelSans-500-Italic.ttf",
        "SokkelSans-600-Italic.ttf",
        "SokkelMono-400.ttf",
        "SokkelMono-500.ttf",
        "SokkelMono-600.ttf",
        "SokkelMono-400-Italic.ttf",
        "SokkelMono-500-Italic.ttf",
        "SokkelMono-600-Italic.ttf",
    ];
    let mut faces = faces;
    faces.extend(SMALLER.map(|(face, from, to, em)| Cow::Owned(smaller(face, from, to, em))));
    faces.extend(editor_faces().map(Cow::Owned));
    cx.text_system().add_fonts(faces).expect("the library's own fonts load");
}

/// The faces that stand smaller than the size they are asked for, since gpui sets one size for a
/// whole text: code among words at 0.872 and 0.95 of their size, as `Tokens::mono_scale` has it.
const SMALLER: [(&[u8], &str, &str, u16); 8] = [
    (
        include_bytes!("../assets/fonts/SokkelMono-400.ttf"),
        "Mono",
        "Mo87",
        1147,
    ),
    (
        include_bytes!("../assets/fonts/SokkelMono-500.ttf"),
        "Mono",
        "Mo87",
        1147,
    ),
    (
        include_bytes!("../assets/fonts/SokkelMono-600.ttf"),
        "Mono",
        "Mo87",
        1147,
    ),
    (
        include_bytes!("../assets/fonts/SokkelMono-400.ttf"),
        "Mono",
        "Mo95",
        1053,
    ),
    (
        include_bytes!("../assets/fonts/SokkelMono-500.ttf"),
        "Mono",
        "Mo95",
        1053,
    ),
    (
        include_bytes!("../assets/fonts/SokkelMono-600.ttf"),
        "Mono",
        "Mo95",
        1053,
    ),
    (
        include_bytes!("../assets/fonts/SokkelSans-400.ttf"),
        "Sans",
        "Sa75",
        1333,
    ),
    // only for its space, to hold the room of a formula among words
    (
        include_bytes!("../assets/fonts/SokkelMono-400.ttf"),
        "Mono",
        "Mo04",
        16000,
    ),
];

/// The faces in one font file, a TrueType collection.
fn collection(faces: &[&[u8]]) -> Vec<u8> {
    let mut out = [b"ttcf".as_slice(), &[0, 1, 0, 0], &(faces.len() as u32).to_be_bytes()].concat();
    let starts = out.len();
    out.resize(starts + 4 * faces.len(), 0);
    for (i, face) in faces.iter().enumerate() {
        out.resize(out.len().next_multiple_of(4), 0);
        let start = out.len();
        out[starts + 4 * i..][..4].copy_from_slice(&(start as u32).to_be_bytes());
        out.extend_from_slice(face);
        // a table's place counts from the file's start
        let tables = usize::from(u16::from_be_bytes([face[4], face[5]]));
        for at in (0..tables).map(|n| 12 + n * 16 + 8) {
            let place = u32::from_be_bytes([face[at], face[at + 1], face[at + 2], face[at + 3]]);
            out[start + at..][..4].copy_from_slice(&(place + start as u32).to_be_bytes());
        }
    }
    out
}

/// A face under another name of the same length, its glyphs smaller by a larger em.
fn smaller(face: &[u8], from: &str, to: &str, em: u16) -> Vec<u8> {
    renamed(face, &[(from, to)], (b"head", 18, em))
}

/// The code face's cuts and slants as one family, [`EDITOR`], each under the weight it has: for the
/// text of an editor, which gpui sets in one family and marks up by weight and slant alone.
fn editor_faces() -> [Vec<u8>; 6] {
    [
        (include_bytes!("../assets/fonts/SokkelMono-400.ttf").as_slice(), 400),
        (include_bytes!("../assets/fonts/SokkelMono-500.ttf"), 500),
        (include_bytes!("../assets/fonts/SokkelMono-600.ttf"), 600),
        (include_bytes!("../assets/fonts/SokkelMono-400-Italic.ttf"), 400),
        (include_bytes!("../assets/fonts/SokkelMono-500-Italic.ttf"), 500),
        (include_bytes!("../assets/fonts/SokkelMono-600-Italic.ttf"), 600),
    ]
    .map(|(face, weight)| {
        let family = format!("Mono {weight}");
        // the name each face is told apart by keeps its weight
        let (own, ours) = (format!("Mono{weight}"), format!("MonE{weight}"));
        renamed(face, &[(&family, "Mono All"), (&own, &ours)], (b"OS/2", 4, weight))
    })
}

/// The family of [`editor_faces`].
pub(crate) const EDITOR: &str = "Sokkel Mono All";

/// A face with these words of its names changed for others as long, and one number in a table.
fn renamed(face: &[u8], names: &[(&str, &str)], (tag, place, number): (&[u8; 4], usize, u16)) -> Vec<u8> {
    let mut out = face.to_vec();
    let u16_at = |at: usize| usize::from(u16::from_be_bytes([face[at], face[at + 1]]));
    let u32_at = |at: usize| (u16_at(at) << 16) | u16_at(at + 2);
    for table in (0..u16_at(4)).map(|n| 12 + n * 16) {
        let (start, length) = (u32_at(table + 8), u32_at(table + 12));
        let kind = &face[table..table + 4];
        if kind == tag {
            out[start + place..][..2].copy_from_slice(&number.to_be_bytes());
        }
        if kind == b"name" {
            let wide = |s: &str| s.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
            for (from, to) in names.iter().flat_map(|(from, to)| {
                [
                    (from.as_bytes().to_vec(), to.as_bytes().to_vec()),
                    (wide(from), wide(to)),
                ]
            }) {
                for at in start..=start + length - from.len() {
                    if face[at..at + from.len()] == from[..] {
                        out[at..at + to.len()].copy_from_slice(&to);
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_constant_has_its_shapes() {
        let source = include_str!("icons.rs");
        let names = source
            .lines()
            .filter_map(|l| l.split_once("lucide(\"")?.1.split_once('"').map(|(n, _)| n));
        let mut count = 0;
        for name in names {
            assert!(lucide(name).is_some(), "{name}");
            count += 1;
        }
        assert!(count > 1500);
    }
}
