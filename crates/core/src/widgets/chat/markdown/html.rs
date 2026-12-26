//! Raw HTML in a text, where the app allows it. It is read as sokkel-ui reads it with `allowHtml` and GitHub's
//! sanitizing. HTML has no layout of its own here:
//!
//! - The content of a script or a style is removed.
//! - An element that the sanitizer keeps, and that markdown has a look for, gets that look. These are bold, italic,
//!   struck, code and highlighted text, links, images, headings, horizontal lines, lists, the box of a task, quotes,
//!   code blocks, tables and line breaks.
//! - Every other element becomes only its words. The words of a block element become a block of their own.

use super::entities::decoded;
use super::inline::Style;
use super::parse::{BREAK, ColumnAlign, NESTED};
use crate::widgets::chat::code::edit::floor_char;

/// Elements whose content is dropped with them.
const DROPPED: [&str; 2] = ["script", "style"];

/// Elements that stand as blocks: their words are a block of their own.
const BLOCKS: [&str; 26] = [
    "address",
    "article",
    "aside",
    "center",
    "details",
    "dd",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "header",
    "hgroup",
    "legend",
    "main",
    "menu",
    "nav",
    "p",
    "picture",
    "section",
    "summary",
];

/// The fence a `pre` is read as: four backticks, so a fence written in its code stays code.
const FENCE: &str = "````";

/// What holds the lines being written: a quote, whose lines go on with `> `, or a list item, whose
/// lines go on indented past its marker.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holder {
    Quote,
    Item(usize),
}

impl Holder {
    fn prefix(self) -> String {
        match self {
            Holder::Quote => "> ".into(),
            Holder::Item(width) => " ".repeat(width),
        }
    }
}

/// A table being read: its rows, each with the line it starts on and its cells with their
/// alignment, the cell open, and the words that stand in it outside a cell (its caption).
#[derive(Default)]
struct Table {
    rows: Vec<(usize, Vec<(String, ColumnAlign)>)>,
    row: bool,
    cell: Option<(String, ColumnAlign)>,
    caption: String,
    caption_at: Option<usize>,
}

impl Table {
    fn close_cell(&mut self) {
        if let Some(cell) = self.cell.take()
            && let Some((_, cells)) = self.rows.last_mut()
        {
            cells.push(cell);
        }
    }

    fn open_row(&mut self, at: usize) {
        self.close_cell();
        self.rows.push((at, Vec::new()));
        self.row = true;
    }

    fn words(&mut self, text: &str, at: usize) {
        match &mut self.cell {
            Some((cell, _)) => cell.push_str(text),
            None => {
                if !text.trim().is_empty() {
                    self.caption_at.get_or_insert(at);
                }
                self.caption.push_str(text);
            }
        }
    }
}

/// A `pre` being read: its code line so far, and whether its opening line has ended (a line break
/// right after `<pre>` is not code, as HTML reads it).
struct Pre {
    code: String,
    opened: bool,
}

/// What is open across the lines of a text, and the markdown lines written so far, each with the
/// line of the text it comes from.
#[derive(Default)]
pub(super) struct Html {
    /// Read in a sentence alone (a tree's inline HTML): every block element is its words.
    inline: bool,
    dropping: Option<String>,
    lists: Vec<bool>,
    links: Vec<Option<String>>,
    holders: Vec<Holder>,
    /// Those opened deeper than blocks nest, whose words stand in the last that does.
    deeper: usize,
    pre: Option<Pre>,
    table: Option<Table>,
    /// A block has ended: words after it start a block of their own.
    ended: bool,
    /// The line being written, where its words start (after its holders' prefix and a list
    /// marker), and where a marker written on it ends.
    current: String,
    words_from: usize,
    marker_end: Option<usize>,
    /// The last line written is blank, and a line was written for the text's line being read.
    blank: bool,
    written: bool,
    at: usize,
    out: Vec<(String, usize)>,
}

