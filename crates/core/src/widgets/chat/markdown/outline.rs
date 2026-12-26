//! The data that all the blocks of a text use. It has the rows of the page, the ids of its headings and the numbers of
//! its footnotes. The code finds this data one time, with the text. Thus a page can draw only some of the blocks.

use std::collections::HashMap;

use super::Read;
use super::inline::RunLink;
use super::parse::{Block, ListItem, UniqueIds, heading_id};

/// What stands in a row of a long page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Piece {
    Yaml,
    /// The block at this index of the text.
    Block(usize),
    /// An item of the list at this index of the text.
    Item(usize, usize),
    /// The footnote of this number, from 0.
    Note(usize),
}

/// What a row holds, to tell whether it is the same after an edit.
#[derive(PartialEq)]
enum Held<'a> {
    Yaml(&'a Option<String>),
    Block(&'a Block),
    Item(&'a ListItem),
    Note(Option<&'a Vec<Block>>),
}

/// A place in the text that a link or the app can ask for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Goal {
    /// The block at this path.
    Line(Vec<usize>),
    /// The heading with this id.
    Heading(String),
    /// The footnote of this number, from 1, and where it is first referred to.
    Note(usize),
    Reference(usize),
}

struct Heading {
    level: u8,
    path: Vec<usize>,
    id: String,
    words: String,
}

#[derive(Default)]
pub(super) struct Outline {
    pub rows: Vec<Piece>,
    /// Each block's first row.
    first: Vec<usize>,
    headings: Vec<Heading>,
    by_path: HashMap<Vec<usize>, usize>,
    by_id: HashMap<String, usize>,
    /// The labels of the footnotes referred to, in the order their references came, their numbers,
    /// and the block each is first referred to in.
    pub notes: Vec<String>,
    numbers: HashMap<String, usize>,
    references: Vec<Vec<usize>>,
}

/// Where a footnote's path starts, away from those of the text's own blocks.
pub(super) fn note_path(note: usize) -> usize {
    usize::MAX - note
}

impl Outline {
    pub fn of(read: &Read, yaml: bool) -> Self {
        let mut walk = Walk {
            read,
            ids: UniqueIds::default(),
            out: Outline::default(),
        };
        walk.blocks(&read.blocks, &mut Vec::new());
        // a note may refer to a further one, drawn after it
        let mut at = 0;
        while let Some(label) = walk.out.notes.get(at).cloned() {
            if let Some(blocks) = read.notes.get(&label) {
                walk.blocks(blocks, &mut vec![note_path(at), 0]);
            }
            at += 1;
        }
        let mut out = walk.out;
        out.rows.extend(yaml.then_some(Piece::Yaml));
        for (index, block) in read.blocks.iter().enumerate() {
            out.first.push(out.rows.len());
            match block {
                Block::Footnote(..) => {}
                Block::List(_, items) if items.len() > 1 => {
                    out.rows.extend((0..items.len()).map(|item| Piece::Item(index, item)));
                }
                _ => out.rows.push(Piece::Block(index)),
            }
        }
        out.rows.extend((0..out.notes.len()).map(Piece::Note));
        out
    }

    /// The row the block at `path` stands in.
    pub fn row(&self, path: &[usize]) -> Option<usize> {
        let block = *path.first()?;
        if usize::MAX - block < self.notes.len() {
            return Some(self.rows.len() - self.notes.len() + (usize::MAX - block));
        }
        let first = *self.first.get(block)?;
        let item = path.get(1).filter(|_| self.is_split(block));
        Some(first + item.copied().unwrap_or(0))
    }

    /// Whether the block at this index is a list with a row for each item.
    pub fn is_split(&self, block: usize) -> bool {
        let first = self.first.get(block).and_then(|row| self.rows.get(*row));
        matches!(first, Some(Piece::Item(..)))
    }

    pub fn row_of(&self, goal: &Goal) -> Option<usize> {
        match goal {
            Goal::Line(path) => self.row(path),
            Goal::Heading(id) => self.row(&self.headings[*self.by_id.get(id)?].path),
            Goal::Note(number) => self.row(&[note_path(number.checked_sub(1)?)]),
            Goal::Reference(number) => self.row(self.references.get(number.checked_sub(1)?)?),
        }
    }

    /// The id of the heading at `path`.
    pub fn heading(&self, path: &[usize]) -> Option<&str> {
        self.by_path.get(path).map(|at| self.headings[*at].id.as_str())
    }

    /// The heading a reader is in, of those down to `level`: the last one `passed`, told each by its
    /// id and its row, or the first while none is; the last at the text's end, which may never
    /// reach the top.
    pub fn active(&self, level: u8, at_end: bool, passed: impl Fn(&str, Option<usize>) -> bool) -> Option<&str> {
        let own = || self.headings.iter().filter(|heading| heading.level <= level);
        let last = own().rfind(|heading| at_end || passed(&heading.id, self.row(&heading.path)));
        Some(last.or_else(|| own().next())?.id.as_str())
    }

    /// The first heading with this id or these words.
    pub fn named(&self, name: &str) -> Option<Goal> {
        let id = heading_id(name);
        let found = self.headings.iter().find(|h| h.id == id || h.words == name)?;
        Some(Goal::Heading(found.id.clone()))
    }

    /// The number of the footnote with this label, from 1.
    pub fn number(&self, label: &str) -> Option<usize> {
        self.numbers.get(&label.to_lowercase()).copied()
    }

    /// Whether the block at `path` is the first to refer to this footnote.
    pub fn refers_first(&self, path: &[usize], number: usize) -> bool {
        let first = number.checked_sub(1).and_then(|at| self.references.get(at));
        first.is_some_and(|first| first == path)
    }
}

struct Walk<'a> {
    read: &'a Read,
    ids: UniqueIds,
    out: Outline,
}

impl Walk<'_> {
    fn blocks(&mut self, blocks: &[Block], path: &mut Vec<usize>) {
        for (index, block) in blocks.iter().enumerate() {
            path.push(index);
            for sentence in sentences(block) {
                self.references(sentence, path);
            }
            match block {
                Block::Heading(level, text) => {
                    let words = self.read.plain(text);
                    let id = self.ids.take(heading_id(&words));
                    let at = self.out.headings.len();
                    self.out.by_path.insert(path.clone(), at);
                    self.out.by_id.insert(id.clone(), at);
                    self.out.headings.push(Heading {
                        level: *level,
                        path: path.clone(),
                        id,
                        words,
                    });
                }
                Block::Quote(_, inner) => self.blocks(inner, path),
                Block::List(_, items) => {
                    for (index, item) in items.iter().enumerate() {
                        path.push(index);
                        self.blocks(&item.blocks, path);
                        path.pop();
                    }
                }
                _ => {}
            }
            path.pop();
        }
    }

    fn references(&mut self, sentence: &str, path: &[usize]) {
        if self.read.notes.is_empty() || !sentence.contains("[^") {
            return;
        }
        for run in self.read.runs(sentence).iter() {
            let Some(RunLink::Footnote(label)) = &run.link else {
                continue;
            };
            let label = label.to_lowercase();
            if self.read.notes.contains_key(&label) && !self.out.numbers.contains_key(&label) {
                self.out.notes.push(label.clone());
                self.out.numbers.insert(label, self.out.notes.len());
                self.out.references.push(path.to_vec());
            }
        }
    }
}

