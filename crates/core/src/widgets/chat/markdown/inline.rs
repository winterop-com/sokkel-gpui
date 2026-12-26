//! The runs of a sentence:
//!
//! - bold, italic, struck and code text
//! - links written as `[words](address)`, as `<address>`, as a bare address, or by a label that has an address in the
//!   text
//! - on request, `[[links]]` between notes, `#tags` and `@mentions`
//!
//! The code looks for every mark only one time, so the time to read a sentence increases only with its length.

use std::collections::HashMap;

use gpui::SharedString;

use super::entities::{decoded, entity};
use super::parse::{ending, label};

/// A run of a sentence and how it is set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    /// Highlighted, written `==words==`.
    pub marked: bool,
    pub code: bool,
    /// A formula, `$...$` or `\(...\)`, drawn as its source in the code face.
    pub math: bool,
    /// Where the run goes when pressed, if it is a link or a tag.
    pub link: Option<RunLink>,
}

impl Run {
    fn of(text: String) -> Self {
        Self {
            text,
            bold: false,
            italic: false,
            strike: false,
            marked: false,
            code: false,
            math: false,
            link: None,
        }
    }
}

/// Where a link goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunLink {
    /// A `[[link]]` to a note: the note it names, the heading after its `#`, and whether its words
    /// are its own label.
    Note {
        target: String,
        heading: Option<String>,
        labeled: bool,
    },
    /// A `#tag`, named without its `#`.
    Tag(String),
    /// An `@handle` naming one of the people given: the person's id.
    Mention(SharedString),
    /// A link to an address.
    Url(String),
    /// A footnote's reference, `[^label]`, by its label: drawn as its note's number when the text
    /// defines it, else as written.
    Footnote(String),
    /// An image, `![alt](address)`, by its address, with the link it stands in and the width and
    /// height it is drawn at; the run's text is its alt text.
    Image {
        address: String,
        to: Option<Box<RunLink>>,
        size: Option<(u32, Option<u32>)>,
    },
    /// The link at a footnote's end back to where it is first referred to, by its number.
    FootnoteBack(usize),
}

/// What the reader takes as links besides markdown's own.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Reading<'p> {
    /// `[[links]]` between notes.
    pub notes: bool,
    /// `#tags`.
    pub tags: bool,
    /// `@handle`s of these people.
    pub people: &'p [crate::mentions::MentionPerson],
    /// `$...$` and `\(...\)` formulas.
    pub math: bool,
    /// The addresses the text's labels name.
    pub links: Option<&'p HashMap<String, String>>,
    /// How many links' words the sentence stands in.
    pub within: usize,
}

/// The runs of a sentence: `**bold**`, `*italic*` or `_italic_`, `~~struck~~`, `` `code` ``, and
/// links written `[words](address)`, `<address>` or as a bare `https://` or `www.` address; a mark
/// left open is read as written; a link whose scheme the web keeps from being live is its words.
#[cfg(test)]
pub fn runs(text: &str) -> Vec<Run> {
    let mut read = read(text, Reading::default());
    for run in &mut read {
        if matches!(&run.link, Some(RunLink::Url(address)) if !link_allowed(address, None)) {
            run.link = None;
        }
    }
    read
}

/// The schemes a link may have when the app lists none, as react-markdown keeps them, relative
/// links among them.
const DEFAULT_SCHEMES: [&str; 7] = ["http", "https", "irc", "ircs", "mailto", "xmpp", "relative"];

/// The scheme an address names, lowercased, as a browser reads it once it has dropped spaces and
/// control characters: `relative` for a path, a query or a fragment, and `//` for an address that
/// takes only the page's scheme.
fn scheme_of(href: &str) -> String {
    let bare: String = href.chars().filter(|c| *c > ' ' && *c != '\u{7f}').collect();
    if bare.starts_with("//") || bare.starts_with("\\\\") || bare.starts_with("/\\") || bare.starts_with("\\/") {
        return "//".into();
    }
    bare.split_once(':')
        .map(|(s, _)| s)
        .filter(|s| {
            s.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && s.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
        })
        .map_or_else(|| "relative".into(), str::to_ascii_lowercase)
}

/// Whether an address runs code or carries a document of its own where it opens: a
/// `javascript:`, `vbscript:` or `data:` one, never live.
pub(super) fn never_live(href: &str) -> bool {
    matches!(scheme_of(href).as_str(), "javascript" | "vbscript" | "data")
}

/// Whether a link with this address is live under the app's `schemes`, as sokkel-ui's
/// `linkAllowed`: its scheme is listed, or it is relative and `relative` is listed; without a list,
/// react-markdown's safe schemes and relative links are. An empty address, and a `javascript:`,
/// `vbscript:` or `data:` one, never is; one starting with `//` only without a list.
pub(super) fn link_allowed(href: &str, schemes: Option<&[&str]>) -> bool {
    if href.trim().is_empty() {
        return false;
    }
    if never_live(href) {
        return false;
    }
    let scheme = scheme_of(href);
    if scheme == "//" {
        return schemes.is_none();
    }
    match schemes {
        Some(listed) => listed.iter().any(|s| s.eq_ignore_ascii_case(&scheme)),
        None => DEFAULT_SCHEMES.contains(&scheme.as_str()),
    }
}

/// The marks that may stand before a `#tag`.
fn opens_tag(c: char) -> bool {
    c.is_whitespace() || "([{\"'\u{201c}\u{2018}".contains(c) || Style::of(c).is_some()
}

/// A letter with its combining marks (so `#हिंदी` and `#नमस्ते` are one tag each), a digit, `_`, `/`
/// or `-`, as sokkel-design's markdown tree reads a tag.
fn tag_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '/' | '-') || mark(c)
}

