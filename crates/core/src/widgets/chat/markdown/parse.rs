//! The blocks of a markdown text, as GitHub-flavored markdown reads them:
//!
//! - headings (`#` and underlined) and paragraphs
//! - bullet, numbered and task lists, whose items can contain blocks of their own
//! - quotes, and the callouts that are written as quotes
//! - fenced and indented code, and display math
//! - horizontal lines, tables, and the addresses that links name
//!
//! Raw HTML is read as paragraphs unless the app allows it. Linked notes are read as their vaults write them. A YAML
//! frontmatter block at the top and every HTML or `%%` comment are left out. The marker of a callout can have a title
//! and a fold. A `![[Note]]` that is alone on its lines embeds the note.
//!
//! The text can come from anyone. Thus the depth of nested blocks has a limit, and deeper content becomes words. The
//! code never looks for a mark two times in the same lines.

use std::borrow::Cow;
use std::collections::HashMap;

use super::html::Html;
use super::inline::{mark, plain};

/// The most quotes, lists and notes within each other that are drawn as such.
pub(super) const NESTED: usize = 20;

/// One block of a markdown text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading(u8, String),
    Paragraph(String),
    /// A list's items, numbered from the first's number when `Some`.
    List(Option<u32>, Vec<ListItem>),
    /// A quote's blocks; a callout when its first line is `[!NOTE]`, `[!TIP]` and so on.
    Quote(Option<CalloutHead>, Vec<Block>),
    /// A `![[Note#Heading]]` standing alone: the note it names, and the heading after its `#`.
    Embed(String, Option<String>),
    /// A fenced block of code: the language its fence names (empty when none) and its text.
    Code(String, String),
    /// A horizontal rule.
    Rule,
    /// A table: each column's alignment, the head row's cells and the body's rows, one as short as it
    /// is written.
    Table(Vec<ColumnAlign>, Vec<String>, Vec<Vec<String>>),
    /// A footnote's definition, `[^label]: words`: its label and its blocks, drawn with the notes
    /// at the text's end rather than where it is written.
    Footnote(String, Vec<Block>),
    /// A display formula, `$$`, `\[` or a `math` fence on lines of their own: the formula, and the
    /// text as written (its lines joined by spaces), read as a paragraph where math is off; a
    /// fence's is empty, as it is a code block then.
    Math(String, String),
    /// `<!-- part:ID -->` on a line of its own between blank lines: the app's own part by its ID,
    /// read when the app gives parts.
    Part(String),
}

/// Where a part's marker stood in a sentence: its ID between these two marks, each of its
/// characters moved into a private plane so no markdown mark reads it.
const PART_OPEN: char = '\u{e001}';
const PART_CLOSE: char = '\u{e002}';
const PART_PLANE: u32 = 0xF0000;

/// A line break in a sentence, markdown's hard break (two spaces or a backslash ending a line) or
/// HTML's `br`: drawn as a new line, never as a space.
pub(super) const BREAK: char = '\u{e003}';

/// The characters the reader gives a meaning of its own, from [`PART_OPEN`]'s neighbor for a note's
/// link back to the marks of `inline`.
const OWN: std::ops::RangeInclusive<char> = '\u{e000}'..='\u{e00f}';

/// What a comment leaves of a line it stood on alone: neither words nor a blank line.
const GONE: &str = "\u{e00f}";

/// A text without the characters the reader means something by.
pub(super) fn foreign(text: &str) -> Cow<'_, str> {
    match text.contains(|c| OWN.contains(&c)) {
        true => Cow::Owned(text.replace(|c| OWN.contains(&c), "\u{fffd}")),
        false => Cow::Borrowed(text),
    }
}

/// A paragraph's lines as one sentence: joined by a space, or by nothing after a line break, one
/// ending the last line dropped.
fn joined(lines: &[String]) -> String {
    let mut text = String::new();
    for (k, line) in lines.iter().enumerate() {
        if !text.is_empty() && !text.ends_with(BREAK) {
            text.push(' ');
        }
        // a backslash's break: the backslash goes, but at the paragraph's end it stays as written
        match line.strip_suffix(BREAK).and_then(|l| l.strip_suffix('\\')) {
            Some(bare) if k + 1 < lines.len() => {
                text.push_str(bare);
                text.push(BREAK);
            }
            _ => text.push_str(line),
        }
    }
    text.trim_end_matches(BREAK).to_owned()
}

/// A paragraph's line as it is kept: trimmed, a hard break at its end read as [`BREAK`].
fn kept_line(line: &str) -> String {
    let bare = line.trim_end_matches([' ', '\t']);
    let slashes = bare.len() - bare.trim_end_matches('\\').len();
    let trimmed = line.trim();
    if slashes % 2 == 1 || (line.ends_with("  ") && !trimmed.is_empty()) {
        format!("{trimmed}{BREAK}")
    } else {
        trimmed.to_owned()
    }
}

/// A part's marker as it stands in a read sentence.
pub(super) fn part_mark(id: &str) -> String {
    let mut out = String::from(PART_OPEN);
    out.extend(id.chars().filter_map(|c| char::from_u32(PART_PLANE + c as u32)));
    out.push(PART_CLOSE);
    out
}

/// A sentence without the parts' marks in it, and the IDs of those parts in order.
pub(super) fn take_parts(text: &str) -> (String, Vec<String>) {
    if !text.contains(PART_OPEN) {
        return (text.to_owned(), Vec::new());
    }
    let mut kept = String::new();
    let mut ids = Vec::new();
    let mut id: Option<String> = None;
    for c in text.chars() {
        match (&mut id, c) {
            (None, PART_OPEN) => id = Some(String::new()),
            (Some(_), PART_CLOSE) => ids.extend(id.take()),
            (Some(id), c) => id.extend(char::from_u32((c as u32).wrapping_sub(PART_PLANE))),
            (None, c) => kept.push(c),
        }
    }
    (kept, ids)
}

/// A part's marker at the start of `rest`, `<!-- word:ID -->` with the ID of letters, digits,
/// `-`, `_`, `.` and `:`: the ID and the marker's length.
fn part_marker(rest: &str, word: &str) -> Option<(String, usize)> {
    let inner = rest.strip_prefix("<!--")?;
    let end = inner.find("-->")?;
    let body = inner[..end].trim();
    let id = body.strip_prefix(word)?.strip_prefix(':')?;
    (!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c)))
        .then(|| (id.to_owned(), 4 + end + 3))
}

/// How a table's column stands its cells, as its delimiter row's colons say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColumnAlign {
    #[default]
    Start,
    Center,
    End,
}

/// One item of a list: its blocks, the first paragraph set beside the marker, and whether it is a
/// task, checked or not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListItem {
    pub task: Option<bool>,
    pub blocks: Vec<Block>,
}

#[cfg(test)]
impl ListItem {
    /// An item of one paragraph.
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            task: None,
            blocks: vec![Block::Paragraph(text.into())],
        }
    }
}

/// The kinds of callout a quote becomes when its first line is `[!NOTE]`, `[!TIP]` and so on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Callout {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

/// A callout's head: its kind, the title its marker's line gives (or a further marker's own word),
/// and, when the marker is followed by `-` or `+`, whether it starts open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalloutHead {
    pub kind: Callout,
    pub title: Option<String>,
    pub fold: Option<bool>,
}

