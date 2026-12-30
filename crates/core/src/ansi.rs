//! Reads program output with ANSI escapes into runs of text.
//!
//! It reads the 16 colors, the palette of 256 colors and 24-bit color, for the text and the
//! background. It also reads bold, dim, italic, underline, strike-through, inverse and the resets.
//! It removes every other escape (a cursor move, a line clear, a window title). [`crate::AnsiText`]
//! draws the result.

/// A color, as the output names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnsiColor {
    /// An index into the palette of 256.
    Index(u8),
    Rgb(u8, u8, u8),
}

/// The style of a run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnsiStyle {
    pub color: Option<AnsiColor>,
    pub ground: Option<AnsiColor>,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub inverse: bool,
}

/// A run of text in one style.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnsiRun {
    pub text: String,
    pub style: AnsiStyle,
}

/// The result of [`parse_ansi`] for one piece of output.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnsiParsed {
    pub runs: Vec<AnsiRun>,
    /// The style at the end of the piece. The next piece starts with it.
    pub style: AnsiStyle,
    /// An incomplete escape at the end of the piece. Put it before the next piece.
    pub rest: String,
}

const ESC: char = '\u{1b}';

/// An escape at the start of `text`.
enum Escape<'a> {
    /// Its length, and what it sets where it is a style's.
    Whole(usize, Option<&'a str>),
    /// The text ends before it does.
    Cut,
    /// Not one that is known; drawn as it is, as the web draws it.
    None,
}

/// The longest title that waits for its end in the next piece.
const TITLE: usize = 4096;

fn escape(text: &str) -> Escape<'_> {
    let after = &text[ESC.len_utf8()..];
    let Some(second) = after.chars().next() else {
        return Escape::Cut;
    };
    match second {
        '[' => {
            let body = &after[1..];
            let end = body.find(|c: char| !matches!(c, '0'..='9' | ';' | ':' | '?'));
            match end {
                None => Escape::Cut,
                Some(end) if matches!(body.as_bytes()[end], b'@'..=b'~') => {
                    let sets = body.as_bytes()[end] == b'm' && !body.starts_with('?');
                    Escape::Whole(2 + end + 1, sets.then(|| &body[..end]))
                }
                Some(_) => Escape::Whole(2, None),
            }
        }
        ']' => {
            let body = &after[1..];
            let end = body.find(['\u{7}', ESC]).unwrap_or(body.len());
            let close = match &body[end..] {
                // its end is in the next piece, as long as it can still be a title
                "" | "\u{1b}" if end <= TITLE => return Escape::Cut,
                rest if rest.starts_with('\u{7}') => 1,
                rest if rest.starts_with("\u{1b}\\") => 2,
                _ => 0,
            };
            Escape::Whole(2 + end + close, None)
        }
        '@'..='Z' | '\\'..='_' => Escape::Whole(2, None),
        _ => Escape::None,
    }
}

/// The color an extended code (38 or 48) names in the codes after it, and how many it took.
fn extended(codes: &[u32]) -> (Option<AnsiColor>, usize) {
    let part = |at: usize| codes.get(at).map(|code| (*code).min(255) as u8);
    match codes.first() {
        Some(5) => {
            let index = codes.get(1).filter(|index| **index <= 255);
            (index.map(|index| AnsiColor::Index(*index as u8)), 2)
        }
        Some(2) => {
            let color = part(1)
                .zip(part(2))
                .zip(part(3))
                .map(|((r, g), b)| AnsiColor::Rgb(r, g, b));
            (color, 4)
        }
        _ => (None, 0),
    }
}

impl AnsiStyle {
    /// The style after the codes of an escape: `1;31` of `ESC[1;31m`.
    pub fn with(mut self, codes: &str) -> Self {
        // some programs part an extended color's numbers with colons
        let codes: Vec<u32> = codes.split([';', ':']).map(|code| code.parse().unwrap_or(0)).collect();
        let mut at = 0;
        while at < codes.len() {
            let code = codes[at];
            at += 1;
            match code {
                0 => self = Self::default(),
                1 => self.bold = true,
                2 => self.dim = true,
                3 => self.italic = true,
                4 => self.underline = true,
                7 => self.inverse = true,
                9 => self.strike = true,
                21 | 22 => (self.bold, self.dim) = (false, false),
                23 => self.italic = false,
                24 => self.underline = false,
                27 => self.inverse = false,
                29 => self.strike = false,
                30..=37 => self.color = Some(AnsiColor::Index((code - 30) as u8)),
                90..=97 => self.color = Some(AnsiColor::Index((code - 90 + 8) as u8)),
                39 => self.color = None,
                40..=47 => self.ground = Some(AnsiColor::Index((code - 40) as u8)),
                100..=107 => self.ground = Some(AnsiColor::Index((code - 100 + 8) as u8)),
                49 => self.ground = None,
                38 | 48 => {
                    let (color, used) = extended(&codes[at..]);
                    at += used;
                    match (color, code) {
                        (None, _) => {}
                        (color, 38) => self.color = color,
                        (color, _) => self.ground = color,
                    }
                }
                _ => {}
            }
        }
        self
    }
}