/// The marks that may stand before a bare address.
fn opens_address(c: char) -> bool {
    c.is_whitespace() || "*_~(".contains(c) || Style::of(c).is_some()
}

/// The marks of emphasis a tree or HTML gives, which stand wherever they are written: the private
/// characters that turn each on and off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Style {
    Bold,
    Italic,
    Strike,
    Marked,
}

impl Style {
    const ALL: [Self; 4] = [Self::Bold, Self::Italic, Self::Strike, Self::Marked];

    pub(super) const fn on(self) -> char {
        ['\u{e004}', '\u{e006}', '\u{e008}', '\u{e00a}'][self as usize]
    }

    pub(super) const fn off(self) -> char {
        ['\u{e005}', '\u{e007}', '\u{e009}', '\u{e00b}'][self as usize]
    }

    /// What a character turns, and whether on.
    fn of(c: char) -> Option<(Self, bool)> {
        let one = Self::ALL.into_iter().find(|one| c == one.on() || c == one.off())?;
        Some((one, c == one.on()))
    }
}

/// Words within a link's words are read so deep, an image's in a link's among them.
const WITHIN: usize = 3;

pub(super) fn read(text: &str, reading: Reading<'_>) -> Vec<Run> {
    let chars: Vec<char> = text.chars().collect();
    let mut reader = Reader::new(&chars, reading);
    reader.read();
    joined(reader.items, reader.marks)
}

/// The words of a sentence without its marks, a note's reference left out.
pub(super) fn plain(text: &str, links: &HashMap<String, String>) -> String {
    let reading = Reading {
        notes: true,
        links: Some(links),
        ..Reading::default()
    };
    let read = read(text, reading).into_iter();
    read.filter(|run| !matches!(run.link, Some(RunLink::Footnote(_))))
        .map(|run| run.text)
        .collect()
}

/// A run of `*`, `_`, `~~` or `==` that may open or close.
struct Mark {
    c: char,
    len: usize,
    left: usize,
    opens: bool,
    closes: bool,
    opened: [usize; 4],
    closed: [usize; 4],
}

enum Item {
    Run(Run),
    Mark(usize),
    Style(Style, bool),
}

/// Pairs the marks as CommonMark does: each that closes with the nearest before it that opens.
fn pair(marks: &mut [Mark]) {
    let mut open: Vec<usize> = Vec::new();
    // for each kind of closing mark, the mark no opening one stands before
    let mut bottoms: HashMap<(char, bool, usize), usize> = HashMap::new();
    for at in 0..marks.len() {
        while marks[at].closes && marks[at].left > 0 {
            let Mark { c, len, opens, .. } = marks[at];
            let key = (c, opens, len % 3);
            let bottom = bottoms.get(&key).copied().unwrap_or(0);
            let emphasis = matches!(c, '*' | '_');
            let found = open.iter().rposition(|one| {
                let other = &marks[*one];
                let uneven = emphasis
                    && (other.closes || opens)
                    && (other.len + len).is_multiple_of(3)
                    && !(other.len.is_multiple_of(3) && len.is_multiple_of(3));
                *one < bottom || other.c == c && !uneven
            });
            let Some(place) = found.filter(|place| open[*place] >= bottom) else {
                bottoms.insert(key, at);
                break;
            };
            let from = open[place];
            let two = marks[from].left >= 2 && marks[at].left >= 2;
            let style = match c {
                '~' => Style::Strike,
                '=' => Style::Marked,
                _ if two => Style::Bold,
                _ => Style::Italic,
            };
            let taken = if two { 2 } else { 1 };
            marks[from].opened[style as usize] += 1;
            marks[from].left -= taken;
            marks[at].closed[style as usize] += 1;
            marks[at].left -= taken;
            open.truncate(place + usize::from(marks[from].left > 0));
        }
        if marks[at].opens && marks[at].left > 0 {
            open.push(at);
        }
    }
}

/// The runs, each in the marks around it, text next to text in the same marks one run.
fn joined(items: Vec<Item>, mut marks: Vec<Mark>) -> Vec<Run> {
    pair(&mut marks);
    let mut on = [0usize; 4];
    let mut out: Vec<Run> = Vec::new();
    let mut push = |mut run: Run, on: &[usize; 4]| {
        let own = run.code || run.math || matches!(run.link, Some(RunLink::Footnote(_) | RunLink::Image { .. }));
        if !own {
            run.bold |= on[Style::Bold as usize] > 0;
            run.italic |= on[Style::Italic as usize] > 0;
            run.strike |= on[Style::Strike as usize] > 0;
            run.marked |= on[Style::Marked as usize] > 0;
        }
        let words = !own && run.link.is_none();
        match out.last_mut() {
            Some(last)
                if words
                    && !last.code
                    && !last.math
                    && last.link.is_none()
                    && (last.bold, last.italic, last.strike, last.marked)
                        == (run.bold, run.italic, run.strike, run.marked) =>
            {
                last.text.push_str(&run.text);
            }
            _ => out.push(run),
        }
    };
    for item in items {
        match item {
            Item::Run(run) => push(run, &on),
            Item::Style(style, true) => on[style as usize] += 1,
            Item::Style(style, false) => on[style as usize] = on[style as usize].saturating_sub(1),
            Item::Mark(at) => {
                let mark = &marks[at];
                for (on, closed) in on.iter_mut().zip(mark.closed) {
                    *on = on.saturating_sub(closed);
                }
                if mark.left > 0 {
                    push(Run::of(mark.c.to_string().repeat(mark.left)), &on);
                }
                for (on, opened) in on.iter_mut().zip(mark.opened) {
                    *on += opened;
                }
            }
        }
    }
    out
}