/// The kind each callout marker draws, as sokkel-ui's `CALLOUT_MARKERS`: GitHub's five as
/// themselves, and the further markers notes use as the one of the five nearest it.
fn callout_kind(marker: &str) -> Option<Callout> {
    Some(match marker {
        "note" | "info" | "todo" | "abstract" | "summary" | "tldr" | "example" | "quote" | "cite" => Callout::Note,
        "tip" | "hint" | "success" | "check" | "done" => Callout::Tip,
        "important" | "question" | "help" | "faq" => Callout::Important,
        "warning" | "attention" => Callout::Warning,
        "caution" | "danger" | "error" | "failure" | "fail" | "missing" | "bug" => Callout::Caution,
        _ => return None,
    })
}

/// The YAML frontmatter of a text, as in sokkel-ui's `splitFrontmatter`. It has `---` on the first line and then lines
/// that read as properties. A `---` or `...` on a line of its own ends it. The result is the YAML (`None` if there is
/// none) and the text after it.
pub fn split_frontmatter(text: &str) -> (Option<&str>, &str) {
    let Some(first) = text.lines().next() else {
        return (None, text);
    };
    if first.trim_end() != "---" {
        return (None, text);
    }
    let mut at = first.len()
        + text[first.len()..]
            .chars()
            .take_while(|c| *c == '\r' || *c == '\n')
            .take(1)
            .count();
    if text[first.len()..].starts_with("\r\n") {
        at = first.len() + 2;
    }
    let start = at;
    while at <= text.len() {
        let end = text[at..].find('\n').map_or(text.len(), |n| at + n);
        let line = text[at..end].trim_end_matches('\r');
        if line.trim_end() == "---" || line.trim_end() == "..." {
            let yaml = text[start..at].trim_end_matches(['\n', '\r']);
            if !yaml.trim().is_empty() && !yaml.lines().all(property_line) {
                return (None, text);
            }
            let after = (end + 1).min(text.len());
            return (Some(yaml), &text[after..]);
        }
        if end >= text.len() {
            break;
        }
        at = end + 1;
    }
    (None, text)
}

/// A line that reads as YAML properties: blank, a comment, indented, a list item, or a key of up
/// to four words and a colon, as sokkel-ui's `PROPERTY_LINE`.
fn property_line(line: &str) -> bool {
    if line.trim().is_empty() || line.starts_with(char::is_whitespace) || line.starts_with('#') {
        return true;
    }
    if line == "-" || line.starts_with("- ") {
        return true;
    }
    let keyed = |key: &str| {
        let words: Vec<&str> = key.split(' ').collect();
        let letter = |c: char| c.is_alphanumeric() || "_.-".contains(c) || mark(c);
        words.len() <= 4 && words.iter().all(|w| !w.is_empty() && w.chars().all(letter))
    };
    let Some((key, rest)) = line.split_once(':') else {
        return false;
    };
    let rest_ok = rest.is_empty() || rest.starts_with(char::is_whitespace);
    let quoted = (key.starts_with('"') && key.ends_with('"') && key.len() > 1)
        || (key.starts_with('\'') && key.ends_with('\'') && key.len() > 1);
    rest_ok && (quoted || keyed(key))
}

/// The properties of a frontmatter in order, each value as one line, as the web reads them with its YAML reader. A list
/// (`[a, b]` or `- a` lines below the key) becomes one line with commas. A quoted scalar loses its quotes, and any
/// other value stays as written.
pub fn frontmatter_properties(yaml: &str) -> Vec<(String, String)> {
    fn scalar(value: &str) -> String {
        let value = value.trim();
        let value = match value.find(" #") {
            Some(at) if !value.starts_with(['"', '\'']) => value[..at].trim_end(),
            _ => value,
        };
        if value.len() > 1
            && ((value.starts_with('"') && value.ends_with('"')) || (value.starts_with('\'') && value.ends_with('\'')))
        {
            return value[1..value.len() - 1].to_owned();
        }
        if value == "~" || value == "null" {
            return "null".into();
        }
        value.to_owned()
    }
    let mut out: Vec<(String, String)> = Vec::new();
    let mut items: Option<Vec<String>> = None;
    for line in yaml.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let trimmed = line.trim_start();
        if let Some(list) = items.as_mut()
            && (trimmed == "-" || trimmed.starts_with("- "))
        {
            list.push(scalar(trimmed.trim_start_matches('-')));
            continue;
        }
        if let Some(list) = items.take()
            && let Some(last) = out.last_mut()
        {
            last.1 = list.join(", ");
        }
        if line.starts_with(char::is_whitespace) {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = scalar(key);
        let value = value.trim();
        if value.is_empty() {
            out.push((key, "null".into()));
            items = Some(Vec::new());
        } else if value.starts_with('[') && value.ends_with(']') {
            let inner = &value[1..value.len() - 1];
            let list: Vec<String> = inner.split(',').map(scalar).filter(|v| !v.is_empty()).collect();
            out.push((key, list.join(", ")));
        } else {
            out.push((key, scalar(value)));
        }
    }
    if let Some(list) = items
        && !list.is_empty()
        && let Some(last) = out.last_mut()
    {
        last.1 = list.join(", ");
    }
    out
}

/// The part of a text below a heading, as in sokkel-ui's `markdownSection`. Give the words of the heading in any case,
/// or the id for links to it (with `-1` and up for a repeated heading). The result is the heading and the text up to
/// the next heading of the same or a higher level. It is `None` if no heading has that name.
pub fn markdown_section(text: &str, heading: &str) -> Option<String> {
    let read = lined(text);
    let mut ids = UniqueIds::default();
    let wanted = heading.trim().to_lowercase();
    let mut found: Option<(usize, u8)> = None;
    let mut end = usize::MAX;
    for (block, span) in read.blocks.iter().zip(&read.lines) {
        let Block::Heading(level, words) = block else { continue };
        match found {
            None => {
                let words = plain(words, &read.links);
                let id = ids.take(heading_id(&words));
                if words.to_lowercase() == wanted || id == wanted {
                    found = Some((span.first, *level));
                }
            }
            Some((_, of)) if *level <= of => {
                end = span.first;
                break;
            }
            _ => {}
        }
    }
    let (first, _) = found?;
    let lines: Vec<&str> = text.lines().take(end - 1).skip(first - 1).collect();
    Some(lines.join("\n").trim_end().to_owned())
}

/// The blocks of a markdown text.
#[cfg(test)]
pub fn blocks(text: &str) -> Vec<Block> {
    lined(text).blocks
}

/// The lines (from 1) a block was written on, and those of what it holds: a quote's blocks, a
/// list's items and an item's blocks, in the order the blocks hold them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lines {
    pub first: usize,
    pub last: usize,
    pub inner: Vec<Lines>,
}

/// What is read of a text besides its markdown.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Source<'a> {
    /// The word an app's part is marked with, `<!-- word:ID -->`.
    pub parts: Option<&'a str>,
    /// Raw HTML outside code.
    pub html: bool,
    /// The frontmatter as markdown rather than left out.
    pub frontmatter: bool,
    /// Display formulas.
    pub math: bool,
}

/// A text as it is read: its blocks, the lines each was written on, and the addresses its links
/// name (`[label]: address`), by label.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Text {
    pub blocks: Vec<Block>,
    pub lines: Vec<Lines>,
    pub links: HashMap<String, String>,
}

/// A text read with its formulas, as the app's own notes are.
pub(super) fn lined(text: &str) -> Text {
    read(
        text,
        Source {
            math: true,
            ..Source::default()
        },
    )
}