/// An element's tag: its name in lower case, whether it closes, and its attributes as written.
struct Tag<'a> {
    name: String,
    closing: bool,
    attributes: &'a str,
}

/// A tag is not longer than this, so a line of opened ones is still read in time.
const LONGEST: usize = 10_000;

/// The tag at the start of `rest` (`<name ...>` or `</name>`), and its length.
fn tag_at(rest: &str) -> Option<(Tag<'_>, usize)> {
    let inner = rest.strip_prefix('<')?;
    let (closing, inner) = match inner.strip_prefix('/') {
        Some(after) => (true, after),
        None => (false, inner),
    };
    let name_len = inner
        .char_indices()
        .take_while(|(_, c)| c.is_ascii_alphanumeric() || *c == '-')
        .count();
    if name_len == 0 || !inner.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let end = inner[..floor_char(inner, LONGEST)].find('>')?;
    if end < name_len {
        return None;
    }
    let after = &inner[name_len..end];
    if !after.is_empty() && !after.starts_with([' ', '\t', '/']) {
        return None;
    }
    let length = 1 + usize::from(closing) + end + 1;
    Some((
        Tag {
            name: inner[..name_len].to_ascii_lowercase(),
            closing,
            attributes: after,
        },
        length,
    ))
}

/// An attribute's value, quoted or bare; an attribute written bare (`checked`) is the empty value.
fn attribute(attributes: &str, name: &str) -> Option<String> {
    let lower = attributes.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find(name) {
        let at = from + found;
        from = at + name.len();
        let before_ok = at == 0 || lower[..at].ends_with([' ', '\t', '\n']);
        let after = &attributes[at + name.len()..];
        let after_ok = after.is_empty() || after.starts_with([' ', '\t', '/', '=']);
        if !before_ok || !after_ok {
            continue;
        }
        let rest = after.trim_start();
        let Some(rest) = rest.strip_prefix('=') else {
            return Some(String::new());
        };
        let rest = rest.trim_start();
        let value = match rest.chars().next() {
            Some(quote @ ('"' | '\'')) => rest[1..].split(quote).next().unwrap_or(""),
            _ => rest.split([' ', '\t', '/', '>']).next().unwrap_or(""),
        };
        return Some(value.to_owned());
    }
    None
}

/// Where `</name` stands in a line, in any case.
fn closing(rest: &str, name: &str) -> Option<usize> {
    let mut tags = rest.match_indices("</").map(|(at, _)| at);
    tags.find(|at| {
        let found = rest.as_bytes().get(at + 2..at + 2 + name.len());
        found.is_some_and(|found| found.eq_ignore_ascii_case(name.as_bytes()))
    })
}

/// An address as a link's parentheses take it.
pub(super) fn address(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    for c in url.chars() {
        match c {
            ' ' => out.push_str("%20"),
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            _ => out.push(c),
        }
    }
    out
}

fn styled(style: Style, closing: bool) -> String {
    if closing { style.off() } else { style.on() }.into()
}

/// A cell's alignment, from its `align`.
fn align(attributes: &str) -> ColumnAlign {
    match attribute(attributes, "align")
        .map(|a| a.to_ascii_lowercase())
        .as_deref()
    {
        Some("center") => ColumnAlign::Center,
        Some("right") => ColumnAlign::End,
        _ => ColumnAlign::Start,
    }
}

impl Html {
    /// A reader of one sentence's HTML alone, as a tree's inline HTML is: no block is drawn.
    pub(super) fn inline() -> Self {
        Self {
            inline: true,
            ..Self::default()
        }
    }

    /// The markdown lines written, each with the line of the text (from 0) it comes from.
    pub(super) fn finish(mut self) -> Vec<(String, usize)> {
        if let Some(pre) = self.pre.take() {
            if !pre.code.is_empty() {
                self.write_code(&pre.code);
            }
            self.write_raw(&format!("{}{FENCE}", self.prefix()));
        }
        if self.table.is_some() {
            self.close_table();
        }
        self.out
    }

