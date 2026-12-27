//! The tokens of sokkel-ui, as resolved by sokkel-design (`tokens/tokens.resolved.json`, which
//! `make tokens` copies), and the appearance that an app chooses from them.
//!
//! An app contains them compressed, in `tokens/tokens.packed`. The paints of a theme in a scheme are a
//! block of their own there, which is read when the app first draws them (`scripts/design.ts`).

use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

use flate2::read::ZlibDecoder;
use gpui::{BoxShadow, Hsla, Pixels, Rgba, point, px};
use serde::{Deserialize, Serialize};

const PACKED: &[u8] = include_bytes!("../tokens/tokens.packed");

#[derive(Deserialize)]
struct Source {
    default: Defaults,
    themes: serde_json::Map<String, serde_json::Value>,
    density: HashMap<String, HashMap<String, f32>>,
    #[serde(default, rename = "textSize")]
    text_size: serde_json::Map<String, serde_json::Value>,
    /// Theme, then `light` or `dark`, then the start and the length of the block with the paints.
    paints: HashMap<String, HashMap<String, (usize, usize)>>,
}

#[derive(Deserialize)]
struct Defaults {
    theme: String,
    density: String,
    #[serde(default, rename = "textSize")]
    text_size: String,
}

#[derive(Deserialize)]
struct ThemeSource {
    label: String,
    #[serde(default)]
    description: Option<String>,
    light: SchemeSource,
    dark: SchemeSource,
}

#[derive(Deserialize)]
struct SchemeSource {
    colors: serde_json::Map<String, serde_json::Value>,
    lengths: serde_json::Map<String, serde_json::Value>,
    numbers: HashMap<String, f32>,
    words: HashMap<String, String>,
    text: HashMap<String, TextSpec>,
    #[serde(default, rename = "textSizes")]
    text_sizes: HashMap<String, HashMap<String, TextSpec>>,
    #[serde(default)]
    elevations: HashMap<String, Vec<Layer>>,
    #[serde(default)]
    durations: HashMap<String, f32>,
    #[serde(default)]
    easings: HashMap<String, [f32; 4]>,
}

/// One layer of a box shadow.
#[derive(Clone, Debug, Deserialize)]
struct Layer {
    x: f32,
    y: f32,
    blur: f32,
    spread: f32,
    color: String,
}

/// The values of a text role in the tokens: size and line height in px, weight, and tracking in em.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextSpec {
    pub size: f32,
    pub line_height: f32,
    pub weight: f32,
    pub tracking: f32,
}

/// A theme, as in a theme picker.
#[derive(Clone, Debug)]
pub struct ThemeInfo {
    pub name: String,
    pub label: String,
    pub description: Option<String>,
}

struct Catalog {
    default: Defaults,
    text_sizes: Vec<String>,
    themes: Vec<(ThemeInfo, ThemeSource)>,
    density: HashMap<String, HashMap<String, f32>>,
    /// Theme, then `light` or `dark`.
    paints: HashMap<String, HashMap<String, Block>>,
}

/// The paints of one theme in one scheme, by key. They are read at their first use.
struct Block {
    packed: &'static [u8],
    paints: OnceLock<HashMap<String, Paint>>,
}

impl Block {
    fn paints(&self) -> &HashMap<String, Paint> {
        self.paints.get_or_init(|| {
            let keys: HashMap<String, serde_json::Value> = unpack(self.packed);
            keys.into_iter()
                .map(|(key, value)| (key, Paint::read(&value)))
                .collect()
        })
    }
}

/// The value of one block of [`PACKED`].
fn unpack<T: serde::de::DeserializeOwned>(block: &[u8]) -> T {
    let mut text = Vec::new();
    ZlibDecoder::new(block)
        .read_to_end(&mut text)
        .expect("a block of tokens.packed is whole");
    serde_json::from_slice(&text).expect("a block of tokens.packed is valid")
}

/// The focus outline of a part: its color, its width and its distance from the box. A negative
/// distance puts it inside the box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outline {
    pub color: Hsla,
    pub width: Pixels,
    pub offset: Pixels,
}

