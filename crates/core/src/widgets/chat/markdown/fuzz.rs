//! Random and long texts for the readers of code and Markdown.

use std::time::Duration;

use super::parse::{Source, read, take_parts};
use crate::widgets::chat::code::regex::Regex;
use crate::widgets::chat::code::{CodeLanguage, YamlVersion, complete, document, highlight};
use crate::work::Work;

/// A small xorshift generator, so that a failure comes back with its seed.
struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % limit
    }

    fn text(&mut self, pieces: &[&str], most: usize) -> String {
        let count = self.below(most) + 1;
        (0..count).map(|_| pieces[self.below(pieces.len())]).collect()
    }
}

const MARKS: &[&str] = &[
    "a",
    "b1",
    "0",
    "9.5e",
    "x_y",
    " ",
    " ",
    "  ",
    "\t",
    "\n",
    "\n",
    "\r\n",
    "\u{a0}",
    "\u{2028}",
    "æ",
    "ø",
    "漢",
    "\u{1f6a2}",
    "e\u{301}",
    "\u{0}",
    "\u{feff}",
    "\"",
    "'",
    "`",
    "```",
    "~~~",
    "\\",
    "/",
    "//",
    "/*",
    "*/",
    "#",
    "##",
    "$",
    "$$",
    "${",
    "{",
    "}",
    "{{",
    "}}",
    "{%",
    "%}",
    "{#",
    "#}",
    "[",
    "]",
    "[[",
    "]]",
    "(",
    ")",
    "<",
    ">",
    "</",
    "/>",
    "<!--",
    "-->",
    "%%",
    "<div",
    "<pre>",
    "</pre>",
    "<table>",
    "<td>",
    "<script>",
    "</script>",
    "<br>",
    "&amp;",
    "&#x1F6A2;",
    "&",
    "|",
    "||",
    "|-|",
    ":",
    ": ",
    "::",
    ":=",
    ";",
    ",",
    ".",
    "...",
    "-",
    "- ",
    "---",
    "--- ",
    "+",
    "*",
    "**",
    "_",
    "__",
    "~~",
    "=",
    "==",
    "!",
    "![",
    "!!",
    "?",
    "? ",
    "@",
    "@ada",
    "^",
    "[^1]",
    "[^1]: ",
    "1. ",
    "> ",
    "> [!NOTE]",
    "- [ ] ",
    "|>",
    ">-",
    "&x ",
    "*x",
    "<<: ",
    "null",
    "true",
    "f\"",
    "rb'",
    "'''",
    "\"\"\"",
    "def ",
    "lambda ",
    "for ",
    "in ",
    "class ",
    "if ",
    "SELECT ",
    "part:one",
    "<!-- part:one -->",
    "https://harbor.example/ø",
    "\\u00",
    "\\ud83d",
];

const PATTERNS: &[&str] = &[
    "a",
    "ø",
    "漢",
    "\u{1f6a2}",
    ".",
    "^",
    "$",
    "|",
    "(",
    ")",
    "(?:",
    "(?=",
    "(?!",
    "(?<n>",
    "[",
    "[^",
    "]",
    "-",
    "{",
    "}",
    "{2}",
    "{1,3}",
    "{2,}",
    "*",
    "+",
    "?",
    "\\",
    "\\d",
    "\\w",
    "\\b",
    "\\u00e6",
    "\\x4",
    "\\1",
    "\\p{L}",
    "\\k<n>",
    ",",
    "0",
    "/",
    "\\/",
    "\n",
];

const LANGUAGES: [&str; 14] = [
    "json",
    "yaml",
    "jq",
    "markdown",
    "sql",
    "sh",
    "jinja",
    "python",
    "html",
    "diff",
    "rust",
    "typescript",
    "php",
    "toml",
];

/// Runs `each` with new seeds until about `budget` of the thread's own time has passed. The seed is
/// in the message of a failure.
fn rounds(budget: Duration, most: u64, each: impl Fn(u64)) {
    let begun = std::time::Instant::now();
    for seed in 1..=most {
        if begun.elapsed() > budget {
            break;
        }
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| each(seed)));
        assert!(ran.is_ok(), "seed {seed} fails; its own message is above");
    }
}

const BUDGET: Duration = Duration::from_secs(3);

