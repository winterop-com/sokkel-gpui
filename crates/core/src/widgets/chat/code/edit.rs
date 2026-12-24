//! What the editor reads off its text: where its lines start, the bracket matching the one at the
//! caret, the blocks that fold, `[[links]]`, and the find bar's matches.

use super::CodeLanguage;
use super::highlight::{CodeTag as Kind, CodeToken as Token, fence_of};
use super::regex::Regex;

/// The start of every line, in bytes.
pub(crate) struct Offsets {
    bytes: Vec<usize>,
}

impl Offsets {
    pub(crate) fn new(text: &str) -> Self {
        let mut bytes = vec![0];
        bytes.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        Self { bytes }
    }

    pub(crate) fn lines(&self) -> usize {
        self.bytes.len()
    }

    /// The line (from 0) a byte offset stands on.
    pub(crate) fn line_of(&self, byte: usize) -> usize {
        self.bytes.partition_point(|b| *b <= byte).saturating_sub(1)
    }

    pub(crate) fn line_start(&self, line: usize) -> usize {
        self.bytes[line.min(self.bytes.len() - 1)]
    }

    /// Where a line's text ends, before its line break.
    pub(crate) fn line_end(&self, text: &str, line: usize) -> usize {
        self.bytes.get(line + 1).map_or(text.len(), |next| next - 1)
    }
}

/// The nearest character boundary at or before a byte offset.
pub(crate) fn floor_char(text: &str, mut byte: usize) -> usize {
    byte = byte.min(text.len());
    while !text.is_char_boundary(byte) {
        byte -= 1;
    }
    byte
}

const OPEN: &str = "([{";
const CLOSE: &str = ")]}";

fn in_text(tokens: &[Token], at: usize) -> bool {
    let i = tokens.partition_point(|t| t.to <= at);
    tokens
        .get(i)
        .is_some_and(|t| t.from <= at && at < t.to && t.kind.is_text())
}

/// The bracket next to the caret and the one matching it, as byte offsets: the one before the
/// caret first, then the one after, as CodeMirror's bracket matching reads them.
pub(crate) fn matching_bracket(text: &str, tokens: &[Token], caret: usize) -> Option<(usize, usize)> {
    let b = text.as_bytes();
    let candidates = [caret.checked_sub(1), Some(caret)];
    for at in candidates.into_iter().flatten() {
        let Some(&c) = b.get(at) else { continue };
        let c = c as char;
        if in_text(tokens, at) {
            continue;
        }
        if let Some(kind) = OPEN.find(c) {
            let close = CLOSE.as_bytes()[kind];
            let mut depth = 0;
            for (i, &x) in b.iter().enumerate().skip(at) {
                if (x == c as u8 || x == close) && in_text(tokens, i) {
                    continue;
                }
                if x == c as u8 {
                    depth += 1;
                } else if x == close {
                    depth -= 1;
                    if depth == 0 {
                        return Some((at, i));
                    }
                }
            }
        } else if let Some(kind) = CLOSE.find(c) {
            let open = OPEN.as_bytes()[kind];
            let mut depth = 0;
            for i in (0..=at).rev() {
                let x = b[i];
                if (x == c as u8 || x == open) && in_text(tokens, i) {
                    continue;
                }
                if x == c as u8 {
                    depth += 1;
                } else if x == open {
                    depth -= 1;
                    if depth == 0 {
                        return Some((at, i));
                    }
                }
            }
        }
    }
    None
}

/// Each bracket that is structure, with its depth, for coloring brackets by depth.
pub(crate) fn bracket_depths(text: &str, tokens: &[Token]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut depth: usize = 0;
    let mut t = 0;
    for (i, c) in text.bytes().enumerate() {
        let opens = OPEN.as_bytes().contains(&c);
        if !opens && !CLOSE.as_bytes().contains(&c) {
            continue;
        }
        while t < tokens.len() && tokens[t].to <= i {
            t += 1;
        }
        if tokens.get(t).is_some_and(|tok| tok.from <= i && tok.kind.is_text()) {
            continue;
        }
        if !opens {
            depth = depth.saturating_sub(1);
        }
        out.push((i, depth));
        if opens {
            depth += 1;
        }
    }
    out
}

/// A block that folds: the line it opens on and the lines it hides, from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Fold {
    pub line: usize,
    pub first: usize,
    pub last: usize,
}

