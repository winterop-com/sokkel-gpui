//! Text by role, never by a size and a weight of its own.

use std::ops::Range;

use gpui::{
    App, Bounds, Element, ElementId, FontFeatures, GlobalElementId, HighlightStyle, Hsla, InspectorElementId, LayoutId,
    Pixels, SharedString, Styled, StyledText, Window, canvas, point, px, relative, size,
};

use crate::search::query_words;
use crate::{TextSpec, Tokens};

macro_rules! roles {
    ($($(#[$doc:meta])* $name:ident => $key:literal,)*) => {
        /// The roles the tokens define, each a size, a line height, a weight and a tracking.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum TextRole {
            $($(#[$doc])* $name,)*
        }

        impl TextRole {
            pub const ALL: &'static [TextRole] = &[$(Self::$name,)*];

            /// The role's name in the tokens.
            pub fn key(self) -> &'static str {
                match self { $(Self::$name => $key,)* }
            }
        }
    };
}

roles! {
    PageTitle => "page-title",
    DetailTitle => "detail-title",
    SectionTitle => "section-title",
    Head => "head",
    /// A table's column head, one step above the body cells it heads.
    ColumnHead => "column-head",
    Body => "body",
    Action => "action",
    Label => "label",
    Help => "help",
    Badge => "badge",
    Statistic => "statistic",
    StatisticHero => "statistic-hero",
    MediaTitle => "media-title",
    BrandName => "brand-name",
    WelcomeTitle => "welcome-title",
    Eyebrow => "eyebrow",
    GraphTitle => "graph-title",
    GraphSmall => "graph-small",
    /// The plain steps of the scale, at weight 400.
    TwoXs => "2xs",
    Xs => "xs",
    Sm => "sm",
    Base => "base",
    Title => "title",
    Page => "page",
    Stat => "stat",
    Display => "display",
    Emoji => "emoji",
}

/// A weight heavier than the role asks for, as the web's `font-medium`, `font-semibold` and
/// `font-bold`, in the theme's own numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Medium,
    Semibold,
    Bold,
}

/// The weights the sans face is cut at; the mono face has all but 450.
const CUT: [f32; 4] = [400.0, 450.0, 500.0, 600.0];

/// The faces' ascent and descent over their size.
const ASCENT: f32 = 1.025;
const DESCENT: f32 = 0.275;

impl TextSpec {
    /// How far under its line's top the text stands. gpui lines a row up by boxes only, so a small
    /// text beside a large one is pushed down by the difference between theirs.
    pub fn baseline(&self) -> Pixels {
        px((self.line_height - (ASCENT + DESCENT) * self.size) / 2.0 + ASCENT * self.size)
    }

    /// How wide `text` is on one line, a pixel over for what layout rounds.
    pub fn width(&self, text: &SharedString, t: &Tokens, window: &Window) -> Pixels {
        let mut style = window.text_style();
        style.font_family = t.sans(self.weight);
        let text = one_line(text);
        let run = style.to_run(text.len());
        let line = window.text_system().shape_line(text, px(self.size), &[run], None);
        line.width.ceil() + px(1.0)
    }
}

impl Tokens {
    pub fn role(&self, role: TextRole) -> TextSpec {
        self.text(role.key())
    }

    /// What is typed in a field that has the text of `role`: on a phone 16 over 24, so that nothing
    /// zooms.
    pub fn typed(&self, role: TextRole) -> TextSpec {
        let mut spec = self.role(role);
        if self.phone {
            (spec.size, spec.line_height) = (16.0 * self.zoom, 24.0 * self.zoom);
        }
        spec
    }

    pub fn weight(&self, weight: Weight) -> f32 {
        match weight {
            Weight::Regular => 400.0,
            Weight::Medium => self.number("font-weight-medium"),
            Weight::Semibold => self.number("font-weight-semibold"),
            Weight::Bold => self.number("font-weight-bold"),
        }
    }

    /// The family of the theme's reading face at a weight: each weight is a family of its own,
    /// since gpui cannot set a variable face's axis.
    pub fn sans(&self, weight: f32) -> SharedString {
        if self
            .word("typeface-sans")
            .is_some_and(|face| face.starts_with("'IBM Plex Mono'"))
        {
            return self.mono(weight);
        }
        let cut = CUT
            .into_iter()
            .min_by(|a, b| (a - weight).abs().total_cmp(&(b - weight).abs()))
            .unwrap();
        format!("Sokkel Sans {cut}").into()
    }

    /// The family of the code face at a weight.
    pub fn mono(&self, weight: f32) -> SharedString {
        let cut = if weight < 425.0 {
            400
        } else if weight <= 500.0 {
            500
        } else {
            600
        };
        format!("Sokkel Mono {cut}").into()
    }

    /// The code face for words of `size` in the reading face, already smaller by `mono_scale`: for
    /// code inside a text, which gpui sets at one size.
    pub fn mono_within(&self, weight: f32, size: f32) -> SharedString {
        let face = self.mono(weight);
        match self.mono_scale(size) {
            1.0 => face,
            scale if scale > 0.9 => face.replace("Mono", "Mo95").into(),
            _ => face.replace("Mono", "Mo87").into(),
        }
    }

    /// How much smaller code is set so its lowercase stands as tall as the text around it.
    pub fn mono_scale(&self, size: f32) -> f32 {
        // the face's own x-height over its size
        const MONO: f32 = 0.516;
        let key = if size < 13.5 * self.zoom {
            "mono-x-height-small"
        } else {
            "mono-x-height"
        };
        self.try_number(key).map_or(1.0, |x| x / MONO)
    }
}

/// The text with a space for each line break: gpui measures and paints single lines by a call that
/// takes no break.
pub fn one_line(text: &SharedString) -> SharedString {
    match text.contains(['\n', '\r']) {
        true => text.replace(['\n', '\r'], " ").into(),
        false => text.clone(),
    }
}

/// How wide `text` is on one line in `role`: for a part that must know a title's own width before
/// it is laid out.
pub fn text_width(text: &SharedString, role: TextRole, t: &Tokens, window: &Window) -> Pixels {
    t.role(role).width(text, t, window)
}

/// How many lines `text` takes set as `spec` where it wraps `width` wide: for a part that must know
/// its height before it is laid out.
pub fn text_lines(text: &SharedString, spec: TextSpec, width: Pixels, t: &Tokens, window: &Window) -> usize {
    let mut style = window.text_style();
    style.font_family = t.sans(spec.weight);
    let run = style.to_run(text.len());
    // half a pixel for what layout rounds
    let shaped = window
        .text_system()
        .shape_text(text.clone(), px(spec.size), &[run], Some(width + px(0.5)), None);
    shaped.map_or(1, |rows| rows.iter().map(|row| row.wrap_boundaries().len() + 1).sum())
}

/// [`text_width`] for a code, in the mono face.
pub fn code_width(text: &SharedString, role: TextRole, t: &Tokens, window: &Window) -> Pixels {
    let spec = t.role(role);
    let mut style = window.text_style();
    style.font_family = t.mono(spec.weight);
    let size = px(spec.size * t.mono_scale(spec.size));
    let text = one_line(text);
    let run = style.to_run(text.len());
    let line = window.text_system().shape_line(text, size, &[run], None);
    line.width.ceil() + px(1.0)
}

/// Setting text by the tokens, on any element.
pub trait TextExt: Styled + Sized {
    /// `role`'s face, size, line height and weight.
    fn text_role(self, t: &Tokens, role: TextRole) -> Self {
        let spec = t.role(role);
        self.text_spec(t, spec)
    }

    fn text_spec(self, t: &Tokens, spec: TextSpec) -> Self {
        self.font_family(t.sans(spec.weight))
            .text_size(px(spec.size))
            .line_height(px(spec.line_height))
    }

    /// The reading face at another weight.
    fn weight(self, t: &Tokens, weight: Weight) -> Self {
        self.font_family(t.sans(t.weight(weight)))
    }

    /// `role` in the code face, sized by its x-height, on the role's own line.
    fn code_role(self, t: &Tokens, role: TextRole) -> Self {
        let spec = t.role(role);
        self.font_family(t.mono(spec.weight))
            .text_size(px(spec.size * t.mono_scale(spec.size)))
            .line_height(px(spec.line_height))
    }

    /// Figures all as wide as each other, for values that change in place or stand in a column.
    fn tabular(self) -> Self {
        self.font_features(FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])))
    }
}