pub(super) fn read(text: &str, source: Source) -> Text {
    let text = &*foreign(text);
    // read as markdown, the frontmatter's lines are the text's own
    let (_, after) = split_frontmatter(text);
    let skip = match source.frontmatter {
        true => 0,
        false => text[..text.len() - after.len()].lines().count(),
    };
    let line = |(at, line): (usize, &str)| if at < skip { String::new() } else { line.to_owned() };
    let lines: Vec<String> = text.lines().enumerate().map(line).collect();
    let mut reader = Reader {
        parts: source.parts,
        comments: true,
        math: source.math,
        indented: None,
        links: HashMap::new(),
        kept: source.html.then(|| Kept {
            lines: lines.clone(),
            code: vec![false; lines.len()],
        }),
    };
    let (blocks, spans) = reader.blocks(lines, 1, 0);
    let Some(Kept { lines, code }) = reader.kept.take() else {
        return Text {
            blocks,
            lines: spans,
            links: reader.links,
        };
    };
    // the first reading found the comments and the code: the tags are read in what is left
    let mut html = Html::default();
    for (at, line) in lines.iter().enumerate() {
        if code[at] && !html.in_pre() {
            html.as_written(line, at);
        } else {
            html.line(line, at);
        }
    }
    let (lines, origin): (Vec<String>, Vec<usize>) = html.finish().into_iter().unzip();
    reader.comments = false;
    reader.links.clear();
    reader.indented = Some(origin.iter().map(|at| code[*at]).collect());
    let (blocks, mut lines) = reader.blocks(lines, 1, 0);
    remap(&mut lines, &origin);
    Text {
        blocks,
        lines,
        links: reader.links,
    }
}

/// The lines a block was read from, moved back to the lines of the text they were written on.
fn remap(spans: &mut [Lines], origin: &[usize]) {
    for span in spans {
        let at = |line: usize| origin.get(line.wrapping_sub(1)).map_or(line, |o| o + 1);
        span.first = at(span.first);
        span.last = at(span.last).max(span.first);
        remap(&mut span.inner, origin);
    }
}

/// The lines of a raw HTML block, read as the markdown it looks like.
pub(super) fn with_html(lines: Vec<String>) -> Vec<String> {
    let mut reader = Html::default();
    for (at, line) in lines.iter().enumerate() {
        reader.line(line, at);
    }
    reader.finish().into_iter().map(|(line, _)| line).collect()
}

/// The blocks of a raw HTML block of a tree.
pub(super) fn html_blocks(value: &str) -> Text {
    let lines = with_html(foreign(value).lines().map(str::to_owned).collect());
    let mut reader = Reader {
        parts: None,
        comments: true,
        math: false,
        indented: Some(Vec::new()),
        links: HashMap::new(),
        kept: None,
    };
    let (blocks, lines) = reader.blocks(lines, 1, 0);
    Text {
        blocks,
        lines,
        links: reader.links,
    }
}

/// A sentence's raw HTML read alone, as a tree's inline HTML is: every block element its words.
pub(super) fn inline_html(value: &str) -> String {
    let mut reader = Html::inline();
    reader.line(value, 0);
    reader
        .finish()
        .into_iter()
        .map(|(line, _)| line)
        .collect::<Vec<_>>()
        .concat()
}

/// The block for `line`, as a path of indexes (a list's item standing between the list and the
/// item's blocks): the innermost block written across the line, a later one on the same lines
/// being the deeper, else the first written after it.
pub fn block_at(read: &[Block], spans: &[Lines], line: usize) -> Option<Vec<usize>> {
    #[derive(Default)]
    struct Found {
        within: Option<(usize, Vec<usize>)>,
        after: Option<(usize, Vec<usize>)>,
    }
    fn walk(read: &[Block], spans: &[Lines], line: usize, path: &mut Vec<usize>, found: &mut Found) {
        for (i, (block, span)) in read.iter().zip(spans).enumerate() {
            path.push(i);
            if span.first <= line && line <= span.last {
                if found
                    .within
                    .as_ref()
                    .is_none_or(|(width, _)| span.last - span.first <= *width)
                {
                    found.within = Some((span.last - span.first, path.clone()));
                }
            } else if span.first > line && found.after.as_ref().is_none_or(|(first, _)| span.first < *first) {
                found.after = Some((span.first, path.clone()));
            }
            match block {
                Block::Quote(_, inner) | Block::Footnote(_, inner) => walk(inner, &span.inner, line, path, found),
                Block::List(_, items) => {
                    for (j, (item, lines)) in items.iter().zip(&span.inner).enumerate() {
                        path.push(j);
                        walk(&item.blocks, &lines.inner, line, path, found);
                        path.pop();
                    }
                }
                _ => {}
            }
            path.pop();
        }
    }
    let mut found = Found::default();
    walk(read, spans, line, &mut Vec::new(), &mut found);
    found.within.or(found.after).map(|(_, path)| path)
}

/// The columns a line stands in, a tab going to the next fourth.
fn indent(line: &str) -> usize {
    indent_from(line, 0)
}

/// The columns before the words of what stands in a line from a column on.
fn indent_from(rest: &str, column: usize) -> usize {
    let mut at = column;
    for c in rest.chars() {
        match c {
            ' ' => at += 1,
            '\t' => at += 4 - at % 4,
            _ => break,
        }
    }
    at - column
}

/// A line without the spaces and tabs before its words.
fn body(line: &str) -> &str {
    line.trim_start_matches([' ', '\t'])
}

/// A line moved out by as many columns as it stands in.
fn outdent(line: &str, columns: usize) -> String {
    outdent_from(line, 0, columns)
}

/// What stands in a line from a column on, moved out: what is left of a tab cut through is spaces,
/// the tabs after it are kept.
fn outdent_from(rest: &str, column: usize, columns: usize) -> String {
    let (mut at, end) = (column, column + columns);
    for (byte, c) in rest.char_indices() {
        if at >= end {
            return " ".repeat(at - end) + &rest[byte..];
        }
        match c {
            ' ' => at += 1,
            '\t' => at += 4 - at % 4,
            _ => return rest[byte..].to_owned(),
        }
    }
    " ".repeat(at.saturating_sub(end))
}

fn blank(line: &str) -> bool {
    line.trim().is_empty()
}

/// A fence's opening line: its indent, its character, how many of them, and the language it names.
fn fence_open(line: &str) -> Option<(usize, char, usize, String)> {
    let at = indent(line);
    if at > 3 {
        return None;
    }
    let rest = body(line);
    let mark = rest.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let count = rest.chars().take_while(|c| *c == mark).count();
    if count < 3 {
        return None;
    }
    let info = rest[count..].trim();
    if mark == '`' && info.contains('`') {
        return None;
    }
    let language = info.split_whitespace().next().unwrap_or("").to_owned();
    Some((at, mark, count, language))
}

fn fence_close(line: &str, mark: char, count: usize) -> bool {
    let trimmed = line.trim();
    indent(line) <= 3 && trimmed.chars().all(|c| c == mark) && trimmed.chars().count() >= count
}