    /// Inside a `pre`, whose lines are code.
    pub(super) fn in_pre(&self) -> bool {
        self.pre.is_some()
    }

    /// A line written as markdown, a fence's, in whatever holds it.
    pub(super) fn as_written(&mut self, line: &str, at: usize) {
        self.at = at;
        if self.out.is_empty() && self.current.is_empty() {
            self.start_line();
        }
        let line = format!("{}{line}", self.prefix());
        self.write_raw(&line);
        self.ended = false;
        self.start_line();
    }

    fn prefix(&self) -> String {
        self.holders.iter().map(|h| h.prefix()).collect()
    }

    fn start_line(&mut self) {
        self.current = self.prefix();
        self.words_from = self.current.len();
        self.marker_end = None;
    }

    fn has_words(&self) -> bool {
        !self.current[self.words_from..].trim().is_empty()
    }

    /// Nothing but a list item's marker stands on the line.
    fn marker_only(&self) -> bool {
        self.marker_end == Some(self.current.len())
    }

    fn write_raw(&mut self, line: &str) {
        self.out.push((line.to_owned(), self.at));
        self.blank = line.trim().trim_start_matches('>').trim().is_empty();
        self.written = true;
    }

    /// Writes the line being made and starts the next.
    fn write_line(&mut self) {
        let line = std::mem::take(&mut self.current);
        self.write_raw(&line);
        self.blank = self.marker_end.is_none() && line[self.words_from..].trim().is_empty();
        self.start_line();
    }

    fn write_blank(&mut self) {
        let line = self.prefix().trim_end().to_owned();
        self.write_raw(&line);
        self.blank = true;
    }

    fn write_code(&mut self, code: &str) {
        // markdown keeps code as typed
        let line = format!("{}{}", self.prefix(), decoded(code));
        self.write_raw(&line);
    }

    /// A block starts: what stands before it on its line is written, and a blank line parts it
    /// from the block before.
    fn open_block(&mut self) {
        self.ended = false;
        if self.marker_only() {
            return;
        }
        if self.has_words() {
            self.write_line();
        }
        if !self.blank {
            self.write_blank();
        }
    }

    /// A block ends: its words are written, and words after it start a block of their own.
    fn close_block(&mut self) {
        if self.has_words() {
            self.write_line();
        }
        self.ended = true;
    }

    /// Words, or a mark, go on the line being made.
    fn put(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if let Some(table) = &mut self.table {
            table.words(text, self.at);
            return;
        }
        if let Some(pre) = &mut self.pre {
            pre.code.push_str(text);
            return;
        }
        if self.ended {
            if text.trim().is_empty() {
                return;
            }
            self.open_block();
        }
        self.current.push_str(text);
    }

    /// One line of the text (`at`, from 0) with its HTML read: what is left is written as markdown.
    /// A line that held tags and no words is blank, so it parts the blocks around it.
    pub(super) fn line(&mut self, line: &str, at: usize) {
        self.at = at;
        self.written = false;
        if self.out.is_empty() && self.current.is_empty() {
            self.blank = true;
            self.start_line();
        }
        let mut rest = line;
        // code in a sentence keeps its tags as written
        let mut ticks: Option<usize> = None;
        while let Some(c) = rest.chars().next() {
            if let Some(open) = &self.dropping {
                match closing(rest, open) {
                    Some(at) => {
                        let after = &rest[at..];
                        let end = after.find('>').map_or(after.len(), |e| e + 1);
                        rest = &after[end..];
                        self.dropping = None;
                    }
                    None => rest = "",
                }
                continue;
            }
            if c == '`' && self.pre.is_none() {
                let run = rest.chars().take_while(|c| *c == '`').count();
                ticks = match ticks {
                    Some(open) if open == run => None,
                    None => Some(run),
                    other => other,
                };
                self.put(&rest[..run]);
                rest = &rest[run..];
                continue;
            }
            if c == '<'
                && ticks.is_none()
                && let Some((tag, length)) = tag_at(rest)
            {
                self.tag(&tag);
                rest = &rest[length..];
                continue;
            }
            self.put(&rest[..c.len_utf8()]);
            rest = &rest[c.len_utf8()..];
        }
        self.end_line();
    }