impl<E: Styled> TextExt for E {}

/// Whether tracking moves it: a mark stands on the letter before it.
fn is_letter(letter: char) -> bool {
    use unicode_general_category::{GeneralCategory as Kind, get_general_category};
    !matches!(
        get_general_category(letter),
        Kind::NonspacingMark | Kind::EnclosingMark | Kind::SpacingMark | Kind::Format
    )
}

/// Whether the letters of its script are joined, which tracking would pull apart: Arabic, Syriac,
/// N'Ko, Mandaic, Mongolian.
fn is_joined(letter: char) -> bool {
    matches!(letter, '\u{600}'..='\u{77f}' | '\u{7c0}'..='\u{7ff}' | '\u{840}'..='\u{8ff}'
        | '\u{1800}'..='\u{18af}' | '\u{fb50}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}')
}

/// One line of text with its role's tracking, which gpui has no style for: a title, an eyebrow.
/// Text in a script whose letters are joined is set without it.
/// It takes the text style around it, as any text does, and ends in an ellipsis where the room
/// does.
pub fn tracked(text: impl Into<SharedString>, em: f32) -> Tracked {
    let text = one_line(&text.into());
    let em = if text.chars().any(is_joined) { 0.0 } else { em };
    Tracked { text, em }
}

fn letters(text: &str) -> f32 {
    text.chars().filter(|letter| is_letter(*letter)).count() as f32
}