/// The colors of a part in one state, as resolved by sokkel-design. A field that comes from the
/// area around the part (`inherit`) is `None`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Paint {
    pub ground: Option<Hsla>,
    pub edge: Option<Hsla>,
    pub ink: Option<Hsla>,
    /// The color of a line in the part, such as the line below the section of a panel.
    pub rule: Option<Hsla>,
    /// The color of a small mark in the part, such as the dot of an alert.
    pub mark: Option<Hsla>,
    pub placeholder: Option<Hsla>,
    /// The color of a light tint on top of the background.
    pub overlay: Option<Hsla>,
    pub outline: Option<Outline>,
    /// The ring of an invalid part: its color and width.
    pub ring: Option<(Hsla, Pixels)>,
    pub opacity: Option<f32>,
}

impl Paint {
    /// The ring as an outline laid right on the edge, for [`crate::ring`].
    pub(crate) fn ring_outline(&self) -> Option<Outline> {
        self.ring.map(|(color, width)| Outline {
            color,
            width,
            offset: gpui::px(0.0),
        })
    }

    fn read(value: &serde_json::Value) -> Self {
        let color = |key: &str| value.get(key).and_then(|v| v.as_str()).and_then(parse_hex);
        let number = |v: &serde_json::Value, key: &str| v.get(key).and_then(|n| n.as_f64()).map(|n| n as f32);
        let outline = value.get("outline").and_then(|o| {
            let offset = number(o, "offset").unwrap_or(0.0);
            Some(Outline {
                color: parse_hex(o.get("color")?.as_str()?)?,
                width: px(number(o, "width")?),
                offset: px(if o.get("inset").is_some() { -offset } else { offset }),
            })
        });
        let ring = value
            .get("ring")
            .and_then(|r| Some((parse_hex(r.get("color")?.as_str()?)?, px(number(r, "width")?))));
        Self {
            ground: color("ground"),
            edge: color("edge"),
            ink: color("ink"),
            rule: color("rule"),
            mark: color("mark"),
            placeholder: color("placeholder"),
            overlay: color("overlay"),
            outline,
            ring,
            opacity: number(value, "opacity"),
        }
    }
}

fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let (length, blocks) = PACKED.split_first_chunk().expect("tokens.packed has its first length");
        let (first, rest) = blocks.split_at(u32::from_le_bytes(*length) as usize);
        let source: Source = unpack(first);
        let themes = source
            .themes
            .into_iter()
            .map(|(name, value)| {
                let theme: ThemeSource = serde_json::from_value(value).expect("a resolved theme is valid");
                let info = ThemeInfo {
                    name,
                    label: theme.label.clone(),
                    description: theme.description.clone(),
                };
                (info, theme)
            })
            .collect();
        let block = |(start, length): (usize, usize)| Block {
            packed: &rest[start..start + length],
            paints: OnceLock::new(),
        };
        Catalog {
            default: source.default,
            text_sizes: source.text_size.keys().cloned().collect(),
            themes,
            density: source.density,
            paints: source
                .paints
                .into_iter()
                .map(|(theme, schemes)| (theme, schemes.into_iter().map(|(s, place)| (s, block(place))).collect()))
                .collect(),
        }
    })
}

/// All themes, in the order of the tokens. The base theme is first.
pub fn themes() -> impl Iterator<Item = &'static ThemeInfo> {
    catalog().themes.iter().map(|(info, _)| info)
}

/// All density levels. The default is first.
pub fn densities() -> Vec<&'static str> {
    let mut levels: Vec<&str> = catalog().density.keys().map(String::as_str).collect();
    levels.sort_by_key(|level| (*level != catalog().default.density, *level));
    levels
}

/// All text sizes, with the smallest first. The user can choose one in Settings.
pub fn text_sizes() -> Vec<&'static str> {
    catalog().text_sizes.iter().map(String::as_str).collect()
}

/// A sample of a theme in its own colors, with no effect from the theme of the page. It has the
/// background and the border, with the text color, the accent and the third chart color as dots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swatch {
    pub ground: Hsla,
    pub edge: Hsla,
    pub dots: [Hsla; 3],
}