/// A `#` heading: its level and its text without the closing `#`s.
fn atx(line: &str) -> Option<(u8, String)> {
    if indent(line) > 3 {
        return None;
    }
    let rest = body(line);
    let hashes = rest.chars().take_while(|c| *c == '#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let words = &rest[hashes..];
    if !words.starts_with([' ', '\t']) {
        return None;
    }
    let mut text = words.trim();
    let stripped = text.trim_end_matches('#');
    if stripped.is_empty() || stripped.ends_with([' ', '\t']) {
        text = stripped.trim_end();
    }
    if text.is_empty() {
        return None;
    }
    Some((hashes as u8, text.to_owned()))
}

/// A rule: three or more `-`, `*` or `_`, alone on the line but for spaces.
fn rule(line: &str) -> bool {
    if indent(line) > 3 {
        return false;
    }
    let mut marks = line.chars().filter(|c| !matches!(c, ' ' | '\t'));
    let Some(first) = marks.next().filter(|c| matches!(c, '-' | '*' | '_')) else {
        return false;
    };
    let mut count = 1;
    marks.all(|c| {
        count += 1;
        c == first
    }) && count >= 3
}

/// A setext underline: `===` makes the paragraph above a level 1 heading, `---` a level 2 one.
fn setext(line: &str) -> Option<u8> {
    let trimmed = line.trim();
    if indent(line) > 3 || trimmed.is_empty() {
        return None;
    }
    if trimmed.chars().all(|c| c == '=') {
        Some(1)
    } else if trimmed.chars().all(|c| c == '-') {
        Some(2)
    } else {
        None
    }
}

fn quote_line(line: &str) -> bool {
    indent(line) <= 3 && body(line).starts_with('>')
}

/// A quote line without its `>` and the one space after it.
fn unquote(line: &str) -> String {
    outdent_from(&body(line)[1..], indent(line) + 1, 1)
}

/// A list item's marker: its number for a numbered one, the column its text starts at, and the
/// text after it on the marker's line.
struct Marker {
    number: Option<u32>,
    content: usize,
    rest: String,
}

fn list_marker(line: &str) -> Option<Marker> {
    let at = indent(line);
    if at > 3 {
        return None;
    }
    let s = body(line);
    let first = s.chars().next()?;
    let (number, width) = if matches!(first, '-' | '*' | '+') {
        (None, 1)
    } else {
        let digits = s.chars().take_while(|c| c.is_ascii_digit()).count();
        if !(1..=9).contains(&digits) || !matches!(s[digits..].chars().next(), Some('.' | ')')) {
            return None;
        }
        (Some(s[..digits].parse().ok()?), digits + 1)
    };
    if blank(&s[width..]) {
        return Some(Marker {
            number,
            content: at + width + 1,
            rest: String::new(),
        });
    }
    let spaces = indent_from(&s[width..], at + width);
    if spaces == 0 {
        return None;
    }
    // five or more spaces start indented code: the text starts one space after the marker
    let spaces = if spaces > 4 { 1 } else { spaces };
    Some(Marker {
        number,
        content: at + width + spaces,
        rest: outdent_from(&s[width..], at + width, spaces),
    })
}

/// A table row's cells: split on the pipes that are not escaped, inside code too as GitHub reads
/// them, the outer pipes dropped, each cell trimmed and its escaped pipes kept as pipes.
fn cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let line = if line.ends_with('|') && !line.ends_with("\\|") {
        &line[..line.len() - 1]
    } else {
        line
    };
    let mut out = Vec::new();
    let mut cell = String::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                cell.push('|');
                chars.next();
            }
            '|' => out.push(std::mem::take(&mut cell).trim().to_owned()),
            _ => cell.push(c),
        }
    }
    out.push(cell.trim().to_owned());
    out
}

/// A table's delimiter row: each column's alignment, `---`, `:--`, `--:` or `:-:`.
fn delimiter(line: &str) -> Option<Vec<ColumnAlign>> {
    if !line.contains('-') || !(line.contains('|') || line.trim().starts_with(':') || line.trim().starts_with('-')) {
        return None;
    }
    cells(line)
        .iter()
        .map(|cell| {
            let start = cell.starts_with(':');
            let end = cell.ends_with(':');
            let dashes = cell.trim_matches(':');
            (!dashes.is_empty() && dashes.chars().all(|c| c == '-')).then_some(match (start, end) {
                (true, true) => ColumnAlign::Center,
                (false, true) => ColumnAlign::End,
                _ => ColumnAlign::Start,
            })
        })
        .collect()
}

/// A table starting at `lines[at]`: its head row, then its delimiter row of as many cells.
fn table_start(lines: &[String], at: usize) -> Option<Vec<ColumnAlign>> {
    let head = lines.get(at)?;
    if !head.contains('|') {
        return None;
    }
    let aligns = delimiter(lines.get(at + 1)?)?;
    (aligns.len() == cells(head).len()).then_some(aligns)
}

/// Whether a line starts a block of its own, so it ends a paragraph rather than continuing it.
fn starts_block(line: &str) -> bool {
    fence_open(line).is_some() || atx(line).is_some() || rule(line) || quote_line(line) || list_marker(line).is_some()
}

/// A footnote's definition opening a line, `[^label]: words`: its label and the words after.
fn footnote_start(line: &str) -> Option<(String, String)> {
    if indent(line) > 3 {
        return None;
    }
    let rest = body(line).strip_prefix("[^")?;
    let (label, after) = rest.split_once("]:")?;
    if label.is_empty() || label.contains(char::is_whitespace) || label.contains(['[', ']']) {
        return None;
    }
    Some((label.to_owned(), after.trim().to_owned()))
}

/// A link's address by a label, `[label]: address "title"`, on a line of its own.
fn definition(line: &str) -> Option<(String, String)> {
    if indent(line) > 3 {
        return None;
    }
    let (name, after) = body(line).strip_prefix('[')?.split_once("]:")?;
    let after = after.trim();
    let (address, title) = match after.strip_prefix('<') {
        Some(rest) => rest.split_once('>')?,
        None => after.split_at(after.find(char::is_whitespace).unwrap_or(after.len())),
    };
    let title = title.trim();
    let quoted = [('"', '"'), ('\'', '\''), ('(', ')')];
    let titled = title.is_empty()
        || quoted
            .iter()
            .any(|(open, close)| title.len() > 1 && title.starts_with(*open) && title.ends_with(*close));
    (!name.contains(['[', ']']) && !name.starts_with('^') && !after.is_empty() && titled).then_some(())?;
    Some((label(name)?, address.to_owned()))
}

/// A link's label as it is looked up: in any case, its spaces one.
pub(super) fn label(name: &str) -> Option<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    (!name.is_empty() && name.len() < 1000).then(|| name.to_lowercase())
}

/// A callout's marker at the start of a quote's first line: its head, the rest of the line its
/// title, `-` or `+` after the marker folding it.
fn callout(text: &str) -> Option<CalloutHead> {
    let rest = text.strip_prefix("[!")?;
    let close = rest.find(']')?;
    let named = rest[..close].to_lowercase();
    let kind = callout_kind(&named)?;
    let mut after = &rest[close + 1..];
    let fold = match after.chars().next() {
        Some('-') => Some(false),
        Some('+') => Some(true),
        _ => None,
    };
    if fold.is_some() {
        after = &after[1..];
    }
    let title = after.trim();
    let title = if !title.is_empty() {
        Some(title.to_owned())
    } else if !matches!(named.as_str(), "note" | "tip" | "important" | "warning" | "caution") {
        let mut chars = named.chars();
        chars.next().map(|first| first.to_uppercase().chain(chars).collect())
    } else {
        None
    };
    Some(CalloutHead { kind, title, fold })
}