pub struct Tracked {
    text: SharedString,
    em: f32,
}

impl Tracked {
    fn shape(&self, text: SharedString, window: &mut Window) -> gpui::ShapedLine {
        let style = window.text_style();
        let run = style.to_run(text.len());
        let font_size = style.font_size.to_pixels(window.rem_size());
        window.text_system().shape_line(text, font_size, &[run], None)
    }
}

impl Element for Tracked {
    type RequestLayoutState = (Pixels, Pixels);
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line_height = style.line_height_in_pixels(window.rem_size());
        let step = font_size * self.em;
        let line = self.shape(self.text.clone(), window);
        let width = line.width + step * letters(&self.text);
        let layout = gpui::Style {
            size: size(width.into(), line_height.into()),
            min_size: size(px(0.0).into(), line_height.into()),
            max_size: size(relative(1.0).into(), line_height.into()),
            flex_shrink: 1.0,
            ..Default::default()
        };
        (window.request_layout(layout, [], cx), (step, line_height))
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (step, line_height): &mut Self::RequestLayoutState,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) {
        let mut line = self.shape(self.text.clone(), window);
        let mut chars: Vec<char> = self.text.chars().collect();
        // half a pixel of slack: layout rounds a width the shaping gave exactly
        while line.width + *step * letters(&line.text) > bounds.size.width + px(0.5) && chars.len() > 1 {
            chars.pop();
            let cut: String = chars.iter().collect::<String>().trim_end().to_owned() + "\u{2026}";
            line = self.shape(cut.into(), window);
        }
        let color: Hsla = window.text_style().color;
        let baseline = bounds.origin.y + (*line_height - line.ascent - line.descent) / 2.0 + line.ascent;
        let mut nth = 0.0;
        let mut first = true;
        for run in &line.runs {
            for glyph in run.glyphs.iter() {
                let letter = line.text[glyph.index..].chars().next().is_none_or(is_letter);
                if letter && !std::mem::take(&mut first) {
                    nth += 1.0;
                }
                let origin = point(
                    bounds.origin.x + glyph.position.x + *step * nth,
                    baseline + glyph.position.y,
                );
                let drawn = if glyph.is_emoji {
                    window.paint_emoji(origin, run.font_id, glyph.id, line.font_size)
                } else {
                    window.paint_glyph(origin, run.font_id, glyph.id, line.font_size, color)
                };
                drawn.ok();
            }
        }
    }
}

