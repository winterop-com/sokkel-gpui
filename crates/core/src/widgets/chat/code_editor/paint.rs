//! What the editor under ours draws with: the document's tokens and brackets as runs of ink, the
//! line numbers, and the lines washed by a mark.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{App, Context, FontStyle, HighlightStyle, Hsla, Pixels, ShapedLine, TextRun, TextStyle, Window, px};
use gpui_base::input::{
    EditorLineNumberRenderer, EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter,
    LineDecoration, LineDecorationProvider, Rope,
};

use super::super::code::edit::{self, Fold};
use super::super::code::{CodeLanguage, CodeTag, CodeToken, highlight};
use super::{AFTER_GUTTER, LARGE_DOCUMENT};
use crate::Tokens;
use crate::plugins::PluginLanguage;

/// The document as the editor reads it, kept while its text stays the same.
#[derive(Default)]
pub(super) struct Reading {
    pub language: CodeLanguage,
    /// The installed language behind the name of a plugin's.
    pub plugin: Option<PluginLanguage>,
    pub color_brackets: bool,
    pub text: String,
    /// One more for each text and language read.
    pub version: usize,
    pub tokens: Vec<CodeToken>,
    pub brackets: Vec<(usize, usize)>,
    pub folds: Vec<Fold>,
}

impl Reading {
    pub fn read(&mut self, text: String) {
        if self.version == 0 || self.text != text {
            self.text = text;
            self.again();
        }
    }

    pub fn again(&mut self) {
        let language = if self.text.len() > LARGE_DOCUMENT {
            CodeLanguage::Text
        } else {
            self.language
        };
        self.version += 1;
        self.tokens = match &self.plugin {
            Some(plugin) if language == self.language => plugin.tokens(&self.text),
            _ => highlight::tokens(language, &self.text),
        };
        self.folds = edit::folds(&self.text, &self.tokens, language);
        self.brackets = if self.color_brackets {
            edit::bracket_depths(&self.text, &self.tokens)
        } else {
            Vec::new()
        };
    }

    /// Every stretch of a range with the name of its ink, the plain ones too.
    fn runs(&self, range: &Range<usize>) -> Vec<(Range<usize>, &'static str)> {
        let mut out = Vec::new();
        let mut brackets = &self.brackets[self.brackets.partition_point(|(at, _)| *at < range.start)..];
        let mut push = |from: usize, to: usize, name: &'static str| {
            let mut at = from;
            while let Some(((bracket, depth), rest)) = brackets.split_first()
                && *bracket < to
            {
                brackets = rest;
                if at < *bracket {
                    out.push((at..*bracket, name));
                }
                out.push((*bracket..*bracket + 1, BRACKETS[depth % BRACKETS.len()]));
                at = bracket + 1;
            }
            if at < to {
                out.push((at..to, name));
            }
        };
        let mut at = range.start;
        for token in &self.tokens[self.tokens.partition_point(|token| token.to <= range.start)..] {
            if token.from >= range.end {
                break;
            }
            push(at, token.from.max(at), "");
            let to = token.to.min(range.end);
            push(token.from.max(at), to, name(token.kind));
            at = to;
        }
        push(at, range.end, "");
        out
    }
}

const BRACKETS: [&str; 3] = ["code-bracket-1", "code-bracket-2", "code-bracket-3"];

fn name(tag: CodeTag) -> &'static str {
    match tag {
        CodeTag::Comment => "comment",
        CodeTag::Emphasis => "emphasis",
        CodeTag::Strikethrough => "struck",
        tag => tag.ink().unwrap_or(""),
    }
}

pub(super) struct Highlighter(pub Rc<RefCell<Reading>>);

impl InputHighlighter for Highlighter {
    fn language(&self) -> gpui::SharedString {
        "code".into()
    }

    fn update(&mut self, _: Option<InputEdit>, text: &Rope, _: bool, _: &mut Window, _: &mut Context<EditorState>) {
        self.0.borrow_mut().read(text.to_string());
    }

    fn update_batch(&mut self, edits: &[(InputEdit, Rope)], _: bool, _: &mut Window, _: &mut Context<EditorState>) {
        if let Some((_, text)) = edits.last() {
            self.0.borrow_mut().read(text.to_string());
        }
    }

    fn styles(&self, range: &Range<usize>, inks: &dyn HighlightStyleResolver) -> Vec<(Range<usize>, HighlightStyle)> {
        let reading = self.0.borrow();
        let runs = reading.runs(range).into_iter();
        runs.map(|(range, name)| (range, inks.style(name).unwrap_or_default()))
            .collect()
    }

    fn fold_ranges(&self, _: &Rope) -> Vec<FoldRange> {
        let reading = self.0.borrow();
        let folds = reading.folds.iter();
        folds.map(|fold| FoldRange::new(fold.line, fold.last + 1)).collect()
    }
}