/// The sample of the theme with the name `name`. It is `None` for a theme that is not in the
/// tokens.
pub fn swatch(name: &str, dark: bool) -> Option<Swatch> {
    let (_, theme) = catalog().themes.iter().find(|(info, _)| info.name == name)?;
    let scheme = if dark { &theme.dark } else { &theme.light };
    let color = |key: &str| scheme.colors.get(key).and_then(|v| v.as_str()).and_then(parse_hex);
    Some(Swatch {
        ground: color("background")?,
        edge: color("border")?,
        dots: [color("foreground")?, color("primary")?, color("chart-3")?],
    })
}

/// Light, dark, or the scheme of the system.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Scheme {
    Light,
    Dark,
    #[default]
    System,
}

/// Whether parts move when they open and change: as set in the system, always, or never.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Motion {
    #[default]
    System,
    On,
    Off,
}

fn default_text_size() -> String {
    catalog().default.text_size.clone()
}

/// The choices of an app, as in `ThemeSettings` of sokkel-ui.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Appearance {
    pub theme: String,
    pub scheme: Scheme,
    pub density: String,
    /// The text size from the md width up. A phone uses the sizes of the theme.
    #[serde(default = "default_text_size")]
    pub text_size: String,
    #[serde(default)]
    pub motion: Motion,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: catalog().default.theme.clone(),
            scheme: Scheme::System,
            density: catalog().default.density.clone(),
            text_size: default_text_size(),
            motion: Motion::System,
        }
    }
}

/// One theme in one scheme, at one density and text size, with every value ready to draw.
#[derive(Debug)]
pub struct Tokens {
    pub theme: String,
    pub dark: bool,
    /// Whether the window is narrower than `breakpoint-md`. Press targets then grow to the height
    /// of a touch target, and text keeps the sizes of the theme.
    pub phone: bool,
    pub density_level: String,
    /// The scale of all parts here, relative to the tokens. [`crate::zoomed`] sets it.
    pub zoom: f32,
    colors: HashMap<String, Hsla>,
    lengths: HashMap<String, f32>,
    color_order: Vec<String>,
    length_order: Vec<String>,
    numbers: HashMap<String, f32>,
    words: HashMap<String, String>,
    text: HashMap<String, TextSpec>,
    density: HashMap<String, f32>,
    elevations: HashMap<String, Vec<BoxShadow>>,
    durations: HashMap<String, f32>,
    easings: HashMap<String, [f32; 4]>,
    paints: &'static HashMap<String, Paint>,
}

impl Tokens {
    /// The tokens of an appearance. Set `phone` below the md width. For an unknown theme, density
    /// or text size, it uses the default. `system_dark` is the scheme for `Scheme::System`.
    pub fn resolve(appearance: &Appearance, system_dark: bool, phone: bool) -> Self {
        let catalog = catalog();
        let find = |name: &str| catalog.themes.iter().find(|(info, _)| info.name == name);
        let (info, theme) = find(&appearance.theme)
            .or_else(|| find(&catalog.default.theme))
            .expect("the tokens have their default theme");
        let dark = match appearance.scheme {
            Scheme::Light => false,
            Scheme::Dark => true,
            Scheme::System => system_dark,
        };
        let scheme = if dark { &theme.dark } else { &theme.light };
        let level = if catalog.density.contains_key(&appearance.density) {
            &appearance.density
        } else {
            &catalog.default.density
        };
        let text = [&appearance.text_size, &catalog.default.text_size]
            .into_iter()
            .filter(|_| !phone)
            .find_map(|size| scheme.text_sizes.get(size))
            .unwrap_or(&scheme.text);
        Self {
            theme: info.name.clone(),
            dark,
            phone,
            density_level: level.clone(),
            zoom: 1.0,
            colors: scheme
                .colors
                .iter()
                .map(|(key, value)| (key.clone(), token_hex(value.as_str().expect("a hex color"))))
                .collect(),
            lengths: scheme
                .lengths
                .iter()
                .map(|(key, value)| (key.clone(), value.as_f64().expect("a length") as f32))
                .collect(),
            color_order: scheme.colors.keys().cloned().collect(),
            length_order: scheme.lengths.keys().cloned().collect(),
            numbers: scheme.numbers.clone(),
            words: scheme.words.clone(),
            text: text.clone(),
            density: catalog.density[level].clone(),
            elevations: scheme
                .elevations
                .iter()
                .map(|(key, layers)| {
                    let shadows = layers.iter().map(|l| BoxShadow {
                        color: token_hex(&l.color),
                        offset: point(px(l.x), px(l.y)),
                        blur_radius: px(l.blur),
                        spread_radius: px(l.spread),
                        inset: false,
                    });
                    (key.clone(), shadows.collect())
                })
                .collect(),
            durations: scheme.durations.clone(),
            easings: scheme.easings.clone(),
            paints: catalog.paints[&info.name][if dark { "dark" } else { "light" }].paints(),
        }
    }