/// Every occurrence of `query` in `text`, whatever its case.
pub fn literal_ranges(text: &str, query: &str) -> Vec<Range<usize>> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    // a letter may be longer or shorter in lower case, so each byte knows the letter it came from
    let mut lower = String::with_capacity(text.len());
    let mut letters: Vec<(usize, usize)> = Vec::with_capacity(text.len());
    for (at, letter) in text.char_indices() {
        lower.extend(letter.to_lowercase());
        letters.resize(lower.len(), (at, at + letter.len_utf8()));
    }
    lower
        .match_indices(&needle)
        .map(|(at, _)| letters[at].0..letters[at + needle.len() - 1].1)
        .collect()
}

/// A line `under` the baseline of `words`, dotted or not, drawn over the element they stand in: gpui
/// underlines have no dots.
pub(crate) fn rule(words: SharedString, under: Pixels, color: Hsla, dotted: bool) -> gpui::Canvas<()> {
    let words = one_line(&words);
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let style = window.text_style();
            let font = style.font_size.to_pixels(window.rem_size());
            let line = window
                .text_system()
                .shape_line(words.clone(), font, &[style.to_run(words.len())], None);
            let baseline = (bounds.size.height - line.ascent - line.descent) / 2.0 + line.ascent;
            let y = (bounds.top() + baseline + under).round();
            let width = line.width.min(bounds.size.width);
            if !dotted {
                let at = gpui::point(bounds.left(), y);
                window.paint_quad(gpui::fill(gpui::Bounds::new(at, gpui::size(width, px(1.0))), color));
                return;
            }
            for dot in 0..(f32::from(width) / 2.0) as usize {
                let at = gpui::point(bounds.left() + px(dot as f32 * 2.0), y);
                window.paint_quad(gpui::fill(gpui::Bounds::new(at, gpui::size(px(1.0), px(1.0))), color));
            }
        },
    )
    .absolute()
    .inset_0()
}

/// Words with what a search for `query` matches in them marked.
pub fn marked_text(text: impl Into<SharedString>, query: &str, t: &Tokens) -> StyledText {
    let text = text.into();
    let ranges = literal_ranges(&text, query);
    marked_at(text, ranges, t)
}

/// Words with every word of `query` marked in them, for a search that asks for its words in any
/// order.
pub fn marked_words(text: impl Into<SharedString>, query: &str, t: &Tokens) -> StyledText {
    let text = text.into();
    let ranges = word_ranges(&text, query);
    marked_at(text, ranges, t)
}

fn marked_at(text: SharedString, ranges: Vec<Range<usize>>, t: &Tokens) -> StyledText {
    let paint = t.paint("tree.base.rest.match");
    let mark = HighlightStyle {
        color: paint.ink,
        background_color: paint.ground,
        ..Default::default()
    };
    StyledText::new(text).with_highlights(ranges.into_iter().map(|range| (range, mark)).collect::<Vec<_>>())
}

/// Where the words of `query` stand in `text`, in order, those that meet joined.
fn word_ranges(text: &str, query: &str) -> Vec<Range<usize>> {
    let mut found: Vec<_> = query_words(query)
        .iter()
        .flat_map(|word| literal_ranges(text, word))
        .collect();
    found.sort_by_key(|range| range.start);
    let mut joined: Vec<Range<usize>> = Vec::with_capacity(found.len());
    for range in found {
        match joined.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => joined.push(range),
        }
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_query_is_found_whatever_its_case() {
        assert_eq!(literal_ranges("Harbor harbor", "harb"), [0..4, 7..11]);
        assert!(literal_ranges("Harbor", " ").is_empty());
        // these letters' lower cases are longer and shorter: together as long as the text
        let text = "\u{130}\u{130}\u{212a} harbor k";
        assert_eq!(literal_ranges(text, "k"), [4..7, 15..16]);
    }

    #[test]
    fn a_query_s_words_are_found_apart_and_joined_where_they_meet() {
        assert_eq!(word_ranges("The harbor plan", "plan harbor"), [4..10, 11..15]);
        assert_eq!(word_ranges("barb, arbor", "bar arb"), [0..4, 6..9]);
        assert!(word_ranges("Harbor", "").is_empty());
    }
}