/// The blocks a language knows: JSON's objects and lists spanning lines, YAML's indented blocks.
pub(crate) fn folds(text: &str, tokens: &[Token], language: CodeLanguage) -> Vec<Fold> {
    let offsets = Offsets::new(text);
    let mut out = Vec::new();
    match language {
        CodeLanguage::Json => {
            let mut stack: Vec<usize> = Vec::new();
            for (at, _) in bracket_depths(text, tokens) {
                let c = text.as_bytes()[at];
                if c == b'{' || c == b'[' {
                    stack.push(at);
                } else if (c == b'}' || c == b']')
                    && let Some(open) = stack.pop()
                {
                    let line = offsets.line_of(open);
                    let close = offsets.line_of(at);
                    if close > line + 1 {
                        out.push(Fold {
                            line,
                            first: line + 1,
                            last: close - 1,
                        });
                    }
                }
            }
            out.sort_by_key(|f| f.line);
            out.dedup_by_key(|f| f.line);
        }
        CodeLanguage::Yaml => {
            let lines: Vec<&str> = text.split('\n').collect();
            let indent = |l: &str| l.len() - l.trim_start_matches(' ').len();
            let blank = |l: &str| l.trim().is_empty() || l.trim_start().starts_with('#');
            for (n, line) in lines.iter().enumerate() {
                if blank(line) {
                    continue;
                }
                let own = indent(line);
                let mut last = None;
                for (m, next) in lines.iter().enumerate().skip(n + 1) {
                    if blank(next) {
                        continue;
                    }
                    if indent(next) > own {
                        last = Some(m);
                    } else {
                        break;
                    }
                }
                if let Some(last) = last {
                    out.push(Fold {
                        line: n,
                        first: n + 1,
                        last,
                    });
                }
            }
        }
        _ => {}
    }
    out
}

/// One `[[link]]`: the note it names, the heading after `#`, and where it stands in bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WikiLink {
    pub target: String,
    pub heading: Option<String>,
    pub from: usize,
    pub to: usize,
}

/// The text with its code blanked, fenced blocks and backtick spans, every offset kept.
fn without_code(text: &str) -> String {
    let mut fence: Option<String> = None;
    let mut out = String::with_capacity(text.len());
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let mark = fence_of(line);
        let blank = |s: &str| " ".repeat(s.len());
        if fence.is_none() && mark.is_some() {
            fence = mark;
            out.push_str(&blank(line));
            continue;
        }
        if let Some(open) = &fence {
            if mark
                .as_ref()
                .is_some_and(|m| m.starts_with(&open[..1]) && m.len() >= open.len() && line.trim() == m)
            {
                fence = None;
            }
            out.push_str(&blank(line));
            continue;
        }
        let b = line.as_bytes();
        let mut kept = line.to_owned().into_bytes();
        let mut i = 0;
        while i < b.len() {
            if b[i] != b'`' {
                i += 1;
                continue;
            }
            let open = i;
            while i < b.len() && b[i] == b'`' {
                i += 1;
            }
            let ticks = i - open;
            let Some(close) = line[i..].find(&"`".repeat(ticks)).map(|c| i + c) else {
                break;
            };
            for x in kept.iter_mut().take(close + ticks).skip(open) {
                *x = b' ';
            }
            i = close + ticks;
        }
        out.push_str(&String::from_utf8(kept).unwrap_or_else(|_| line.to_owned()));
    }
    out
}

/// Every `[[link]]` in a text outside its code, in order.
pub(crate) fn wiki_links(text: &str) -> Vec<WikiLink> {
    let plain = without_code(text);
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(found) = plain[at..].find("[[") {
        let from = at + found;
        match super::highlight::wiki_end(&plain[from..]) {
            Some(len) => {
                let inside = &text[from + 2..from + len - 2];
                let name = inside.split('|').next().unwrap_or("");
                let (target, heading) = match name.split_once('#') {
                    Some((t, h)) => (t.trim(), Some(h.trim().to_owned()).filter(|h| !h.is_empty())),
                    None => (name.trim(), None),
                };
                if !target.is_empty() {
                    out.push(WikiLink {
                        target: target.to_owned(),
                        heading,
                        from,
                        to: from + len,
                    });
                }
                at = from + len;
            }
            None => at = from + 2,
        }
    }
    out
}

/// The `[[link]]` being typed at the caret: where its name starts and what is typed of it so far.
pub(crate) fn wiki_query(text: &str, caret: usize) -> Option<(usize, &str)> {
    let start = text[..caret].rfind('\n').map_or(0, |n| n + 1);
    let line = &text[start..caret];
    let open = line.rfind("[[")?;
    let query = &line[open + 2..];
    (!query.contains(['[', ']'])).then_some((caret - query.len(), query))
}

/// The word under a byte offset: letters, digits, `_`, and a leading `$` or `@`.
pub(crate) fn word_at(text: &str, at: usize) -> Option<(usize, usize)> {
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '$' || c == '@';
    let at = floor_char(text, at);
    let start = text[..at]
        .char_indices()
        .rev()
        .take_while(|(_, c)| word(*c))
        .last()
        .map_or(at, |(i, _)| i);
    let end = text[at..].find(|c: char| !word(c)).map_or(text.len(), |e| at + e);
    (end > start).then_some((start, end))
}

/// What the find bar looks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Query {
    pub search: String,
    pub case: bool,
    pub regexp: bool,
    pub word: bool,
}

impl Query {
    fn pattern(&self) -> Option<Regex> {
        match self.regexp {
            true => Regex::lines(&self.search, !self.case),
            false => Regex::literal(&unquoted(&self.search), !self.case),
        }
    }