    fn end_line(&mut self) {
        if let Some(table) = &mut self.table {
            table.words(" ", self.at);
            return;
        }
        if let Some(pre) = &mut self.pre {
            let code = std::mem::take(&mut pre.code);
            let opened = std::mem::replace(&mut pre.opened, true);
            if opened || !code.is_empty() {
                self.write_code(&code);
            }
            return;
        }
        if self.has_words() || self.marker_end.is_some() {
            self.write_line();
        } else if !self.written {
            self.write_blank();
            self.start_line();
        } else {
            self.start_line();
        }
    }

    /// What an element that markdown draws in a sentence becomes, if it is one.
    fn inline_mark(&mut self, tag: &Tag<'_>) -> Option<String> {
        Some(match (tag.name.as_str(), tag.closing) {
            ("b" | "strong", closing) => styled(Style::Bold, closing),
            ("i" | "em", closing) => styled(Style::Italic, closing),
            ("del" | "s" | "strike", closing) => styled(Style::Strike, closing),
            ("code" | "kbd" | "samp" | "tt", _) => "`".into(),
            ("mark", closing) => styled(Style::Marked, closing),
            ("br", _) => BREAK.into(),
            ("a", false) => {
                let href = attribute(tag.attributes, "href");
                let opens = href.is_some();
                self.links.push(href);
                if opens { "[".into() } else { String::new() }
            }
            ("a", true) => match self.links.pop().flatten() {
                Some(href) => format!("]({})", address(&href)),
                None => String::new(),
            },
            ("img", false) => match attribute(tag.attributes, "src") {
                Some(src) => {
                    let alt = attribute(tag.attributes, "alt")
                        .unwrap_or_default()
                        .replace([']', '['], "");
                    format!("![{alt}]({})", address(&src))
                }
                None => String::new(),
            },
            _ => return None,
        })
    }