/// Where each `[` and `(` is closed, those in code and those escaped apart.
struct Pairs {
    square: Vec<u32>,
    round: Vec<u32>,
    /// Where the runs of so many ticks start.
    ticks: HashMap<usize, Vec<usize>>,
}

impl Pairs {
    fn new(chars: &[char]) -> Self {
        let mut ticks: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut at = 0;
        while at < chars.len() {
            let run = chars[at..].iter().take_while(|c| **c == '`').count();
            if run > 0 {
                ticks.entry(run).or_default().push(at);
            }
            at += run.max(1);
        }
        let any = |c: char| if chars.contains(&c) { chars.len() } else { 0 };
        let mut pairs = Self {
            square: vec![0; any('[')],
            round: vec![0; any('(')],
            ticks,
        };
        if pairs.square.is_empty() {
            return pairs;
        }
        let (mut squares, mut rounds) = (Vec::new(), Vec::new());
        let mut at = 0;
        while at < chars.len() {
            match chars[at] {
                '\\' if chars.get(at + 1).is_some_and(char::is_ascii_punctuation) => at += 1,
                '`' => {
                    let ticks = chars[at..].iter().take_while(|c| **c == '`').count();
                    at = pairs.code(at, ticks).unwrap_or(at) + ticks - 1;
                }
                '[' => squares.push(at),
                ']' => {
                    if let Some(open) = squares.pop() {
                        pairs.square[open] = at as u32;
                    }
                }
                '(' => rounds.push(at),
                ')' => {
                    if let Some(open) = rounds.pop() {
                        pairs.round[open] = at as u32;
                    }
                }
                _ => {}
            }
            at += 1;
        }
        pairs
    }

    /// Where the code opened by so many ticks closes: at the next run of as many.
    fn code(&self, at: usize, ticks: usize) -> Option<usize> {
        let runs = self.ticks.get(&ticks)?;
        runs.get(runs.partition_point(|run| *run < at + ticks)).copied()
    }

    fn square(&self, at: usize) -> Option<usize> {
        self.square
            .get(at)
            .map(|close| *close as usize)
            .filter(|close| *close > 0)
    }

    fn round(&self, at: usize) -> Option<usize> {
        self.round
            .get(at)
            .map(|close| *close as usize)
            .filter(|close| *close > 0)
    }
}

struct Reader<'a> {
    chars: &'a [char],
    reading: Reading<'a>,
    pairs: Pairs,
    items: Vec<Item>,
    marks: Vec<Mark>,
    current: String,
    /// The kinds of formula that close no more: `$`, `$$` and `\(`.
    unclosed: [bool; 3],
    /// A stretch without a space or a `<`: where it was looked at from, and its end.
    stretch: (usize, usize),
}

impl<'a> Reader<'a> {
    fn new(chars: &'a [char], reading: Reading<'a>) -> Self {
        Self {
            chars,
            reading,
            pairs: Pairs::new(chars),
            items: Vec::new(),
            marks: Vec::new(),
            current: String::new(),
            unclosed: [false; 3],
            stretch: (0, 0),
        }
    }

    fn push(&mut self) {
        if !self.current.is_empty() {
            let text = std::mem::take(&mut self.current);
            self.items.push(Item::Run(Run::of(text)));
        }
    }

    fn put(&mut self, run: Run) {
        self.push();
        self.items.push(Item::Run(run));
    }

    fn text(&self, from: usize, to: usize) -> String {
        self.chars[from..to].iter().collect()
    }

    fn starts(&self, at: usize, word: &str) -> bool {
        word.chars()
            .enumerate()
            .all(|(k, w)| self.chars.get(at + k).map(|c| c.to_ascii_lowercase()) == Some(w))
    }

    /// Words read as a sentence of their own, each run a part of the link; within another link the
    /// words alone.
    fn link(&mut self, from: usize, to: usize, link: RunLink) {
        self.push();
        let within = Reading {
            within: self.reading.within + 1,
            ..Reading::default()
        };
        let link = (self.reading.within == 0).then_some(link);
        for mut run in read(&self.text(from, to), within) {
            match &mut run.link {
                Some(RunLink::Image { to, .. }) => *to = link.clone().map(Box::new),
                own => *own = link.clone(),
            }
            self.items.push(Item::Run(run));
        }
    }

    /// A formula at `at`: `$...$` as Pandoc reads it (a non-space after the opening `$`, a non-space
    /// before the closing one and no digit after it, so prices stay prices), `$$...$$` inside a
    /// sentence, or `\(...\)`; the formula and where the text goes on after it.
    fn formula(&mut self, at: usize) -> Option<(String, usize)> {
        let chars = self.chars;
        let (kind, from) = match (chars[at], chars.get(at + 1)) {
            ('\\', Some('(')) => (2, at + 2),
            ('$', Some('$')) => (1, at + 2),
            ('$', _) => (0, at + 1),
            _ => return None,
        };
        let next = chars.get(from)?;
        if self.unclosed[kind] || kind < 2 && (next.is_whitespace() || *next == '$') {
            return None;
        }
        let closes = |end: usize| match kind {
            2 => chars[end] == '\\' && chars.get(end + 1) == Some(&')'),
            _ => {
                let after = end + kind + 1;
                chars[end] == '$'
                    && (kind == 0 || chars.get(end + 1) == Some(&'$'))
                    && !chars[end - 1].is_whitespace()
                    && chars[end - 1] != '\\'
                    && !chars.get(after).is_some_and(char::is_ascii_digit)
                    && !(kind == 0 && chars.get(after) == Some(&'$'))
            }
        };
        let Some(end) = (from + usize::from(kind < 2)..chars.len()).find(|end| closes(*end)) else {
            self.unclosed[kind] = true;
            return None;
        };
        let formula = self.text(from, end);
        Some((formula.trim().to_owned(), end + if kind == 0 { 1 } else { 2 }))
    }