/// The styles by the names `Reading::runs` gives.
pub(super) struct Inks(HashMap<&'static str, HighlightStyle>);

impl Inks {
    pub fn of(t: &Tokens) -> Arc<Self> {
        use CodeTag::*;
        let tags = [
            Keyword,
            Operator,
            Punctuation,
            String,
            Regexp,
            Number,
            Constant,
            Quote,
            Function,
            Variable,
            Type,
            Property,
            Tag,
            Attribute,
            Heading,
            Link,
            Inserted,
            Deleted,
            Invalid,
        ];
        let keys = tags.into_iter().filter_map(CodeTag::ink).chain(BRACKETS);
        let mut styles: HashMap<_, _> = keys.map(|key| (key, HighlightStyle::color(t.color(key)))).collect();
        let italic = HighlightStyle {
            font_style: Some(FontStyle::Italic),
            ..Default::default()
        };
        styles.insert("emphasis", italic);
        styles.insert(
            "comment",
            HighlightStyle {
                color: Some(t.color("code-comment")),
                ..italic
            },
        );
        styles.insert(
            "struck",
            HighlightStyle {
                strikethrough: Some(gpui::StrikethroughStyle {
                    thickness: px(1.0),
                    color: None,
                }),
                ..Default::default()
            },
        );
        Arc::new(Self(styles))
    }
}

impl HighlightStyleResolver for Inks {
    fn style(&self, name: &str) -> Option<HighlightStyle> {
        self.0.get(name).copied()
    }
}

/// The line numbers: at the end of a lane at least 40 wide, 8 clear after them.
pub(super) struct Numbers {
    pub lines: usize,
    pub ink: Hsla,
    pub active: Hsla,
}

/// A no-break space, as wide in this face as the 8 the numbers keep clear.
const AFTER: char = '\u{a0}';

impl EditorLineNumberRenderer for Numbers {
    fn measure_line_numbers(&self, digits: usize, style: &TextStyle, window: &Window) -> (Pixels, Pixels) {
        let size = style.font_size.to_pixels(window.rem_size());
        let font = window.text_system().resolve_font(&style.font());
        let digit = window.text_system().layout_width(font, size, '0');
        // the editor asks for room for three digits at least
        let lane = if digits == 0 {
            px(0.0)
        } else {
            (px(12.0) + digit * (self.lines.max(1).ilog10() + 2) as f32).max(px(40.0))
        };
        (lane, AFTER_GUTTER)
    }

    fn shape_line_number(
        &self,
        number: usize,
        is_active: bool,
        style: &TextStyle,
        window: &Window,
        _: &App,
    ) -> ShapedLine {
        let words = format!("{number}{AFTER}");
        let run = TextRun {
            len: words.len(),
            font: style.font(),
            color: if is_active { self.active } else { self.ink },
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let size = style.font_size.to_pixels(window.rem_size());
        window.text_system().shape_line(words.into(), size, &[run], None)
    }
}

/// The lines a mark washes, from 0, and whether the gutter keeps room for the marks' dots.
#[derive(Default, PartialEq)]
pub(super) struct Washes {
    pub lines: Vec<(usize, Hsla)>,
    pub dots: bool,
}

impl LineDecorationProvider for Washes {
    fn line_decorations(&self, rows: Range<usize>, _: &App) -> Vec<LineDecoration> {
        let seen = self.lines.iter().filter(|(line, _)| rows.contains(line));
        seen.map(|(line, color)| LineDecoration::new(*line).with_background(*color))
            .collect()
    }

    fn has_gutter_icons(&self) -> bool {
        self.dots
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_cover_a_range_and_color_brackets_by_depth() {
        let mut reading = Reading {
            language: CodeLanguage::Json,
            color_brackets: true,
            ..Default::default()
        };
        let text = "{\"a\": [1, true]}";
        reading.read(text.to_owned());
        let runs = reading.runs(&(0..text.len()));
        assert_eq!(runs.first(), Some(&(0..1, "code-bracket-1")));
        assert!(runs.contains(&(6..7, "code-bracket-2")));
        assert!(runs.windows(2).all(|pair| pair[0].0.end == pair[1].0.start));
        assert_eq!(runs.last().unwrap().0.end, text.len());
        let part = reading.runs(&(3..9));
        assert_eq!((part[0].0.start, part.last().unwrap().0.end), (3, 9));
    }

    #[test]
    fn a_text_is_read_once() {
        let mut reading = Reading::default();
        reading.read(String::new());
        reading.read(String::new());
        assert_eq!(reading.version, 1);
        reading.read("a".into());
        assert_eq!(reading.version, 2);
    }
}