#[test]
fn tokens_stand_in_order_on_whole_letters() {
    rounds(BUDGET, 20_000, |seed| {
        let text = Dice::new(seed).text(MARKS, 60);
        for language in LANGUAGES.map(|name| CodeLanguage::named(name).expect("a known language")) {
            let mut last = 0;
            for token in highlight::tokens(language, &text) {
                assert!(
                    token.from >= last && token.from < token.to && text.get(token.from..token.to).is_some(),
                    "{language:?} {token:?} after {last} in {text:?}"
                );
                last = token.to;
            }
        }
    });
}

#[test]
fn documents_keep_places_on_whole_letters() {
    rounds(BUDGET, 20_000, |seed| {
        let text = Dice::new(seed).text(MARKS, 40);
        let versions = [YamlVersion::V1_1, YamlVersion::V1_2];
        let read = versions.map(|version| document::read_yaml(&text, version));
        for read in read.into_iter().chain([document::read_json(&text)]) {
            let own = read.spans.values();
            let spans = read.documents.iter().flat_map(|(_, spans)| spans.values());
            for span in own.chain(spans) {
                assert!(text.get(span.from..span.to).is_some(), "{span:?} in {text:?}");
                if let Some((from, to)) = span.key {
                    assert!(text.get(from..to).is_some(), "the key of {span:?} in {text:?}");
                }
            }
            if let Some((from, to)) = read.broken {
                assert!(text.get(from..to).is_some(), "broken at {from}..{to} in {text:?}");
            }
        }
        for at in (0..=text.len()).filter(|at| text.is_char_boundary(*at)) {
            if let Some(slot) = complete::json_slot(&text, at) {
                assert!(text.get(slot.from..at).is_some(), "json {at}: {slot:?} in {text:?}");
            }
            let slot = complete::yaml_slot(&text, at);
            assert!(text.get(slot.from..at).is_some(), "yaml {at}: {slot:?} in {text:?}");
            complete::json_keys(&text, at);
            complete::yaml_keys(&text, at, 0);
            complete::yaml_keys(&text, at, 2);
        }
    });
}

#[test]
fn any_pattern_is_read_or_refused() {
    rounds(BUDGET, 20_000, |seed| {
        let mut dice = Dice::new(seed);
        let (pattern, text) = (dice.text(PATTERNS, 12), dice.text(MARKS, 20));
        let read = [Regex::new(&pattern, seed % 2 == 0), Regex::lines(&pattern, false)];
        for regex in read.into_iter().flatten() {
            for (from, to) in regex.find_all(&text) {
                assert!(text.get(from..to).is_some(), "{from}..{to} for {pattern:?} in {text:?}");
                regex.expand(&text, (from, to), "$1$<n>$&$$$12ø");
            }
        }
    });
}

#[test]
fn any_markdown_is_read() {
    rounds(BUDGET, 20_000, |seed| {
        let text = Dice::new(seed).text(MARKS, 80);
        for bits in 0..8 {
            let source = Source {
                parts: (bits & 1 != 0).then_some("part"),
                html: bits & 2 != 0,
                frontmatter: bits & 4 != 0,
                math: bits & 4 != 0,
            };
            let found = read(&text, source);
            assert_eq!(found.blocks.len(), found.lines.len(), "{source:?} in {text:?}");
            let last = text.lines().count().max(1);
            for span in &found.lines {
                assert!(
                    1 <= span.first && span.first <= span.last && span.last <= last,
                    "{span:?} of {last} lines, {source:?} in {text:?}"
                );
            }
        }
        take_parts(&text);
    });
}

// Each of the next three takes some seconds today, and much less than one when the time grows with
// the text.

#[test]
fn comments_with_no_end_are_read_in_time_beside_parts() {
    let text = "<!--".repeat(50_000);
    let source = Source {
        parts: Some("part"),
        ..Source::default()
    };
    let start = Work::start();
    read(&text, source);
    start.under(1);
}

#[test]
fn closing_brackets_after_many_lambdas_are_read_in_time() {
    let text = "lambda ".repeat(20_000) + &")".repeat(50_000);
    let start = Work::start();
    highlight::tokens(CodeLanguage::Python, &text);
    start.under(1);
}

#[test]
fn a_shell_line_after_many_spaces_is_read_in_time() {
    let text = " ".repeat(100_000) + &"; ".repeat(50_000);
    let start = Work::start();
    highlight::tokens(CodeLanguage::Shell, &text);
    start.under(1);
}

#[test]
fn a_repeat_past_counting_is_refused() {
    assert!(Regex::new("a{99999999999999999999}b", false).is_none());
}