    /// `[[target#heading|label]]` at `at`: what stands between its brackets, and where it ends.
    fn double(&self, at: usize) -> Option<(String, usize)> {
        let from = at + 2;
        let len = self.chars[from..].iter().position(|c| matches!(c, '[' | ']' | '\n'))?;
        let end = from + len;
        (self.chars[end] == ']' && self.chars.get(end + 1) == Some(&']')).then(|| (self.text(from, end), end + 2))
    }

    /// `![[file.png|300]]`: an image at that size, or a link to another file. A note is left to its
    /// link.
    fn file(&mut self, at: usize) -> Option<usize> {
        let (inside, end) = self.double(at + 1)?;
        let (target, words) = inside.split_once('|').unwrap_or((&inside, ""));
        let (target, words) = (target.trim(), words.trim());
        let ending = ending(target)?;
        let whole = |words: &str| words.parse::<u32>().ok().filter(|n| (1..=10_000).contains(n));
        let size = match words.split_once('x') {
            Some((width, height)) => whole(width)
                .zip(whole(height))
                .map(|(width, height)| (width, Some(height))),
            None => whole(words).map(|width| (width, None)),
        };
        let own = if size.is_some() || words.is_empty() {
            target
        } else {
            words
        };
        let link = if IMAGES.contains(&ending.as_str()) {
            RunLink::Image {
                address: target.to_owned(),
                to: None,
                size,
            }
        } else {
            RunLink::Url(target.to_owned())
        };
        self.put(Run {
            link: Some(link),
            ..Run::of(own.to_owned())
        });
        Some(end)
    }

    fn note(&mut self, at: usize) -> Option<usize> {
        let (inside, end) = self.double(at)?;
        let (name, label) = match inside.split_once('|') {
            Some((name, label)) => (name, Some(label.trim()).filter(|l| !l.is_empty())),
            None => (inside.as_str(), None),
        };
        let (target, heading) = match name.split_once('#') {
            Some((target, heading)) => (target.trim(), Some(heading.trim()).filter(|h| !h.is_empty())),
            None => (name.trim(), None),
        };
        if target.is_empty() {
            // a heading of no note is words, never a tag
            self.put(Run::of(self.text(at, end)));
            return Some(end);
        }
        let words = match (label, heading) {
            (Some(label), _) => label.to_owned(),
            (None, Some(heading)) => format!("{target} \u{203a} {heading}"),
            (None, None) => target.to_owned(),
        };
        self.put(Run {
            link: Some(RunLink::Note {
                target: target.to_owned(),
                heading: heading.map(str::to_owned),
                labeled: label.is_some(),
            }),
            ..Run::of(words)
        });
        Some(end)
    }

    /// A footnote's reference, `[^label]`, not a definition's `[^label]:`.
    fn footnote(&mut self, at: usize) -> Option<usize> {
        let from = at + 2;
        let len = self.chars[from..]
            .iter()
            .position(|c| matches!(c, '[' | ']') || c.is_whitespace())?;
        let end = from + len;
        if len == 0 || self.chars[end] != ']' || self.chars.get(end + 1) == Some(&':') {
            return None;
        }
        let label = self.text(from, end);
        self.put(Run {
            link: Some(RunLink::Footnote(label.clone())),
            ..Run::of(label)
        });
        Some(end + 1)
    }

    /// The address after words in brackets that close at `close`: `(address "title")` beside them,
    /// `[label]` or the words themselves naming one the text gives; and where it ends.
    fn address(&self, open: usize, close: usize) -> Option<(String, usize)> {
        if self.chars.get(close + 1) == Some(&'(')
            && let Some(end) = self.pairs.round(close + 1)
            && let Some(address) = destination(&self.text(close + 2, end))
        {
            return Some((address, end + 1));
        }
        let links = self.reading.links?;
        let find = |from: usize, to: usize| links.get(&label(&self.text(from, to))?).cloned();
        let named = self.chars.get(close + 1).filter(|c| **c == '[');
        match named.and_then(|_| self.pairs.square(close + 1)) {
            Some(end) if end > close + 2 => Some((find(close + 2, end)?, end + 1)),
            Some(end) => Some((find(open + 1, close)?, end + 1)),
            None => Some((find(open + 1, close)?, close + 1)),
        }
    }

    /// `![alt](address)`.
    fn image(&mut self, at: usize) -> Option<usize> {
        let close = self.pairs.square(at + 1)?;
        let (address, end) = self.address(at + 1, close)?;
        let within = Reading {
            within: self.reading.within + 1,
            ..Reading::default()
        };
        let alt = read(&self.text(at + 2, close), within).into_iter().map(|run| run.text);
        let alt = alt.collect();
        self.put(Run {
            link: Some(RunLink::Image {
                address,
                to: None,
                size: None,
            }),
            ..Run::of(alt)
        });
        Some(end)
    }

    /// `<https://example.org>` or `<ada@example.org>`.
    fn angled(&mut self, at: usize) -> Option<usize> {
        let from = at + 1;
        let len = self.chars[from..]
            .iter()
            .position(|c| matches!(c, '<' | '>') || c.is_whitespace())?;
        let end = from + len;
        if self.chars[end] != '>' {
            return None;
        }
        let inside = self.text(from, end);
        let scheme = inside.split_once(':').map(|(scheme, _)| scheme);
        let live = scheme.is_some_and(|scheme| {
            let known = |c: char| c.is_ascii_alphanumeric() || "+.-".contains(c);
            (2..=32).contains(&scheme.len())
                && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                && scheme.chars().all(known)
        });
        let address = match live {
            true => inside.clone(),
            false if self.mail(from) == Some(end) => format!("mailto:{inside}"),
            false => return None,
        };
        self.linked(inside, address);
        Some(end + 1)
    }