    /// A checkbox's box as a task writes it, or nothing for any other input.
    fn checkbox(tag: &Tag<'_>) -> Option<&'static str> {
        let checkbox = attribute(tag.attributes, "type").is_some_and(|t| t.eq_ignore_ascii_case("checkbox"));
        match (checkbox, attribute(tag.attributes, "checked").is_some()) {
            (false, _) => None,
            (true, true) => Some("[x]"),
            (true, false) => Some("[ ]"),
        }
    }

    fn tag(&mut self, tag: &Tag<'_>) {
        let name = tag.name.as_str();
        if DROPPED.contains(&name) {
            if !tag.closing && !tag.attributes.trim_end().ends_with('/') {
                self.dropping = Some(tag.name.clone());
            }
            return;
        }
        if self.pre.is_some() {
            match (name, tag.closing) {
                ("pre", true) => self.close_pre(),
                ("br", _) => {
                    let code = self
                        .pre
                        .as_mut()
                        .map(|p| std::mem::take(&mut p.code))
                        .unwrap_or_default();
                    self.write_code(&code);
                }
                _ => {}
            }
            return;
        }
        if self.table.is_some() {
            self.table_tag(tag);
            return;
        }
        if self.inline {
            match name {
                "input" if !tag.closing => {
                    if let Some(mark) = Self::checkbox(tag) {
                        self.put(&format!("\\{}\\] ", &mark[..2]));
                    }
                }
                _ => {
                    if let Some(mark) = self.inline_mark(tag) {
                        self.put(&mark);
                    }
                }
            }
            return;
        }
        match (name, tag.closing) {
            ("input", false) => {
                let Some(mark) = Self::checkbox(tag) else { return };
                if self.marker_only() {
                    // the box of the item it opens
                    self.current.push_str(mark);
                    self.current.push(' ');
                } else if !self.has_words() && !self.ended {
                    // a box opening a block is a task of its own
                    self.current.push_str(&format!("- {mark} "));
                    self.words_from = self.current.len();
                    self.marker_end = Some(self.current.len());
                } else {
                    self.put(&format!("\\{}\\] ", &mark[..2]));
                }
            }
            ("ul" | "ol", false) => {
                self.open_block();
                self.lists.push(name == "ol");
            }
            ("ul" | "ol", true) => {
                self.close_block();
                self.lists.pop();
            }
            ("li", false) => {
                self.ended = false;
                if self.has_words() || self.marker_only() {
                    self.write_line();
                }
                let marker = if self.lists.last() == Some(&true) { "1. " } else { "- " };
                self.current.push_str(marker);
                self.words_from = self.current.len();
                self.marker_end = Some(self.current.len());
                self.hold(Holder::Item(marker.len()));
            }
            ("li", true) => self.close_holder(|h| matches!(h, Holder::Item(_))),
            ("blockquote", false) => {
                self.open_block();
                if !self.has_words() {
                    self.current.push_str("> ");
                    self.words_from = self.current.len();
                }
                self.hold(Holder::Quote);
            }
            ("blockquote", true) => self.close_holder(|h| *h == Holder::Quote),
            ("pre", false) => {
                self.open_block();
                let language = attribute(tag.attributes, "lang").unwrap_or_default();
                self.current.push_str(FENCE);
                self.current.push_str(language.trim());
                self.write_line();
                self.pre = Some(Pre {
                    code: String::new(),
                    opened: false,
                });
            }
            ("table", false) => {
                self.open_block();
                self.table = Some(Table::default());
            }
            ("hr", false) => {
                self.open_block();
                self.current.push_str("---");
                self.write_line();
                self.ended = true;
            }
            ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", false) => {
                self.open_block();
                let level = usize::from(name.as_bytes()[1] - b'0');
                self.current.push_str(&format!("{} ", "#".repeat(level)));
            }
            ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", true) => self.close_block(),
            (block, closing) if BLOCKS.contains(&block) => {
                if closing {
                    self.close_block();
                } else {
                    self.open_block();
                }
            }
            _ => {
                if let Some(mark) = self.inline_mark(tag) {
                    self.put(&mark);
                }
            }
        }
    }

    fn hold(&mut self, holder: Holder) {
        match self.holders.len() < NESTED {
            true => self.holders.push(holder),
            false => self.deeper += 1,
        }
    }

    /// The innermost holder `which` picks closes: its words written, the lines after it no longer
    /// in it.
    fn close_holder(&mut self, which: impl Fn(&Holder) -> bool) {
        if self.has_words() || self.marker_only() {
            self.write_line();
        }
        if self.deeper > 0 {
            self.deeper -= 1;
        } else if let Some(at) = self.holders.iter().rposition(which) {
            self.holders.truncate(at);
        }
        self.start_line();
        self.ended = true;
    }

    fn close_pre(&mut self) {
        if let Some(pre) = self.pre.take()
            && !pre.code.is_empty()
        {
            self.write_code(&pre.code);
        }
        let fence = format!("{}{FENCE}", self.prefix());
        self.write_raw(&fence);
        self.start_line();
        self.ended = true;
    }