/// The sentences a block has of its own, beside those of the blocks it holds.
pub(super) fn sentences(block: &Block) -> Vec<&str> {
    match block {
        Block::Heading(_, text) | Block::Paragraph(text) => vec![text],
        Block::Quote(Some(head), _) => head.title.as_deref().into_iter().collect(),
        Block::Math(_, written) => vec![written],
        Block::Table(_, head, rows) => {
            let cells = head.iter().chain(rows.iter().flatten());
            cells.map(String::as_str).collect()
        }
        _ => Vec::new(),
    }
}

/// How many rows two texts have alike, from their first row on and from their last back.
pub(super) fn alike(one: &Read, other: &Read) -> (usize, usize) {
    let (a, b) = (&one.outline.rows, &other.outline.rows);
    let same = |x: &Piece, y: &Piece| one.held(*x) == other.held(*y);
    let first = a.iter().zip(b).take_while(|(x, y)| same(x, y)).count();
    let left = a.len().min(b.len()) - first;
    let tail = a.iter().rev().zip(b.iter().rev()).take(left);
    (first, tail.take_while(|(x, y)| same(x, y)).count())
}

impl Read {
    fn held(&self, row: Piece) -> Held<'_> {
        match row {
            Piece::Yaml => Held::Yaml(&self.yaml),
            Piece::Block(at) => Held::Block(&self.blocks[at]),
            Piece::Item(at, item) => match &self.blocks[at] {
                Block::List(_, items) => Held::Item(&items[item]),
                block => Held::Block(block),
            },
            Piece::Note(at) => Held::Note(self.notes.get(&self.outline.notes[at])),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MarkdownView;

    fn read(text: &str) -> Read {
        let view = MarkdownView::new("text", text.to_owned());
        view.read(view.ways())
    }

    #[test]
    fn the_places_of_a_text_are_known_before_it_is_drawn() {
        let read = read(
            "# Tides\n\nHigh water.[^b]\n\n- one\n- two[^a]\n\n  ## Tides\n\n> ### Low\n\n[^a]: First.\n[^b]: Second.\n",
        );
        let outline = &read.outline;
        let (block, item) = (Piece::Block, Piece::Item);
        let rows = [
            block(0),
            block(1),
            item(2, 0),
            item(2, 1),
            block(3),
            Piece::Note(0),
            Piece::Note(1),
        ];
        assert_eq!(outline.rows, rows);
        let row = |goal| outline.row_of(&goal);
        assert_eq!(outline.named("tides"), Some(Goal::Heading("tides".to_owned())));
        assert_eq!(
            row(Goal::Heading("tides-1".to_owned())),
            Some(3),
            "in the list's second item"
        );
        assert_eq!(row(Goal::Heading("low".to_owned())), Some(4));
        assert_eq!(row(Goal::Heading("ebb".to_owned())), None);
        assert_eq!((outline.number("B"), outline.number("a")), (Some(1), Some(2)));
        assert_eq!((row(Goal::Note(2)), row(Goal::Reference(2))), (Some(6), Some(3)));
        assert_eq!(
            (row(Goal::Note(0)), row(Goal::Note(3)), row(Goal::Line(vec![9]))),
            (None, None, None)
        );
    }

    #[test]
    fn the_heading_read_is_the_last_one_passed() {
        let read = read("# Tides\n\nHigh water.\n\n## Ebb\n\n### Low\n\n## Flood\n");
        let at = |level, at_end, top: usize| {
            let passed = move |_: &str, row: Option<usize>| row.is_some_and(|row| row < top);
            read.outline.active(level, at_end, passed).map(str::to_owned)
        };
        assert_eq!(at(3, false, 0).as_deref(), Some("tides"), "none is passed");
        assert_eq!(at(3, false, 4).as_deref(), Some("low"));
        assert_eq!(at(2, false, 4).as_deref(), Some("ebb"), "one deeper is not told");
        assert_eq!(at(3, true, 0).as_deref(), Some("flood"));
        assert_eq!(at(0, false, 9), None);
    }

    #[test]
    fn what_an_edit_left_alone_is_told() {
        let before = read("one\n\ntwo\n\nthree\n\nfour");
        assert_eq!(alike(&before, &read("one\n\nten\n\nfive\n\nthree\n\nfour")), (1, 2));
        assert_eq!(alike(&before, &before), (4, 0));
        assert_eq!(alike(&before, &read("")), (0, 0));
        assert_eq!(alike(&read("one\n\none"), &read("one\n\none\n\none")), (2, 0));
    }
}