    /// Words that are a link as they are written.
    fn linked(&mut self, words: String, address: String) {
        self.put(Run {
            link: (self.reading.within == 0).then_some(RunLink::Url(address)),
            ..Run::of(words)
        });
    }

    /// Where a bare `https://` or `www.` address ends.
    fn bare(&mut self, at: usize) -> Option<usize> {
        let scheme = ["https://", "http://"]
            .into_iter()
            .find(|scheme| self.starts(at, scheme));
        if scheme.is_none() && !self.starts(at, "www.") {
            return None;
        }
        if !(self.stretch.0..=self.stretch.1).contains(&at) || self.stretch.1 == 0 {
            let len = self.chars[at..].iter().position(|c| c.is_whitespace() || *c == '<');
            self.stretch = (at, len.map_or(self.chars.len(), |len| at + len));
        }
        let mut end = self.stretch.1;
        let host = at + scheme.map_or(0, str::len);
        let name = &self.chars[host.min(end)..end.min(host + 255)];
        if !name.contains(&'.') || name.first() == Some(&'.') {
            return None;
        }
        // trailing marks end the sentence, not the address; a `)` only when unmatched
        let count = |c: char| self.chars[at..end].iter().filter(|one| **one == c).count();
        let mut unopened = count(')').saturating_sub(count('('));
        while end > at {
            let last = self.chars[end - 1];
            if last == ')' && unopened > 0 {
                unopened -= 1;
            } else if !"?!.,:*_~'\";".contains(last) {
                break;
            }
            end -= 1;
        }
        (end > host).then_some(end)
    }

    /// Where a mail address at `at` ends.
    fn mail(&self, at: usize) -> Option<usize> {
        let name = |c: &&char| c.is_ascii_alphanumeric() || "._+-".contains(**c);
        // no name is longer
        let mailbox = self.chars[at..].iter().take(65).take_while(name).count();
        if mailbox == 0 || self.chars.get(at + mailbox) != Some(&'@') {
            return None;
        }
        let from = at + mailbox + 1;
        let host = |c: &&char| c.is_ascii_alphanumeric() || "._-".contains(**c);
        let host: String = self.chars[from..].iter().take(256).take_while(host).collect();
        let host = host.trim_end_matches(['.', '-', '_']);
        (host.contains('.') && !host.starts_with('.')).then_some(from + host.len())
    }

    /// The `*`, `_`, `~~` or `==` at `at`, and what may stand beside them as CommonMark has it: no
    /// space after an opening one or before a closing one.
    fn emphasis(&mut self, at: usize) -> usize {
        let c = self.chars[at];
        let len = self.chars[at..].iter().take_while(|one| **one == c).count();
        let end = at + len;
        if matches!(c, '~' | '=') && len != 2 {
            self.current.extend(std::iter::repeat_n(c, len));
            return end;
        }
        let before = at.checked_sub(1).map_or(' ', |at| self.chars[at]);
        let after = self.chars.get(end).copied().unwrap_or(' ');
        let (left, right) = match c {
            '=' => (!after.is_whitespace(), !before.is_whitespace()),
            _ => (
                !after.is_whitespace() && (!punctuation(after) || before.is_whitespace() || punctuation(before)),
                !before.is_whitespace() && (!punctuation(before) || after.is_whitespace() || punctuation(after)),
            ),
        };
        // an underscore inside a word is the word's
        let (opens, closes) = match c {
            '_' => (
                left && (!right || punctuation(before)),
                right && (!left || punctuation(after)),
            ),
            _ => (left, right),
        };
        if !opens && !closes {
            self.current.extend(std::iter::repeat_n(c, len));
            return end;
        }
        self.push();
        self.items.push(Item::Mark(self.marks.len()));
        self.marks.push(Mark {
            c,
            len,
            left: len,
            opens,
            closes,
            opened: [0; 4],
            closed: [0; 4],
        });
        end
    }