    fn table_tag(&mut self, tag: &Tag<'_>) {
        let at = self.at;
        let name = tag.name.as_str();
        match (name, tag.closing) {
            ("table", true) => {
                self.close_table();
                return;
            }
            ("tr", false) => {
                if let Some(table) = &mut self.table {
                    table.open_row(at);
                }
                return;
            }
            ("tr", true) => {
                if let Some(table) = &mut self.table {
                    table.close_cell();
                    table.row = false;
                }
                return;
            }
            ("td" | "th", false) => {
                if let Some(table) = &mut self.table {
                    table.close_cell();
                    if !table.row {
                        table.open_row(at);
                    }
                    table.cell = Some((String::new(), align(tag.attributes)));
                }
                return;
            }
            ("td" | "th", true) => {
                if let Some(table) = &mut self.table {
                    table.close_cell();
                }
                return;
            }
            _ => {}
        }
        let words = match (name, tag.closing) {
            ("input", false) => Self::checkbox(tag).map(|mark| format!("\\{}\\] ", &mark[..2])),
            _ => self.inline_mark(tag),
        };
        let words = words.unwrap_or_else(|| {
            if BLOCKS.contains(&name) || name == "li" {
                " ".into()
            } else {
                String::new()
            }
        });
        if let Some(table) = &mut self.table {
            table.words(&words, at);
        }
    }

    /// A table read whole: its caption a paragraph above it, then its rows as markdown writes
    /// them, the first its head.
    fn close_table(&mut self) {
        let Some(mut table) = self.table.take() else { return };
        table.close_cell();
        let caption = table.caption.split_whitespace().collect::<Vec<_>>().join(" ");
        if !caption.is_empty() {
            self.at = table.caption_at.unwrap_or(self.at);
            self.current.push_str(&caption);
            self.write_line();
            self.write_blank();
        }
        let rows: Vec<_> = table.rows.into_iter().filter(|(_, cells)| !cells.is_empty()).collect();
        let width = rows.iter().map(|(_, cells)| cells.len()).max().unwrap_or(0);
        let prefix = self.prefix();
        // the head is as wide as the widest row, which are written as they are
        let written = |cells: &[(String, ColumnAlign)]| {
            let mut line = prefix.clone();
            line.push('|');
            for (words, _) in cells {
                let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
                line.push_str(&format!(" {} |", words.replace('|', "\\|")));
            }
            line
        };
        let end = self.at;
        for (k, (at, cells)) in rows.iter().enumerate() {
            self.at = *at;
            let mut line = written(cells);
            if k == 0 {
                line.push_str(&"  |".repeat(width - cells.len()));
            }
            self.write_raw(&line);
            if k == 0 {
                let mut line = prefix.clone();
                line.push('|');
                for k in 0..width {
                    line.push_str(match cells.get(k).map(|c| c.1) {
                        Some(ColumnAlign::Center) => " :---: |",
                        Some(ColumnAlign::End) => " ---: |",
                        _ => " --- |",
                    });
                }
                self.write_raw(&line);
            }
        }
        self.at = end;
        self.start_line();
        self.ended = true;
    }
}

#[cfg(test)]
mod tests {
    use super::super::inline::Style;
    use super::super::parse::{self, BREAK, Block, ColumnAlign, ListItem, Source, Text, blocks, with_html};

    /// The lines read, each style's marks as markdown writes them.
    fn read(text: &str) -> Vec<String> {
        let mut lines = with_html(text.lines().map(str::to_owned).collect());
        let marks = [
            (Style::Bold, "**"),
            (Style::Italic, "*"),
            (Style::Strike, "~~"),
            (Style::Marked, "=="),
        ];
        for line in &mut lines {
            for (style, mark) in marks {
                *line = line.replace([style.on(), style.off()], mark);
            }
        }
        lines
    }

    fn drawn(text: &str) -> Vec<Block> {
        whole(text).blocks
    }

    fn whole(text: &str) -> Text {
        parse::read(
            text,
            Source {
                html: true,
                ..Source::default()
            },
        )
    }

    #[test]
    fn letters_of_more_bytes_after_an_ampersand_are_kept() {
        let text = "<pre>& bl\u{e5}b\u{e6}r og r\u{f8}mme &lt;3</pre>";
        let code = "& bl\u{e5}b\u{e6}r og r\u{f8}mme <3";
        assert_eq!(whole(text).blocks, [Block::Code(String::new(), code.into())]);
    }