/// The ending of a file's name, in lower case, but a note's `.md`: letters and digits, one of them a
/// letter.
pub(super) fn ending(target: &str) -> Option<String> {
    let (name, ending) = target.rsplit_once('.')?;
    let letters =
        ending.chars().all(|c| c.is_ascii_alphanumeric()) && ending.contains(|c: char| c.is_ascii_alphabetic());
    let known = !name.is_empty() && letters && ending.len() <= 5 && !ending.eq_ignore_ascii_case("md");
    known.then(|| ending.to_ascii_lowercase())
}

/// A paragraph that is only an embed, `![[Note#Heading]]`: the note and the heading. An image or
/// another file is read with the sentence.
fn embed(text: &str) -> Option<(String, Option<String>)> {
    let inner = text.trim().strip_prefix("![[")?.strip_suffix("]]")?;
    if inner.contains("]]") || inner.contains("[[") {
        return None;
    }
    let target = inner.split('|').next().unwrap_or(inner);
    let (note, heading) = match target.split_once('#') {
        Some((note, heading)) => (note, Some(heading.trim().to_owned())),
        None => (target, None),
    };
    let note = note.trim();
    (!note.is_empty() && ending(note).is_none()).then(|| (note.to_owned(), heading))
}

/// The lines of a text as a first reading leaves them for the reading of its HTML: without their
/// comments, and which of them are code.
struct Kept {
    lines: Vec<String>,
    code: Vec<bool>,
}

/// The two ways a comment is written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Comment {
    Html,
    Percent,
}

impl Comment {
    fn close(self) -> &'static str {
        match self {
            Self::Html => "-->",
            Self::Percent => "%%",
        }
    }
}

/// The first of some words in a line from a byte on, outside its code and not escaped. `open` keeps
/// how long the runs of ticks are that close nowhere in the line.
fn find_outside(
    line: &str,
    from: usize,
    wanted: &[&'static str],
    open: &mut Vec<usize>,
) -> Option<(usize, &'static str)> {
    let bytes = line.as_bytes();
    let run = |at: usize| bytes[at..].iter().take_while(|b| **b == b'`').count();
    let mut at = from;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 1 + usize::from(bytes.get(at + 1).is_some_and(u8::is_ascii_punctuation)),
            b'`' => {
                let ticks = run(at);
                at += ticks;
                if open.contains(&ticks) {
                    continue;
                }
                let mut next = at;
                let close = loop {
                    match bytes[next..].iter().position(|b| *b == b'`') {
                        Some(found) if run(next + found) == ticks => break Some(next + found + ticks),
                        Some(found) => next += found + run(next + found),
                        None => break None,
                    }
                };
                match close {
                    Some(close) => at = close,
                    None => open.push(ticks),
                }
            }
            byte => {
                let here = |one: &&&str| one.as_bytes()[0] == byte && bytes[at..].starts_with(one.as_bytes());
                if let Some(one) = wanted.iter().find(here) {
                    return Some((at, one));
                }
                at += 1;
            }
        }
    }
    None
}

/// Reads blocks, and what the blocks of one text share.
struct Reader<'a> {
    parts: Option<&'a str>,
    comments: bool,
    math: bool,
    /// The lines indented code may stand on, all of them where nothing is said.
    indented: Option<Vec<bool>>,
    links: HashMap<String, String>,
    kept: Option<Kept>,
}