    /// What starts at `at` besides a letter, if anything does: where the text goes on after it.
    fn special(&mut self, at: usize) -> Option<usize> {
        let chars = self.chars;
        let top = self.reading.within == 0;
        let next = chars.get(at + 1).copied();
        if self.reading.math
            && matches!(chars[at], '\\' | '$')
            && let Some((formula, end)) = self.formula(at)
        {
            self.put(Run {
                math: true,
                ..Run::of(formula)
            });
            return Some(end);
        }
        match chars[at] {
            // an escaped mark is its character
            '\\' => {
                let next = next.filter(char::is_ascii_punctuation)?;
                self.current.push(next);
                Some(at + 2)
            }
            '`' => {
                let ticks = chars[at..].iter().take_while(|c| **c == '`').count();
                let Some(close) = self.pairs.code(at, ticks) else {
                    self.current.extend(std::iter::repeat_n('`', ticks));
                    return Some(at + ticks);
                };
                let mut code = self.text(at + ticks, close);
                if code.len() > 2 && code.starts_with(' ') && code.ends_with(' ') && !code.trim().is_empty() {
                    code = code[1..code.len() - 1].to_owned();
                }
                self.put(Run {
                    code: true,
                    ..Run::of(code)
                });
                Some(close + ticks)
            }
            '&' => {
                let (named, len) = entity(chars[at..].iter().copied())?;
                self.current.push_str(&named);
                Some(at + len)
            }
            '!' if next == Some('[') => {
                if self.reading.notes && chars.get(at + 2) == Some(&'[') {
                    // an embedded note inside a sentence is its link, as the web draws one with no
                    // `embed`
                    return self.file(at).or_else(|| self.note(at + 1));
                }
                if self.reading.within >= WITHIN {
                    return None;
                }
                self.image(at)
            }
            '[' => {
                if self.reading.notes
                    && next == Some('[')
                    && let Some(end) = self.note(at)
                {
                    return Some(end);
                }
                if top
                    && next == Some('^')
                    && let Some(end) = self.footnote(at)
                {
                    return Some(end);
                }
                if self.reading.within >= WITHIN {
                    return None;
                }
                let close = self.pairs.square(at)?;
                let (address, end) = self.address(at, close)?;
                self.link(at + 1, close, RunLink::Url(address));
                Some(end)
            }
            '<' => self.angled(at),
            '@' => {
                let span = crate::mentions::mention_at(chars, at, self.reading.people)?;
                let words = self.text(span.start, span.end);
                self.put(Run {
                    link: Some(RunLink::Mention(span.id)),
                    ..Run::of(words)
                });
                Some(span.end)
            }
            '#' if self.reading.tags && (at == 0 || opens_tag(chars[at - 1])) => {
                let len = chars[at + 1..].iter().take_while(|c| tag_char(**c)).count();
                let tag = self.text(at + 1, at + 1 + len);
                tag.contains(|c: char| c.is_alphabetic() || c == '_').then_some(())?;
                self.put(Run {
                    link: Some(RunLink::Tag(tag.clone())),
                    ..Run::of(format!("#{tag}"))
                });
                Some(at + 1 + len)
            }
            '*' | '_' | '~' | '=' => Some(self.emphasis(at)),
            'h' | 'H' | 'w' | 'W' if top && (at == 0 || opens_address(chars[at - 1])) => {
                let end = self.bare(at)?;
                // the words are the address as written, marks and all
                let words = self.text(at, end);
                let address = match self.starts(at, "www.") {
                    true => format!("http://{words}"),
                    false => words.clone(),
                };
                self.linked(words, address);
                Some(end)
            }
            c => {
                let (style, on) = Style::of(c)?;
                self.push();
                self.items.push(Item::Style(style, on));
                Some(at + 1)
            }
        }
    }

    /// A bare mail address at the start of a word.
    fn mailed(&mut self, at: usize) -> Option<usize> {
        let starts = |before: char| !before.is_ascii_alphanumeric() && !".+-".contains(before);
        let word = self.chars[at].is_ascii_alphanumeric() && (at == 0 || starts(self.chars[at - 1]));
        if self.reading.within > 0 || !word {
            return None;
        }
        let end = self.mail(at)?;
        let words = self.text(at, end);
        let address = format!("mailto:{words}");
        self.linked(words, address);
        Some(end)
    }

    fn read(&mut self) {
        let mut at = 0;
        while at < self.chars.len() {
            at = match self.special(at).or_else(|| self.mailed(at)) {
                Some(end) => end,
                None => {
                    self.current.push(self.chars[at]);
                    at + 1
                }
            };
        }
        self.push();
    }
}

/// The endings of the files drawn as images.
const IMAGES: [&str; 9] = ["apng", "avif", "bmp", "gif", "jpeg", "jpg", "png", "svg", "webp"];

/// The address in a link's parentheses, a title after it left out.
fn destination(inside: &str) -> Option<String> {
    let inside = inside.trim();
    let (address, title) = match inside.strip_prefix('<') {
        Some(rest) => rest.split_once('>')?,
        None => inside.split_at(inside.find(char::is_whitespace).unwrap_or(inside.len())),
    };
    let title = title.trim();
    (title.is_empty() || title.starts_with(['"', '\'', '('])).then_some(())?;
    let mut out = String::new();
    let mut rest = address.chars();
    while let Some(c) = rest.next() {
        let escaped = rest
            .clone()
            .next()
            .filter(|next| c == '\\' && next.is_ascii_punctuation());
        out.push(escaped.unwrap_or(c));
        if escaped.is_some() {
            rest.next();
        }
    }
    Some(decoded(&out))
}

/// A combining mark.
pub(super) fn mark(c: char) -> bool {
    use unicode_general_category::{GeneralCategory as G, get_general_category};
    !c.is_ascii()
        && matches!(
            get_general_category(c),
            G::NonspacingMark | G::SpacingMark | G::EnclosingMark
        )
}

fn punctuation(c: char) -> bool {
    use unicode_general_category::{GeneralCategory as G, get_general_category};
    match c.is_ascii() {
        true => c.is_ascii_punctuation(),
        false => matches!(
            get_general_category(c),
            G::ClosePunctuation
                | G::ConnectorPunctuation
                | G::DashPunctuation
                | G::FinalPunctuation
                | G::InitialPunctuation
                | G::OpenPunctuation
                | G::OtherPunctuation
                | G::CurrencySymbol
                | G::MathSymbol
                | G::ModifierSymbol
                | G::OtherSymbol
        ),
    }
}