    #[test]
    fn code_keeps_its_tags_wherever_it_stands() {
        for (before, line) in [("1.  Step\n\n", "    "), ("> Said\n>\n", "> ")] {
            let text = format!("{before}{line}```html\n{line}<b>x</b> <!-- y --> %%\n{line}```");
            let read = format!("{:?}", whole(&text).blocks);
            assert!(read.contains("<b>x</b> <!-- y --> %%"), "{read}");
        }
        let read = whole("<div>\n    <p>Held</p>\n\n    <b>code</b>\n</div>");
        assert_eq!(read.blocks[0], Block::Paragraph("Held".into()));
        assert_eq!(read.blocks[1], Block::Code(String::new(), "<b>code</b>".into()));
    }

    #[test]
    fn elements_nested_deep_are_read_in_time() {
        let start = crate::work::Work::start();
        for tag in [
            "<blockquote>",
            "<ul><li>",
            "<div>",
            "<b>",
            "<a href=x>",
            "<table><tr><td>",
            "<script>",
            "<a",
            "<pre>\n&",
        ] {
            whole(&tag.repeat(50_000 / tag.len()));
            whole(&format!("{tag}\u{e5}\n").repeat(5_000));
        }
        let wide = format!(
            "<table><tr>{}</tr>{}</table>",
            "<td>a</td>".repeat(3000),
            "<tr><td>a</td></tr>".repeat(3000)
        );
        whole(&wide);
        start.under(20);
    }

    #[test]
    fn an_address_keeps_its_parentheses() {
        let read = whole("<a href=\"https://example.org/A_(b)\">the page</a>").blocks;
        assert_eq!(
            read,
            [Block::Paragraph("[the page](https://example.org/A_%28b%29)".into())]
        );
    }