    /// The same with its text, its heights and its spaces `by` times as large. What the web writes in
    /// pixels stays: corners, rings, scrollbars, the window's own strips and a finger's reach.
    pub(crate) fn zoomed(mut self, by: f32) -> Self {
        const STAY: [&str; 6] = ["radius", "ring", "scrollbar", "shell", "traffic-lights", "finger"];
        self.zoom = by;
        for (key, length) in &mut self.lengths {
            if !key.starts_with("breakpoint") && !STAY.iter().any(|stays| key.contains(stays)) {
                *length *= by;
            }
        }
        self.density.values_mut().for_each(|length| *length *= by);
        for spec in self.text.values_mut() {
            (spec.size, spec.line_height) = (spec.size * by, spec.line_height * by);
        }
        self
    }

    /// A length of a part itself, such as the space between two of its pieces. It has the same
    /// scale as the text around it.
    pub fn px(&self, length: f32) -> Pixels {
        px(length * self.zoom)
    }

    pub fn compact(&self) -> bool {
        self.density_level == "compact"
    }

    /// A color token, such as `primary` or `muted-foreground`.
    #[track_caller]
    pub fn color(&self, key: &str) -> Hsla {
        *self
            .colors
            .get(key)
            .unwrap_or_else(|| panic!("no color token `{key}` in {}", self.theme))
    }

    /// A color token. It is `None` when the theme does not set it, and the part then keeps its
    /// previous color.
    pub fn try_color(&self, key: &str) -> Option<Hsla> {
        self.colors.get(key).copied()
    }

    /// A color token at a share of its alpha, as `bg-primary/15` in Tailwind.
    #[track_caller]
    pub fn color_at(&self, key: &str, alpha: f32) -> Hsla {
        self.color(key).opacity(alpha)
    }

    /// All color tokens by name, in the order of the tokens.
    pub fn colors(&self) -> impl Iterator<Item = (&str, Hsla)> {
        self.color_order.iter().map(|key| (key.as_str(), self.colors[key]))
    }

    /// All length tokens by name, in the order of the tokens.
    pub fn lengths(&self) -> impl Iterator<Item = (&str, f32)> {
        self.length_order.iter().map(|key| (key.as_str(), self.lengths[key]))
    }