/// A run's text cut where `needle` stands, in any case: each piece and whether it is a match.
pub(super) fn marks(text: &str, needle: &str) -> Vec<(String, bool)> {
    let needle: Vec<char> = needle.trim().chars().flat_map(char::to_lowercase).collect();
    let chars: Vec<char> = text.chars().collect();
    let lower: Vec<char> = chars.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
    if needle.is_empty() || needle.len() > chars.len() {
        return vec![(text.to_owned(), false)];
    }
    let mut out = Vec::new();
    let mut at = 0;
    let mut i = 0;
    while i + needle.len() <= chars.len() {
        if lower[i..i + needle.len()] == needle[..] {
            if i > at {
                out.push((chars[at..i].iter().collect(), false));
            }
            out.push((chars[i..i + needle.len()].iter().collect(), true));
            i += needle.len();
            at = i;
        } else {
            i += 1;
        }
    }
    if at < chars.len() {
        out.push((chars[at..].iter().collect(), false));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(address: &str, to: Option<&str>) -> RunLink {
        RunLink::Image {
            address: address.into(),
            to: to.map(|to| Box::new(RunLink::Url(to.into()))),
            size: None,
        }
    }

    /// The words of a sentence, those in marks between their first letters: `b(bold)`.
    fn marked(text: &str) -> String {
        let read = runs(text).into_iter().map(|run| {
            let on = [(run.bold, 'b'), (run.italic, 'i'), (run.strike, 's'), (run.marked, 'm')];
            let on: String = on.iter().filter(|(on, _)| *on).map(|(_, name)| name).collect();
            match on.is_empty() {
                true => run.text,
                false => format!("{on}({})", run.text),
            }
        });
        read.collect()
    }

    #[test]
    fn marks_beside_spaces_are_words() {
        for text in [
            "5 * 3 * 2 = 30",
            "*.rs and *.toml",
            "a == b and c == d",
            "Use ** or `**` or ** here",
            "a * b",
            "~~ no ~~",
            "2 ** 3",
        ] {
            assert_eq!(marked(text), text.replace('`', ""));
        }
        assert_eq!(marked("*a **b** c* and ***both***"), "i(a )bi(b)i( c) and bi(both)");
        assert_eq!(
            marked("**a *b***, _snake_case_ and __init__"),
            "b(a )bi(b), i(snake_case) and b(init)"
        );
        assert_eq!(marked("==a **b** c== ~~gone~~"), "m(a )bm(b)m( c) s(gone)");
        assert_eq!(marked("**Note:** x, **\u{e5}pen**a"), "b(Note:) x, b(\u{e5}pen)a");
        assert_eq!(marked("**[the *docs*](https://example.org)**"), "b(the )bi(docs)");
    }

    #[test]
    fn a_tree_and_html_mark_words_wherever_they_stand() {
        let (on, off) = (Style::Bold.on(), Style::Bold.off());
        assert_eq!(marked(&format!("a{on} b: {off}c{off}")), "ab( b: )c");
    }

    #[test]
    fn long_sentences_of_marks_are_read_in_time() {
        let start = crate::work::Work::start();
        let people = [crate::mentions::MentionPerson::new("ada", "Ada Berg")];
        let marks = [
            "[", "[a](", "[[a", "![", "`a``", "*a_ ", "**a", "_a", "a_", "$a ", "\\(a", "<a", "&", "(www.a",
            "(http://", "a@", "a.", "@ada", "#1", "==a", "~~a", "[^a", "[a][", "a_b@", "[![",
        ];
        for mark in marks {
            let text = mark.repeat(50_000 / mark.len());
            let links = HashMap::new();
            let reading = Reading {
                notes: true,
                tags: true,
                people: &people,
                math: true,
                links: Some(&links),
                within: 0,
            };
            read(&text, reading);
            read(&format!("{text}{}", "](b)".repeat(10_000)), reading);
        }
        start.under(20);
    }

    #[test]
    fn links_are_read_as_commonmark_has_them() {
        let links = HashMap::from([("the docs".to_owned(), "https://example.org/docs".to_owned())]);
        let reading = Reading {
            links: Some(&links),
            ..Reading::default()
        };
        let read = |text: &str| -> Vec<(String, Option<RunLink>)> {
            super::read(text, reading)
                .into_iter()
                .map(|run| (run.text, run.link))
                .collect()
        };
        let docs = || Some(RunLink::Url("https://example.org/docs".into()));
        for text in ["[the docs]", "[The  docs][]"] {
            assert_eq!(read(text)[0].1, docs(), "{text}");
        }
        assert_eq!(read("[here][the docs]"), [("here".into(), docs())]);
        assert_eq!(read("[no such]"), [("[no such]".into(), None)]);
        assert_eq!(read("[a](see the docs)"), [("[a](see the docs)".into(), None)]);
        assert_eq!(
            read("[![Build](b.svg)](https://example.org)"),
            [("Build".into(), Some(image("b.svg", Some("https://example.org"))))]
        );
        let mail = |text: &str| Some(RunLink::Url(format!("mailto:{text}")));
        assert_eq!(
            read("Ask ada@example.org, or <grace@example.org>."),
            [
                ("Ask ".into(), None),
                ("ada@example.org".into(), mail("ada@example.org")),
                (", or ".into(), None),
                ("grace@example.org".into(), mail("grace@example.org")),
                (".".into(), None),
            ]
        );
        assert_eq!(read("a &lt; b &amp;&nbsp;c"), [("a < b &\u{a0}c".into(), None)]);
        assert_eq!(
            read("[a [b](c) d](e)"),
            [("a b d".into(), Some(RunLink::Url("e".into())))]
        );
    }

    #[test]
    fn embedded_files_are_images_or_links() {
        let reading = Reading {
            notes: true,
            ..Reading::default()
        };
        let read = |text: &str| super::read(text, reading).remove(0);
        let sized = |size| RunLink::Image {
            address: "chart.png".into(),
            to: None,
            size,
        };
        assert_eq!(read("![[chart.png|300]]").link, Some(sized(Some((300, None)))));
        assert_eq!(read("![[chart.png|300x200]]").link, Some(sized(Some((300, Some(200))))));
        let own = read("![[chart.png|The harbor]]");
        assert_eq!((own.text.as_str(), own.link), ("The harbor", Some(sized(None))));
        assert_eq!(read("![[runs.pdf]]").link, Some(RunLink::Url("runs.pdf".into())));
        assert!(matches!(read("![[notes.md]]").link, Some(RunLink::Note { .. })));
    }

    fn shape(read: &[Run]) -> Vec<(&str, bool, bool, bool)> {
        read.iter()
            .map(|r| (r.text.as_str(), r.bold, r.italic, r.code))
            .collect()
    }

    #[test]
    fn runs_are_read() {
        let read = runs("Press **Edit** to move `nightly-export`, *now*; a sync_inventory stays, ** stays");
        assert_eq!(
            shape(&read),
            [
                ("Press ", false, false, false),
                ("Edit", true, false, false),
                (" to move ", false, false, false),
                ("nightly-export", false, false, true),
                (", ", false, false, false),
                ("now", false, true, false),
                ("; a sync_inventory stays, ** stays", false, false, false),
            ]
        );
    }

    #[test]
    fn links_notes_and_tags_are_read() {
        let read = super::read(
            "See [[Retry a run]], [[Runbooks#Steps]], [[harbor|the harbor]], [the **docs**](https://example.org/docs \"Docs\"), https://example.org/runs. and #welcome, not `[[code]]` nor #1",
            Reading {
                notes: true,
                tags: true,
                ..Default::default()
            },
        );
        let links: Vec<(&str, Option<&RunLink>)> = read
            .iter()
            .filter(|r| r.link.is_some())
            .map(|r| (r.text.as_str(), r.link.as_ref()))
            .collect();
        assert_eq!(
            links,
            [
                (
                    "Retry a run",
                    Some(&RunLink::Note {
                        target: "Retry a run".into(),
                        heading: None,
                        labeled: false,
                    })
                ),
                (
                    "Runbooks \u{203a} Steps",
                    Some(&RunLink::Note {
                        target: "Runbooks".into(),
                        heading: Some("Steps".into()),
                        labeled: false,
                    })
                ),
                (
                    "the harbor",
                    Some(&RunLink::Note {
                        target: "harbor".into(),
                        heading: None,
                        labeled: true,
                    })
                ),
                ("the ", Some(&RunLink::Url("https://example.org/docs".into()))),
                ("docs", Some(&RunLink::Url("https://example.org/docs".into()))),
                (
                    "https://example.org/runs",
                    Some(&RunLink::Url("https://example.org/runs".into()))
                ),
                ("#welcome", Some(&RunLink::Tag("welcome".into()))),
            ]
        );
        assert!(read.iter().any(|r| r.code && r.text == "[[code]]"));
        assert!(read.iter().any(|r| r.text.contains("#1")));
    }

    #[test]
    fn a_tag_reads_letters_with_their_combining_marks() {
        let read = super::read(
            "Tags: #हिंदी, #ภาษาไทย and #नमस्ते.",
            Reading {
                notes: false,
                tags: true,
                ..Default::default()
            },
        );
        let tags: Vec<&RunLink> = read.iter().filter_map(|r| r.link.as_ref()).collect();
        assert_eq!(
            tags,
            [
                &RunLink::Tag("हिंदी".into()),
                &RunLink::Tag("ภาษาไทย".into()),
                &RunLink::Tag("नमस्ते".into()),
            ]
        );
    }

    #[test]
    fn a_link_to_a_script_is_its_words() {
        let read = runs("[run](javascript:alert(1))");
        assert!(read.iter().all(|r| r.link.is_none()));
        // the address's parentheses are its own, balanced inside it
        assert_eq!(read.iter().map(|r| r.text.as_str()).collect::<String>(), "run");
        assert_eq!(
            runs("[docs](https://example.org/a_(b)) after")[0].link,
            Some(RunLink::Url("https://example.org/a_(b)".into()))
        );
    }

    #[test]
    fn formulas_are_read_as_pandoc_reads_a_dollar() {
        let math = Reading {
            math: true,
            ..Reading::default()
        };
        let text = "A share, $f = \\frac{n_\\text{failed}}{n}$, and \\(x^2\\); \"costs $5 and $10\" stays prices.";
        let read = read(text, math);
        let formulas: Vec<&str> = read.iter().filter(|r| r.math).map(|r| r.text.as_str()).collect();
        assert_eq!(formulas, ["f = \\frac{n_\\text{failed}}{n}", "x^2"]);
        assert!(
            read.iter()
                .any(|r| r.text.contains("\"costs $5 and $10\" stays prices."))
        );
        assert!(super::read("a $x$ b", Reading::default()).iter().all(|r| !r.math));
    }

    #[test]
    fn marks_are_found_in_any_case() {
        assert_eq!(
            marks("Started Start here.", "start here"),
            [
                ("Started ".to_owned(), false),
                ("Start here".to_owned(), true),
                (".".to_owned(), false)
            ]
        );
    }

    #[test]
    fn footnote_references_and_images_are_read() {
        let read = runs("Twice[^a] ![Runs by state](runs.svg) [^b]: not a reference");
        let links: Vec<(&str, Option<&RunLink>)> = read.iter().map(|r| (r.text.as_str(), r.link.as_ref())).collect();
        assert_eq!(
            links,
            vec![
                ("Twice", None),
                ("a", Some(&RunLink::Footnote("a".into()))),
                (" ", None),
                ("Runs by state", Some(&image("runs.svg", None))),
                (" [^b]: not a reference", None),
            ]
        );
    }
}