impl Reader<'_> {
    /// The blocks of `lines`, the first of which is line `base` of the text, and the lines of each.
    fn blocks(&mut self, mut lines: Vec<String>, base: usize, depth: usize) -> (Vec<Block>, Vec<Lines>) {
        let mut out = Vec::new();
        let mut spans: Vec<Lines> = Vec::new();
        let mut paragraph: Vec<String> = Vec::new();
        // the paragraph's first line and its last, by index
        let (mut from, mut to) = (0, 0);
        let span = |first: usize, last: usize| Lines {
            first: base + first,
            last: base + last,
            inner: Vec::new(),
        };
        let flush = |paragraph: &mut Vec<String>, out: &mut Vec<Block>, spans: &mut Vec<Lines>, from, to| {
            if !paragraph.is_empty() {
                let text = joined(paragraph);
                let (bare, ids) = take_parts(&text);
                out.push(match embed(&text) {
                    Some((note, heading)) => Block::Embed(note, heading),
                    None if bare.trim().is_empty() && ids.len() == 1 => Block::Part(ids[0].clone()),
                    None => Block::Paragraph(text),
                });
                spans.push(span(from, to));
                paragraph.clear();
            }
        };
        // the lines before this one have no comment left, and which comments are known to close no more
        let mut clean = 0;
        let mut unclosed = [false; 2];
        let mut i = 0;
        while i < lines.len() {
            let line = &lines[i];
            if line == GONE {
                i += 1;
                continue;
            }
            if blank(line) {
                flush(&mut paragraph, &mut out, &mut spans, from, to);
                i += 1;
                continue;
            }
            let indented = self.indented.as_ref();
            if paragraph.is_empty()
                && indent(line) >= 4
                && indented.is_none_or(|lines| lines.get(base + i - 1) == Some(&true))
            {
                let opened = i;
                while i < lines.len() && (blank(&lines[i]) || indent(&lines[i]) >= 4) {
                    i += 1;
                }
                while blank(&lines[i - 1]) {
                    i -= 1;
                }
                self.is_code(base + opened, base + i - 1);
                let body: Vec<String> = lines[opened..i].iter().map(|line| outdent(line, 4)).collect();
                out.push(Block::Code(String::new(), body.join("\n")));
                spans.push(span(opened, i - 1));
                continue;
            }
            // a display formula: `$$` or `\[` alone on a line, to its closing line or the end
            let close = match line.trim() {
                "$$" => Some("$$"),
                "\\[" => Some("\\]"),
                _ => None,
            };
            if let Some(close) = close.filter(|_| self.math) {
                flush(&mut paragraph, &mut out, &mut spans, from, to);
                let opened = i;
                let mut written = vec![line.trim().to_owned()];
                let mut body = Vec::new();
                i += 1;
                while i < lines.len() && lines[i].trim() != close {
                    body.push(lines[i].trim().to_owned());
                    i += 1;
                }
                written.extend(body.iter().cloned());
                if i < lines.len() {
                    written.push(close.to_owned());
                }
                spans.push(span(opened, i.min(lines.len() - 1)));
                i += 1;
                out.push(Block::Math(body.join("\n"), written.join(" ")));
                continue;
            }
            if let Some((at, mark, count, language)) = fence_open(line) {
                flush(&mut paragraph, &mut out, &mut spans, from, to);
                let opened = i;
                let mut body = Vec::new();
                i += 1;
                while i < lines.len() && !fence_close(&lines[i], mark, count) {
                    body.push(outdent(&lines[i], at.min(indent(&lines[i]))));
                    i += 1;
                }
                // the closing fence, when there is one, is the block's last line
                let last = i.min(lines.len() - 1);
                self.is_code(base + opened, base + last);
                spans.push(span(opened, last));
                i += 1;
                let code = body.join("\n");
                // a math fence is a formula, written as nothing else: where math is off it is code
                out.push(if language == "math" {
                    Block::Math(code, String::new())
                } else {
                    Block::Code(language, code)
                });
                continue;
            }
            // what stands too deep is words, and so is what goes on with a formula
            let nests = depth < NESTED
                && !rule(line)
                && (paragraph.is_empty() || setext(line).is_none())
                && !(self.math && in_formula(paragraph.last(), &lines[i..]));
            if nests && quote_line(line) {
                flush(&mut paragraph, &mut out, &mut spans, from, to);
                let opened = i;
                let mut inner: Vec<String> = Vec::new();
                while i < lines.len() {
                    let next = &lines[i];
                    if quote_line(next) {
                        inner.push(unquote(next));
                    } else if !blank(next) && inner.last().is_some_and(|last| !blank(last)) && !starts_block(next) {
                        // a lazy line goes on with the quote's paragraph
                        inner.push(body(next).to_owned());
                    } else {
                        break;
                    }
                    i += 1;
                }
                // a callout's marker and title take the quote's first line
                let head = inner.first().and_then(|line| callout(line.trim()));
                let skip = usize::from(head.is_some());
                let (read, held) = self.blocks(inner.split_off(skip), base + opened + skip, depth + 1);
                out.push(Block::Quote(head, read));
                spans.push(Lines {
                    inner: held,
                    ..span(opened, i - 1)
                });
                continue;
            }
            if let Some((label, first)) = footnote_start(line).filter(|_| nests) {
                flush(&mut paragraph, &mut out, &mut spans, from, to);
                let opened = i;
                // its words: the rest of its line, then lines indented 4 and lazy lines of its paragraph
                let mut inner: Vec<String> = vec![first];
                i += 1;
                while i < lines.len() {
                    let next = &lines[i];
                    if blank(next) {
                        if lines
                            .get(i + 1)
                            .is_some_and(|after| !blank(after) && indent(after) >= 4)
                        {
                            inner.push(String::new());
                        } else {
                            break;
                        }
                    } else if indent(next) >= 4 {
                        inner.push(outdent(next, 4));
                    } else if inner.last().is_some_and(|last| !blank(last))
                        && !starts_block(next)
                        && footnote_start(next).is_none()
                    {
                        inner.push(next.trim().to_owned());
                    } else {
                        break;
                    }
                    i += 1;
                }
                let (read, held) = self.blocks(inner, base + opened, depth + 1);
                out.push(Block::Footnote(label, read));
                spans.push(Lines {
                    inner: held,
                    ..span(opened, i - 1)
                });
                continue;
            }
            if nests
                && let Some(marker) = list_marker(line)
                // a numbered item interrupts a paragraph only when it counts from 1
                && (paragraph.is_empty() || marker.number.is_none_or(|n| n == 1))
            {
                flush(&mut paragraph, &mut out, &mut spans, from, to);
                let opened = i;
                let mut item: Vec<String> = vec![marker.rest];
                i += 1;
                while i < lines.len() {
                    let next = &lines[i];
                    if blank(next) {
                        item.push(String::new());
                    } else if indent(next) >= marker.content {
                        item.push(outdent(next, marker.content));
                    } else if item.last().is_some_and(|last| !blank(last)) && !starts_block(next) {
                        // a lazy line goes on with the item's paragraph
                        item.push(body(next).to_owned());
                    } else {
                        break;
                    }
                    i += 1;
                }
                while item.len() > 1 && item.last().is_some_and(|last| blank(last)) {
                    item.pop();
                }
                let mut task = None;
                for (mark, checked) in [("[ ]", false), ("[x]", true), ("[X]", true)] {
                    if let Some(rest) = item[0].strip_prefix(mark)
                        && rest.starts_with([' ', '\t'])
                        && !blank(rest)
                    {
                        task = Some(checked);
                        item[0] = body(rest).to_owned();
                        break;
                    }
                }
                let last = opened + item.len() - 1;
                let (blocks, held) = self.blocks(item, base + opened, depth + 1);
                let read = ListItem { task, blocks };
                let lines = Lines {
                    inner: held,
                    ..span(opened, last)
                };
                match (out.last_mut(), spans.last_mut()) {
                    (Some(Block::List(kind, items)), Some(list)) if kind.is_some() == marker.number.is_some() => {
                        items.push(read);
                        list.last = lines.last;
                        list.inner.push(lines);
                    }
                    _ => {
                        out.push(Block::List(marker.number, vec![read]));
                        spans.push(Lines {
                            first: lines.first,
                            last: lines.last,
                            inner: vec![lines],
                        });
                    }
                }
                continue;
            }
            if self.comments && i >= clean {
                clean = i + 1;
                if self.uncomment(&mut lines, i, base, &mut unclosed) {
                    continue;
                }
            }
            let line = &lines[i];
            if !paragraph.is_empty()
                && let Some(level) = setext(line)
            {
                out.push(Block::Heading(level, joined(&paragraph)));
                spans.push(span(from, i));
                paragraph.clear();
                i += 1;
                continue;
            }
            if let Some((level, text)) = atx(line) {
                flush(&mut paragraph, &mut out, &mut spans, from, to);
                out.push(Block::Heading(level, text));
                spans.push(span(i, i));
                i += 1;
                continue;
            }
            if paragraph.is_empty()
                && let Some(aligns) = table_start(&lines, i)
            {
                let head = cells(line);
                let mut rows = Vec::new();
                let head_at = i;
                i += 2;
                // the body: each line after, until a blank one or another block
                while i < lines.len() && !blank(&lines[i]) && !starts_block(&lines[i]) {
                    if lines[i] == GONE {
                        i += 1;
                        continue;
                    }
                    if self.comments && self.uncomment(&mut lines, i, base, &mut unclosed) && blank(&lines[i]) {
                        break;
                    }
                    let mut row = cells(&lines[i]);
                    row.truncate(aligns.len());
                    rows.push(row);
                    i += 1;
                }
                clean = clean.max(i);
                out.push(Block::Table(aligns, head, rows));
                spans.push(span(head_at, i - 1));
                continue;
            }
            if rule(line) {
                flush(&mut paragraph, &mut out, &mut spans, from, to);
                out.push(Block::Rule);
                spans.push(span(i, i));
                i += 1;
                continue;
            }
            if paragraph.is_empty()
                && let Some((label, address)) = definition(line)
            {
                self.links.entry(label).or_insert(address);
                i += 1;
                continue;
            }
            if paragraph.is_empty() {
                from = i;
            }
            to = i;
            paragraph.push(kept_line(line));
            i += 1;
        }
        flush(&mut paragraph, &mut out, &mut spans, from, to);
        (out, spans)
    }

    /// Notes that lines of the text, from 1, are code.
    fn is_code(&mut self, first: usize, last: usize) {
        if let Some(kept) = &mut self.kept {
            kept.code[first - 1..last].fill(true);
        }
    }

    /// Takes the comments out of line `at` and of those one goes on over, a part's marker read as the
    /// mark the sentence carries. One with no close in what holds it is words. Told whether anything
    /// changed.
    fn uncomment(&mut self, lines: &mut [String], at: usize, base: usize, unclosed: &mut [bool; 2]) -> bool {
        let mut line = lines[at].clone();
        // what is kept of the line, up to `from`
        let mut kept = String::new();
        let mut from = 0;
        let mut look = 0;
        let mut open_ticks = Vec::new();
        let mut end = at;
        let mut changed = false;
        while let Some((start, open)) = find_outside(&line, look, &["<!--", "%%"], &mut open_ticks) {
            if open == "<!--"
                && !unclosed[Comment::Html as usize]
                && let Some((id, len)) = self.parts.and_then(|word| part_marker(&line[start..], word))
            {
                kept.push_str(&line[from..start]);
                kept.push_str(&part_mark(&id));
                from = start + len;
                look = from;
                changed = true;
                continue;
            }
            let kind = if open == "%%" { Comment::Percent } else { Comment::Html };
            let after = start + open.len();
            let close = match unclosed[kind as usize] {
                true => None,
                false => close_of(lines, end, (&line, after), kind.close()),
            };
            let Some((last, to)) = close else {
                unclosed[kind as usize] = true;
                look = after;
                continue;
            };
            changed = true;
            kept.push_str(&line[from..start]);
            if last > end {
                // the lines between go with it: blank ones after words would end their paragraph
                let left = if blank(&kept) { "" } else { GONE };
                self.rewrite(lines, end, std::mem::take(&mut kept), base);
                for between in end + 1..last {
                    self.rewrite(lines, between, left.into(), base);
                }
                line = lines[last].clone();
                open_ticks.clear();
                end = last;
                if blank(&line[to..]) {
                    self.rewrite(lines, last, left.into(), base);
                    return true;
                }
            }
            from = to;
            look = to;
        }
        if changed {
            kept.push_str(&line[from..]);
            let kept = if blank(&kept) { String::new() } else { kept };
            self.rewrite(lines, end, kept, base);
        }
        changed
    }

    fn rewrite(&mut self, lines: &mut [String], at: usize, line: String, base: usize) {
        if let Some(kept) = &mut self.kept {
            // what holds the line, such as a quote's marks, stands before it in the text
            let whole = &mut kept.lines[base + at - 1];
            let words = body(&lines[at]);
            let holder = whole.len().saturating_sub(words.len());
            if whole.is_char_boundary(holder) {
                whole.truncate(holder);
                whole.push_str(if line == GONE { "" } else { body(&line) });
            }
        }
        lines[at] = line;
    }
}