    /// What each match in a text is replaced with: `$1` and `$&` stand for its parts where the query
    /// is a regexp.
    pub(crate) fn replacement(&self, words: &str) -> impl Fn(&str, (usize, usize)) -> String + use<> {
        let (words, pattern) = (unquoted(words), self.pattern().filter(|_| self.regexp));
        move |text, found| match &pattern {
            Some(pattern) => pattern.expand(text, found, &words),
            None => words.clone(),
        }
    }
}

/// The find bar's words with the escapes its one line needs for a line break, a tab and a backslash.
fn unquoted(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    let mut rest = words.chars();
    while let Some(c) = rest.next() {
        let stands_for = match rest.clone().next().filter(|_| c == '\\') {
            Some('n') => '\n',
            Some('r') => '\r',
            Some('t') => '\t',
            Some('\\') => '\\',
            _ => {
                out.push(c);
                continue;
            }
        };
        out.push(stands_for);
        rest.next();
    }
    out
}

/// Every match of a query in the text, as byte ranges.
pub(crate) fn matches(text: &str, query: &Query) -> Vec<(usize, usize)> {
    if query.search.is_empty() {
        return Vec::new();
    }
    let found = query
        .pattern()
        .map(|pattern| pattern.find_all(text))
        .unwrap_or_default();
    if !query.word {
        return found;
    }
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    found
        .into_iter()
        .filter(|(a, b)| !word(text[..*a].chars().next_back()) && !word(text[*b..].chars().next()))
        .collect()
}

/// Whether a token's kind is a text kind the language's words are never offered in.
pub(crate) fn in_string_or_comment(tokens: &[Token], at: usize) -> bool {
    let i = tokens.partition_point(|t| t.to < at);
    tokens
        .get(i)
        .is_some_and(|t| t.from < at && at <= t.to && matches!(t.kind, Kind::String | Kind::Comment))
}

#[cfg(test)]
mod tests {
    use super::super::highlight::tokens;
    use super::*;

    #[test]
    fn the_matching_bracket_skips_strings() {
        let text = r#"{"a": "}", "b": [1]}"#;
        let t = tokens(CodeLanguage::Json, text);
        assert_eq!(matching_bracket(text, &t, 1), Some((0, text.len() - 1)));
    }

    #[test]
    fn json_and_yaml_blocks_fold() {
        let text = "{\n  \"a\": [\n    1\n  ]\n}";
        let t = tokens(CodeLanguage::Json, text);
        let f = folds(text, &t, CodeLanguage::Json);
        assert_eq!(
            f,
            vec![
                Fold {
                    line: 0,
                    first: 1,
                    last: 3
                },
                Fold {
                    line: 1,
                    first: 2,
                    last: 2
                }
            ]
        );
        let y = folds("a:\n  b: 1\n  c: 2\nd: 3", &[], CodeLanguage::Yaml);
        assert_eq!(
            y,
            vec![Fold {
                line: 0,
                first: 1,
                last: 2
            }]
        );
    }

    #[test]
    fn wiki_links_outside_code() {
        let text = "See [[Runs#Failed|the runs]] and `[[not]]`.";
        let links = wiki_links(text);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target, "Runs");
        assert_eq!(links[0].heading.as_deref(), Some("Failed"));
        assert_eq!(&text[links[0].from..links[0].to], "[[Runs#Failed|the runs]]");
        assert_eq!(wiki_query("x [[Ni", 6), Some((4, "Ni")));
    }

    #[test]
    fn search_by_case_word_and_regexp() {
        let q = |s: &str, case, regexp, word| Query {
            search: s.into(),
            case,
            regexp,
            word,
        };
        assert_eq!(matches("Run run rerun", &q("run", false, false, false)).len(), 3);
        assert_eq!(matches("Run run rerun", &q("run", true, false, false)).len(), 2);
        assert_eq!(matches("Run run rerun", &q("run", false, false, true)).len(), 2);
        assert_eq!(matches("a1 b22", &q("\\d+", false, true, false)), vec![(1, 2), (4, 6)]);
        assert_eq!(matches("a\nb = 1\nb", &q("^b$", false, true, false)), vec![(8, 9)]);
        assert_eq!(matches("a\nb", &q("\\n", false, false, false)), vec![(1, 2)]);
        // letters whose lower case is longer or shorter keep their own places
        let text = "\u{130}\u{1e9e} run";
        assert_eq!(matches(text, &q("RUN", false, false, false)), vec![(6, 9)]);
    }

    #[test]
    fn a_replacement_takes_the_parts_of_its_match() {
        let query = |search: &str, regexp| Query {
            search: search.into(),
            regexp,
            ..Query::default()
        };
        let text = "retries: 3";
        let regexp = query("(\\w+): (\\d)", true);
        assert_eq!(
            regexp.replacement("$2\\t$1 [$&]")(text, (0, 10)),
            "3\tretries [retries: 3]"
        );
        assert_eq!(query("retries", false).replacement("$&\\n")(text, (0, 7)), "$&\n");
    }
}