    /// All lengths that the density level sets, with the smallest first.
    pub fn density_lengths(&self) -> Vec<(&str, f32)> {
        let mut lengths: Vec<_> = self.density.iter().map(|(key, value)| (key.as_str(), *value)).collect();
        lengths.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(b.0)));
        lengths
    }

    /// A length token, such as `focus-ring-width` or `spacing-finger`.
    #[track_caller]
    pub fn length(&self, key: &str) -> Pixels {
        px(*self
            .lengths
            .get(key)
            .unwrap_or_else(|| panic!("no length token `{key}` in {}", self.theme)))
    }

    /// A corner by its role: `control`, `surface`, `chip`, `thumb` and the other `radius-*` tokens.
    #[track_caller]
    pub fn radius(&self, role: &str) -> Pixels {
        self.length(&format!("radius-{role}"))
    }

    /// A density length, such as `control` or `row`.
    #[track_caller]
    pub fn density(&self, key: &str) -> Pixels {
        px(*self
            .density
            .get(key)
            .unwrap_or_else(|| panic!("no density token `{key}`")))
    }

    /// The height of a press target: `height`, or the height of a touch target below the md width.
    pub fn target(&self, height: Pixels) -> Pixels {
        if self.phone {
            height.max(self.length("spacing-finger"))
        } else {
            height
        }
    }

    /// The paint of a part in a state: `button.outline.hover.container`.
    #[track_caller]
    pub fn paint(&self, key: &str) -> Paint {
        self.try_paint(key)
            .unwrap_or_else(|| panic!("no paint `{key}` in sokkel-design"))
    }

    pub fn try_paint(&self, key: &str) -> Option<Paint> {
        self.paints.get(key).copied()
    }

    pub fn paint_keys(&self) -> impl Iterator<Item = &str> {
        self.paints.keys().map(String::as_str)
    }

    /// A duration token in milliseconds, such as `motion-base`.
    #[track_caller]
    pub fn duration(&self, key: &str) -> std::time::Duration {
        let ms = self
            .durations
            .get(key)
            .unwrap_or_else(|| panic!("no duration token `{key}`"));
        std::time::Duration::from_micros((ms * 1000.0) as u64)
    }

    /// An easing token as the control points of a CSS `cubic-bezier`, such as `motion-ease`.
    pub fn easing(&self, key: &str) -> Option<[f32; 4]> {
        self.easings.get(key).copied()
    }

    /// A plain number token, such as `disabled-opacity`.
    #[track_caller]
    pub fn number(&self, key: &str) -> f32 {
        self.try_number(key)
            .unwrap_or_else(|| panic!("no number token `{key}`"))
    }

    pub fn try_number(&self, key: &str) -> Option<f32> {
        self.numbers.get(key).copied()
    }

    /// A word token, such as `typeface-sans` or `table-head-transform`.
    pub fn word(&self, key: &str) -> Option<&str> {
        self.words.get(key).map(String::as_str)
    }

    /// A box shadow by its token, such as `elevation-pop`. It is empty when the theme does not have
    /// the token.
    pub fn elevation(&self, key: &str) -> Vec<BoxShadow> {
        self.elevations
            .get(&format!("elevation-{key}"))
            .cloned()
            .unwrap_or_default()
    }

    /// The values of a text role, such as `body` or `page-title`.
    #[track_caller]
    pub fn text(&self, role: &str) -> TextSpec {
        *self
            .text
            .get(role)
            .unwrap_or_else(|| panic!("no text role `{role}` in {}", self.theme))
    }
}