/// Whether a paragraph's last line opens a formula, `\\(`, that one of the next lines of it closes.
fn in_formula(last: Option<&String>, next: &[String]) -> bool {
    last.is_some_and(|last| last.rfind("\\(") > last.rfind("\\)"))
        && next
            .iter()
            .take(8)
            .take_while(|line| !blank(line))
            .any(|line| line.contains("\\)"))
}

/// Where a comment opened in a line closes: that line's index or a later one's, and the byte after
/// its closing mark.
fn close_of(lines: &[String], at: usize, (line, from): (&str, usize), close: &'static str) -> Option<(usize, usize)> {
    let here = |line: &str, from: usize| match close {
        // HTML's own comment ends whatever stands in it
        "-->" => line[from..].find(close).map(|found| from + found),
        _ => find_outside(line, from, &[close], &mut Vec::new()).map(|(found, _)| found),
    };
    if let Some(found) = here(line, from) {
        return Some((at, found + close.len()));
    }
    let mut fence: Option<(char, usize)> = None;
    for (n, line) in lines.iter().enumerate().skip(at + 1) {
        if close == "%%" {
            match fence {
                Some((mark, count)) => {
                    if fence_close(line, mark, count) {
                        fence = None;
                    }
                    continue;
                }
                None => {
                    if let Some((_, mark, count, _)) = fence_open(line) {
                        fence = Some((mark, count));
                        continue;
                    }
                }
            }
        }
        if let Some(found) = here(line, 0) {
            return Some((n, found + close.len()));
        }
    }
    None
}

/// The id that a heading gets with `anchors`, as sokkel-ui's `headingId` makes it. It is the text in lowercase, with
/// dashes for spaces and without punctuation.
pub fn heading_id(text: &str) -> String {
    let mut out = String::new();
    let mut spaced = false;
    let kept = |c: &char| c.is_alphanumeric() || c.is_whitespace() || *c == '-' || *c == BREAK || mark(*c);
    for c in text.to_lowercase().trim().chars().filter(kept) {
        let space = c.is_whitespace() || c == BREAK;
        match space {
            true if spaced => {}
            true => out.push('-'),
            false => out.push(c),
        }
        spaced = space;
    }
    out
}

/// Gives each heading id once: the first heading of a text keeps it, and each later one with the
/// same text takes `-1`, `-2` and so on after it, as GitHub numbers them.
#[derive(Default)]
pub(super) struct UniqueIds(std::collections::HashMap<String, usize>);