    #[test]
    fn marks_markdown_has_are_read_as_its_own() {
        assert_eq!(
            read("A <b>bold</b>, <em>leaning</em> and <del>gone</del> <kbd>Ctrl</kbd> word."),
            ["A **bold**, *leaning* and ~~gone~~ `Ctrl` word."]
        );
        assert_eq!(
            read(r#"See <a href="https://example.org/runs">the runs</a> and <img src="chart.png" alt="Runs">."#),
            ["See [the runs](https://example.org/runs) and ![Runs](chart.png)."]
        );
        assert_eq!(read("A <mark>held</mark> run."), ["A ==held== run."]);
    }

    #[test]
    fn scripts_go_and_other_elements_leave_their_words() {
        assert_eq!(
            read("<div align=\"center\">\n<script>\nalert(1)\n</script>\nKept <span>words</span>\n</div>"),
            ["", "", "", "", "Kept words", ""]
        );
        assert_eq!(
            read("<ul>\n<li>First</li>\n<li>Second</li>\n</ul>"),
            ["", "- First", "- Second", ""]
        );
        assert_eq!(read("<h2>Hand-over</h2>"), ["## Hand-over"]);
        assert_eq!(
            drawn("<style>p { color: red }</style>Words <sup>2</sup> and <ins>more</ins>."),
            [Block::Paragraph("Words 2 and more.".into())]
        );
    }

    #[test]
    fn a_block_element_is_a_block_of_its_own() {
        assert_eq!(
            drawn("<p>First</p><p>Second</p><div>Third</div>"),
            [
                Block::Paragraph("First".into()),
                Block::Paragraph("Second".into()),
                Block::Paragraph("Third".into()),
            ]
        );
        assert_eq!(
            drawn("Before<h3>Title</h3>after<hr>end"),
            [
                Block::Paragraph("Before".into()),
                Block::Heading(3, "Title".into()),
                Block::Paragraph("after".into()),
                Block::Rule,
                Block::Paragraph("end".into()),
            ]
        );
        assert_eq!(
            drawn("<ul><li>One</li><li>Two<ol><li>Inner</li></ol></li></ul>"),
            [Block::List(
                None,
                vec![
                    ListItem::text("One"),
                    ListItem {
                        task: None,
                        blocks: vec![
                            Block::Paragraph("Two".into()),
                            Block::List(Some(1), vec![ListItem::text("Inner")]),
                        ],
                    },
                ],
            )]
        );
    }

    #[test]
    fn a_line_break_is_markdowns_hard_break() {
        assert_eq!(
            drawn("First<br>second<br/>\nthird"),
            [Block::Paragraph(format!("First{BREAK}second{BREAK}third"))]
        );
        assert_eq!(
            blocks("First  \nsecond\\\nthird\nfourth  "),
            [Block::Paragraph(format!("First{BREAK}second{BREAK}third fourth"))]
        );
    }

    #[test]
    fn a_quote_and_preformatted_code() {
        assert_eq!(
            drawn("<blockquote>\nHeld <b>back</b>\n<p>Second</p></blockquote>After"),
            [
                Block::Quote(
                    None,
                    vec![
                        Block::Paragraph("Held \u{e004}back\u{e005}".into()),
                        Block::Paragraph("Second".into())
                    ]
                ),
                Block::Paragraph("After".into()),
            ]
        );
        assert_eq!(
            drawn("Run it:<pre lang=\"bash\"><code>make all\n  echo &lt;done&gt;\n</code></pre>Then"),
            [
                Block::Paragraph("Run it:".into()),
                Block::Code("bash".into(), "make all\n  echo <done>".into()),
                Block::Paragraph("Then".into()),
            ]
        );
    }

    #[test]
    fn a_table_is_read_as_a_table() {
        let text = "<table>\n<caption>Runs</caption>\n<tr><th>Job</th><th align=\"right\">Took</th></tr>\n\
                    <tr><td><b>nightly-export</b></td><td>4 s</td></tr>\n<tr><td>a | b</td></tr>\n</table>";
        assert_eq!(
            drawn(text),
            [
                Block::Paragraph("Runs".into()),
                Block::Table(
                    vec![ColumnAlign::Start, ColumnAlign::End],
                    vec!["Job".into(), "Took".into()],
                    vec![
                        vec!["\u{e004}nightly-export\u{e005}".into(), "4 s".into()],
                        vec!["a | b".into()],
                    ],
                ),
            ]
        );
    }

    #[test]
    fn a_checkbox_is_a_tasks_box() {
        assert_eq!(
            drawn(
                "<ul><li><input type=\"checkbox\" checked disabled> Shipped</li><li><input type=checkbox> Next</li></ul>"
            ),
            [Block::List(
                None,
                vec![
                    ListItem {
                        task: Some(true),
                        blocks: vec![Block::Paragraph("Shipped".into())],
                    },
                    ListItem {
                        task: Some(false),
                        blocks: vec![Block::Paragraph("Next".into())],
                    },
                ],
            )]
        );
        assert_eq!(
            drawn("<p><input type=\"checkbox\"> Alone</p>"),
            [Block::List(
                None,
                vec![ListItem {
                    task: Some(false),
                    blocks: vec![Block::Paragraph("Alone".into())],
                }],
            )]
        );
        assert_eq!(drawn("<input type=\"text\">Typed"), [Block::Paragraph("Typed".into())]);
    }

    #[test]
    fn blocks_keep_the_lines_they_were_written_on() {
        let read = whole("<p>First</p><p>Second</p>\n\n<table>\n<tr><td>a</td></tr>\n<tr><td>b</td></tr>\n</table>");
        assert_eq!(read.blocks.len(), 3);
        let lines: Vec<_> = read.lines.iter().map(|s| (s.first, s.last)).collect();
        assert_eq!(lines, [(1, 1), (1, 1), (4, 5)]);
    }

    #[test]
    fn code_keeps_its_tags() {
        assert_eq!(read("Write `<b>` for bold."), ["Write `<b>` for bold."]);
    }
}