/// Mixes `share` of `a` with `b` in oklab, as `color-mix(in oklab, a share, b)`.
pub fn mix_oklab(a: Hsla, b: Hsla, share: f32) -> Hsla {
    fn lin(c: f32) -> f32 {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    fn gamma(c: f32) -> f32 {
        let c = c.clamp(0.0, 1.0);
        if c <= 0.003_130_8 {
            c * 12.92
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        }
    }
    let to = |c: Hsla| {
        let c = Rgba::from(c);
        let (r, g, b) = (lin(c.r), lin(c.g), lin(c.b));
        let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        [
            0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
            0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
        ]
    };
    let (x, y) = (to(a), to(b));
    let k = share.clamp(0.0, 1.0);
    let [l, aa, bb] = [0, 1, 2].map(|i| x[i] * k + y[i] * (1.0 - k));
    let l_ = (l + 0.396_337_78 * aa + 0.215_803_76 * bb).powi(3);
    let m_ = (l - 0.105_561_346 * aa - 0.063_854_17 * bb).powi(3);
    let s_ = (l - 0.089_484_18 * aa - 1.291_485_5 * bb).powi(3);
    Rgba {
        r: gamma(4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_),
        g: gamma(-1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_38 * s_),
        b: gamma(-0.004_196_086_3 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_),
        a: 1.0,
    }
    .into()
}

/// A color as `#rrggbb`, or `#rrggbbaa` when it is not opaque.
pub fn hex(color: Hsla) -> String {
    let c = Rgba::from(color);
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let mut out = format!("#{:02x}{:02x}{:02x}", byte(c.r), byte(c.g), byte(c.b));
    if byte(c.a) != 255 {
        out.push_str(&format!("{:02x}", byte(c.a)));
    }
    out
}

/// A color from `#rrggbb` or `#rrggbbaa`. It is `None` for any other text. For text from a user,
/// use [`crate::read_color`].
pub fn parse_hex(value: &str) -> Option<Hsla> {
    let digits = value.strip_prefix('#')?;
    if !matches!(digits.len(), 6 | 8) || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| Some(f32::from(u8::from_str_radix(digits.get(i..i + 2)?, 16).ok()?) / 255.0);
    let color = Rgba {
        r: byte(0)?,
        g: byte(2)?,
        b: byte(4)?,
        a: byte(6).unwrap_or(1.0),
    };
    Some(color.into())
}

/// A color out of the tokens' own file, which holds nothing else where a color stands.
fn token_hex(value: &str) -> Hsla {
    parse_hex(value).unwrap_or_else(|| panic!("`{value}` in the tokens is no color"))
}

#[cfg(test)]
mod used_keys;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_packed_tokens_are_those_of_the_json() {
        let json: serde_json::Value = serde_json::from_str(include_str!("../tokens/tokens.resolved.json")).unwrap();
        let (length, blocks) = PACKED.split_first_chunk().unwrap();
        let (first, _) = blocks.split_at(u32::from_le_bytes(*length) as usize);
        let first: serde_json::Map<String, serde_json::Value> = unpack(first);
        for (key, value) in json.as_object().unwrap() {
            match key.as_str() {
                "paints" => {}
                "paintSources" => assert!(!first.contains_key(key), "no app reads the sources of the paints"),
                _ => assert_eq!(first.get(key), Some(value), "{key}"),
            }
        }
        let paints = json["paints"].as_object().unwrap();
        assert_eq!(catalog().paints.len(), paints.len());
        for (theme, schemes) in paints {
            let schemes = schemes.as_object().unwrap();
            assert_eq!(catalog().paints[theme].len(), schemes.len(), "{theme}");
            for (scheme, keys) in schemes {
                let block: serde_json::Value = unpack(catalog().paints[theme][scheme].packed);
                assert_eq!(&block, keys, "{theme} {scheme}");
            }
        }
    }

    #[test]
    fn every_theme_resolves_in_both_schemes() {
        assert_eq!(themes().next().map(|t| t.name.as_str()), Some("tidevann"));
        for theme in themes() {
            for scheme in [Scheme::Light, Scheme::Dark] {
                let appearance = Appearance {
                    theme: theme.name.clone(),
                    scheme,
                    ..Default::default()
                };
                let tokens = Tokens::resolve(&appearance, false, false);
                assert_eq!(tokens.theme, theme.name);
                assert!(tokens.paint("button.default.rest.container").ground.is_some());
            }
        }
    }

    #[test]
    fn a_color_survives_the_round_trip() {
        for value in ["#006aa0", "#23333e2e", "#ffffff", "#0e1217"] {
            assert_eq!(parse_hex(value).map(hex).as_deref(), Some(value));
        }
        for value in [
            "",
            "#",
            "#fff",
            "teal",
            "006aa0",
            "#006aa",
            "#\u{e5}\u{e5}\u{e5}",
            "#+0+0+0",
        ] {
            assert_eq!(parse_hex(value), None, "{value}");
        }
    }

    #[test]
    fn a_zoom_grows_what_the_web_has_in_rem() {
        let plain = Tokens::resolve(&Appearance::default(), false, false);
        let zoomed = Tokens::resolve(&Appearance::default(), false, false).zoomed(1.25);
        assert_eq!(zoomed.text("statistic").size, plain.text("statistic").size * 1.25);
        assert_eq!(zoomed.density("control"), plain.density("control") * 1.25);
        assert_eq!(zoomed.length("leading-code"), plain.length("leading-code") * 1.25);
        assert_eq!(zoomed.px(12.0), px(15.0));
        for stays in ["radius-surface", "focus-ring-width", "spacing-finger", "breakpoint-md"] {
            assert_eq!(zoomed.length(stays), plain.length(stays), "{stays}");
        }
    }

    #[test]
    fn the_text_size_answers_from_md_up() {
        assert_eq!(text_sizes(), ["small", "normal", "large", "larger"]);
        let appearance = Appearance::default();
        assert_eq!(Tokens::resolve(&appearance, false, false).text("body").size, 14.0);
        assert_eq!(Tokens::resolve(&appearance, false, true).text("body").size, 15.0);
        let larger = Appearance {
            text_size: "larger".into(),
            ..appearance
        };
        assert_eq!(Tokens::resolve(&larger, false, false).text("body").size, 16.0);
    }
}