impl UniqueIds {
    pub(super) fn take(&mut self, id: String) -> String {
        let mut out = id.clone();
        while self.0.contains_key(&out) {
            let count = self.0.get(&id).copied().unwrap_or(0) + 1;
            self.0.insert(id.clone(), count);
            out = format!("{id}-{count}");
        }
        self.0.insert(out.clone(), 0);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "# Checks\n\nThe first paragraph.\n\n- one\n- two\n- three\n\nA paragraph\nover two lines.\n\n```json\n{\"a\": 1}\n```\n\n> [!NOTE]\n> held\n>\n> - deep\n";

    #[test]
    fn each_block_knows_its_lines() {
        let spans = lined(NOTE).lines;
        let tops: Vec<(usize, usize)> = spans.iter().map(|s| (s.first, s.last)).collect();
        assert_eq!(tops, [(1, 1), (3, 3), (5, 7), (9, 10), (12, 14), (16, 19)]);
        let items: Vec<(usize, usize)> = spans[2].inner.iter().map(|s| (s.first, s.last)).collect();
        assert_eq!(items, [(5, 5), (6, 6), (7, 7)]);
        // the callout's marker line is no block of its own
        let held: Vec<(usize, usize)> = spans[5].inner.iter().map(|s| (s.first, s.last)).collect();
        assert_eq!(held, [(17, 17), (19, 19)]);
        assert_eq!(
            spans[5].inner[1].inner[0].inner[0].first, 19,
            "the item's paragraph inside"
        );
    }

    #[test]
    fn a_line_finds_the_innermost_block_or_the_next() {
        let read = lined(NOTE);
        let at = |line| block_at(&read.blocks, &read.lines, line);
        assert_eq!(at(3), Some(vec![1]));
        assert_eq!(at(6), Some(vec![2, 1, 0]), "the second item's paragraph");
        assert_eq!(at(10), Some(vec![3]));
        assert_eq!(at(4), Some(vec![2]), "between blocks, the list after");
        assert_eq!(at(13), Some(vec![4]), "inside the code");
        assert_eq!(at(19), Some(vec![5, 1, 0, 0]), "deep in the callout's list");
        assert_eq!(at(40), None, "past the end");
    }

    #[test]
    fn blocks_are_read() {
        let read =
            blocks("### Hand-over\n\nThe person on call\nhands over.\n\n1. Read the log\n2. Retry\n- one\n- two");
        assert_eq!(
            read,
            [
                Block::Heading(3, "Hand-over".into()),
                Block::Paragraph("The person on call hands over.".into()),
                Block::List(Some(1), vec![ListItem::text("Read the log"), ListItem::text("Retry")]),
                Block::List(None, vec![ListItem::text("one"), ListItem::text("two")]),
            ]
        );
    }

    #[test]
    fn an_indented_line_goes_on_with_its_item() {
        let read = blocks("- Each job has a note: [[nightly-export]]\n  and [[import-orders]].\n- The projects");
        assert_eq!(
            read,
            [Block::List(
                None,
                vec![
                    ListItem::text("Each job has a note: [[nightly-export]] and [[import-orders]]."),
                    ListItem::text("The projects"),
                ]
            )]
        );
    }

    #[test]
    fn tasks_nested_lists_quotes_code_and_rules_are_read() {
        let read = blocks(
            "- [x] Read the log\n- [ ] Ask linus\n  - first\n- [ ]\n\n> [!WARNING]\n> Never retry twice.\n\n> Said once\n\n```sh\nretry --step validate\n```\n\n---\nUnder\n===",
        );
        assert_eq!(
            read,
            [
                Block::List(
                    None,
                    vec![
                        ListItem {
                            task: Some(true),
                            blocks: vec![Block::Paragraph("Read the log".into())]
                        },
                        ListItem {
                            task: Some(false),
                            blocks: vec![
                                Block::Paragraph("Ask linus".into()),
                                Block::List(None, vec![ListItem::text("first")])
                            ]
                        },
                        ListItem::text("[ ]"),
                    ]
                ),
                Block::Quote(
                    Some(CalloutHead {
                        kind: Callout::Warning,
                        title: None,
                        fold: None
                    }),
                    vec![Block::Paragraph("Never retry twice.".into())]
                ),
                Block::Quote(None, vec![Block::Paragraph("Said once".into())]),
                Block::Code("sh".into(), "retry --step validate".into()),
                Block::Rule,
                Block::Heading(1, "Under".into()),
            ]
        );
    }

    #[test]
    fn tables_read_their_columns_alignments_and_rows() {
        let text = "| Job | Runs | State |\n|:--|--:|:-:|\n| nightly-export | 31 | `ok \\| late` |\n| sync-inventory | 4 |\nAfter";
        assert_eq!(
            blocks(text),
            vec![Block::Table(
                vec![ColumnAlign::Start, ColumnAlign::End, ColumnAlign::Center],
                vec!["Job".into(), "Runs".into(), "State".into()],
                vec![
                    vec!["nightly-export".into(), "31".into(), "`ok | late`".into()],
                    vec!["sync-inventory".into(), "4".into()],
                    vec!["After".into()],
                ]
            ),]
        );
        // a delimiter row of the wrong width is no table
        assert_eq!(
            blocks("a | b\n--|--|--"),
            vec![Block::Paragraph("a | b --|--|--".into())]
        );
    }

    #[test]
    fn heading_ids_are_made_once() {
        let mut ids = UniqueIds::default();
        assert_eq!(ids.take(heading_id("Start here!")), "start-here");
        assert_eq!(ids.take(heading_id("Start  here")), "start-here-1");
        assert_eq!(ids.take(heading_id("Start here")), "start-here-2");
    }

    #[test]
    fn a_vaults_notes_read_as_the_web_reads_them() {
        let text = "---\nowner: grace\napplies-to: [nightly-export, import-orders]\n---\n# Retry\n\n<!-- hidden -->\n\nA ==mark== %%gone%% here.\n\n> [!question]- Why?\n> Because.\n\n![[Retry a run#Steps]]\n";
        let (yaml, body) = split_frontmatter(text);
        assert_eq!(yaml, Some("owner: grace\napplies-to: [nightly-export, import-orders]"));
        assert!(body.starts_with("# Retry"));
        assert_eq!(
            frontmatter_properties(yaml.unwrap_or("")),
            [
                ("owner".to_owned(), "grace".to_owned()),
                ("applies-to".to_owned(), "nightly-export, import-orders".to_owned())
            ]
        );
        assert_eq!(
            blocks(text),
            [
                Block::Heading(1, "Retry".into()),
                Block::Paragraph("A ==mark==  here.".into()),
                Block::Quote(
                    Some(CalloutHead {
                        kind: Callout::Important,
                        title: Some("Why?".into()),
                        fold: Some(false)
                    }),
                    vec![Block::Paragraph("Because.".into())]
                ),
                Block::Embed("Retry a run".into(), Some("Steps".into())),
            ]
        );
        assert_eq!(split_frontmatter("---\nA sentence, not properties.\n---\n").0, None);
        assert_eq!(
            markdown_section("# A\n\n## Steps\n\n1. one\n\n## After\n\nno", "Steps").as_deref(),
            Some("## Steps\n\n1. one")
        );
    }

    #[test]
    fn a_frontmatter_read_as_markdown_is_a_rule_and_a_heading() {
        let text = "---\ntitle: Hand-over\n---\nThe person on call.";
        assert_eq!(blocks(text), vec![Block::Paragraph("The person on call.".into())]);
        assert_eq!(
            read(
                text,
                Source {
                    frontmatter: true,
                    ..Source::default()
                }
            )
            .blocks,
            vec![
                Block::Rule,
                Block::Heading(2, "title: Hand-over".into()),
                Block::Paragraph("The person on call.".into()),
            ]
        );
    }

    #[test]
    fn display_formulas_are_read_on_lines_of_their_own() {
        assert_eq!(
            blocks("$$\n\\bar{t} = t_i\n$$\n\n\\[\n\\sigma^2\n\\]\n\n```math\nx^2\n```"),
            vec![
                Block::Math("\\bar{t} = t_i".into(), "$$ \\bar{t} = t_i $$".into()),
                Block::Math("\\sigma^2".into(), "\\[ \\sigma^2 \\]".into()),
                Block::Math("x^2".into(), String::new()),
            ]
        );
    }

    #[test]
    fn footnote_definitions_are_read_apart() {
        assert_eq!(
            blocks("Retried twice[^retries].\n\n[^retries]: Set in the job's\n    retry block.\n\nAfter."),
            vec![
                Block::Paragraph("Retried twice[^retries].".into()),
                Block::Footnote(
                    "retries".into(),
                    vec![Block::Paragraph("Set in the job's retry block.".into())]
                ),
                Block::Paragraph("After.".into()),
            ]
        );
    }

    fn words(text: &str) -> Vec<Block> {
        vec![Block::Paragraph(text.into())]
    }

    #[test]
    fn a_comment_left_open_is_words() {
        assert_eq!(
            blocks("Before <!-- left open\n\nAfter."),
            [words("Before <!-- left open"), words("After.")].concat()
        );
        assert_eq!(
            blocks("Before %% left open\n\nAfter."),
            [words("Before %% left open"), words("After.")].concat()
        );
        assert_eq!(
            blocks("> Said <!-- left open\n\nAfter."),
            [vec![Block::Quote(None, words("Said <!-- left open"))], words("After.")].concat()
        );
        // one after it that closes is still taken
        assert_eq!(
            blocks("%% open\n\nA <!-- gone\nand gone -->b"),
            [words("%% open"), words("A b")].concat()
        );
        assert_eq!(blocks("`<!-- code -->` and `%%`"), words("`<!-- code -->` and `%%`"));
        assert_eq!(blocks("A <!-- \u{e5}\n\ngone --> b\u{e5}"), words("A b\u{e5}"));
    }

    #[test]
    fn what_stands_too_deep_is_words() {
        for mark in ["> ", "- ", "1. ", "[^a]: ", "> - "] {
            let read = lined(&(mark.repeat(5_000) + "harbor\u{e5}"));
            let mut held = &read.blocks;
            let mut depth = 0;
            while let Some(Block::Quote(_, inner) | Block::Footnote(_, inner)) = held.first() {
                held = inner;
                depth += 1;
            }
            assert!(depth <= NESTED, "{mark}: {depth}");
        }
    }

    #[test]
    fn indented_code_and_the_addresses_of_labels_are_read() {
        assert_eq!(
            blocks("Run it:\n\n    retry --step\n\n\tvalidate\n\nDone."),
            [
                words("Run it:"),
                vec![Block::Code(String::new(), "retry --step\n\nvalidate".into())],
                words("Done.")
            ]
            .concat()
        );
        let read = lined("[the docs][Docs]\n\n[docs]: https://example.org/docs \"The docs\"");
        assert_eq!(
            read.links.get("docs").map(String::as_str),
            Some("https://example.org/docs")
        );
        assert_eq!(read.blocks, words("[the docs][Docs]"));
    }
}