/// Reads one piece of output that starts in `style`. For a full output, use the default style.
pub fn parse_ansi(text: &str, style: AnsiStyle) -> AnsiParsed {
    let mut out = AnsiParsed {
        style,
        ..AnsiParsed::default()
    };
    let mut rest = text;
    loop {
        let at = rest.find(ESC).unwrap_or(rest.len());
        out.push(&rest[..at]);
        rest = &rest[at..];
        if rest.is_empty() {
            return out;
        }
        match escape(rest) {
            Escape::Whole(length, codes) => {
                if let Some(codes) = codes {
                    out.style = out.style.with(codes);
                }
                rest = &rest[length..];
            }
            Escape::Cut => {
                out.rest = rest.to_owned();
                return out;
            }
            Escape::None => {
                out.push(&rest[..ESC.len_utf8()]);
                rest = &rest[ESC.len_utf8()..];
            }
        }
    }
}

impl AnsiParsed {
    fn push(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        match self.runs.last_mut() {
            Some(last) if last.style == self.style => last.text.push_str(text),
            _ => self.runs.push(AnsiRun {
                text: text.to_owned(),
                style: self.style,
            }),
        }
    }
}

/// The text without its escapes.
pub fn strip_ansi(text: &str) -> String {
    let parsed = parse_ansi(text, AnsiStyle::default());
    parsed.runs.into_iter().map(|run| run.text).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Vec<(String, AnsiStyle)> {
        let runs = parse_ansi(text, AnsiStyle::default()).runs;
        runs.into_iter().map(|run| (run.text, run.style)).collect()
    }

    fn ink(color: AnsiColor) -> AnsiStyle {
        AnsiStyle {
            color: Some(color),
            ..AnsiStyle::default()
        }
    }

    #[test]
    fn colors_and_resets_part_the_text() {
        let plain = AnsiStyle::default();
        let bold = AnsiStyle {
            bold: true,
            ..ink(AnsiColor::Index(1))
        };
        assert_eq!(
            read("a \u{1b}[1;31mfailed\u{1b}[0m in 6s"),
            [("a ".into(), plain), ("failed".into(), bold), (" in 6s".into(), plain)]
        );
        assert_eq!(read("\u{1b}[92mok"), [("ok".into(), ink(AnsiColor::Index(10)))]);
        assert_eq!(
            read("\u{1b}[38;5;208mx\u{1b}[38:2:1:2:300my"),
            [
                ("x".into(), ink(AnsiColor::Index(208))),
                ("y".into(), ink(AnsiColor::Rgb(1, 2, 255)))
            ]
        );
    }

    #[test]
    fn what_sets_no_style_is_dropped() {
        assert_eq!(
            strip_ansi("\u{1b}]0;title\u{7}one\u{1b}[2K\u{1b}[?25l two\u{1b}]8;;x\u{1b}\\!"),
            "one two!"
        );
        assert_eq!(read("a\u{1b}[2Kb").len(), 1, "runs of one style are joined");
    }

    #[test]
    fn a_piece_ends_where_the_next_goes_on() {
        let first = parse_ansi("up \u{1b}[36mload\u{1b}[3", AnsiStyle::default());
        assert_eq!(
            (first.style, first.rest.as_str()),
            (ink(AnsiColor::Index(6)), "\u{1b}[3")
        );
        let next = parse_ansi(&format!("{}1med", first.rest), first.style);
        assert_eq!(next.runs[0].style, ink(AnsiColor::Index(1)));
        assert_eq!(next.runs[0].text, "ed");
    }

    #[test]
    fn a_title_cut_in_two_is_not_text() {
        let plain = AnsiStyle::default();
        for (from, to) in [
            ("ok \u{1b}]0;Build ti", "tle\u{7}go"),
            ("ok \u{1b}]0;Build title\u{1b}", "\\go"),
        ] {
            let first = parse_ansi(from, plain);
            assert_eq!(first.runs[0].text, "ok ");
            let next = parse_ansi(&format!("{}{to}", first.rest), plain);
            assert_eq!(next.runs[0].text, "go", "{from:?}");
        }
        // a title that never ends does not hold the text back for ever
        let endless = format!("\u{1b}]0;{}", "x".repeat(TITLE + 1));
        assert_eq!(parse_ansi(&endless, plain).rest, "");
    }
}
