//! The state that a text keeps between frames. A long text is divided into rows, and only the visible rows get a
//! layout.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, Bounds, Context, ElementId, Entity, FocusHandle, Hsla, Pixels, ScrollHandle, Window, canvas, div, prelude::*,
    px,
};

use super::inline::RunLink;
use super::outline::{Goal, Piece, alike, note_path, sentences};
use super::parse::{Block, ListItem};
use super::{Draw, INDENT, Kept, PARAGRAPH, Read, SET_OFF, callout_title};
use crate::widgets::chat::page_text::{PageRow, PageTexts, Unseen};
use crate::within::within;
use crate::{RowHeights, innermost, rows_in_view};

/// A text of more rows than this is drawn where it is in sight alone. A row is a block, or an item
/// of a list.
const LONG: usize = 100;
/// How often a jump is set right as the rows around its goal get their real heights.
const TRIES: usize = 8;
/// How wide a page is taken to be before it was drawn.
const WIDTH: Pixels = px(640.0);

/// How tall a row is: as it was drawn at a width, or by a guess.
#[derive(Clone, Copy)]
struct Height {
    tall: Pixels,
    at: Option<Pixels>,
}

/// What a text keeps between frames.
#[derive(Default)]
pub(super) struct Page {
    pub kept: Kept,
    /// The line it was last opened at, with the text, and how many times lately.
    pub line: Option<(usize, gpui::SharedString)>,
    pub marked: usize,
    pub revealed: Option<gpui::SharedString>,
    /// The heading the app was last told a reader is in.
    active: Option<gpui::SharedString>,
    /// The callouts pressed open or shut, by their path.
    pub folds: HashMap<Vec<usize>, bool>,
    /// The place to bring into view, and the frames it was sought in.
    goal: Option<(Goal, usize)>,
    /// Each row's height, none for one to be guessed.
    heights: Vec<Option<Height>>,
    width: Option<Pixels>,
    /// Where wide tables and code were scrolled to, and the notes drawn in place: kept here, as
    /// what a row holds is forgotten while it is out of sight.
    scrolls: HashMap<(usize, ElementId), ScrollHandle>,
    embeds: HashMap<ElementId, Entity<Page>>,
    texts: Rc<PageTexts>,
    focus: HashMap<usize, FocusHandle>,
}

/// Where the headings stand in a frame, for the app that asks which one a reader is in.
#[derive(Default)]
pub(super) struct Headings {
    /// The tops of those drawn, by their ids.
    tops: RefCell<HashMap<String, Pixels>>,
    /// The first row in sight where only some are drawn.
    first: Cell<usize>,
}

/// How far under the top a heading is taken to have reached it.
const AT_TOP: Pixels = px(96.0);

impl Page {
    /// Takes a text read anew, with the heights of the rows it has as before.
    pub fn read(&mut self, read: Read) {
        let old = std::mem::replace(&mut self.kept.read, Rc::new(read));
        let read = &self.kept.read;
        let rows = read.outline.rows.len();
        if rows <= LONG / 2 {
            self.heights.clear();
            return;
        }
        let known = std::mem::take(&mut self.heights);
        self.heights = vec![None; rows];
        if known.len() == old.outline.rows.len() {
            let (first, last) = alike(&old, read);
            self.heights[..first].copy_from_slice(&known[..first]);
            self.heights[rows - last..].copy_from_slice(&known[known.len() - last..]);
            if known.len() == rows {
                // a row written in is about as tall as it was
                for at in first..rows - last {
                    self.heights[at] = known[at].map(|height| Height { at: None, ..height });
                }
            }
        }
        self.scrolls.retain(|(row, _), _| *row < rows);
    }

    pub fn go(&mut self, goal: Goal) {
        self.goal = Some((goal, 0));
    }

    /// The place to bring into view in this frame.
    pub fn seek(&mut self) -> Option<Goal> {
        let (goal, tries) = self.goal.as_mut()?;
        *tries += 1;
        if *tries > TRIES {
            self.goal = None;
            return None;
        }
        Some(goal.clone())
    }

    pub fn arrived(&mut self) {
        self.goal = None;
    }

    /// Where a thing in this row was scrolled to.
    pub fn scroll(&mut self, row: usize, id: &ElementId) -> ScrollHandle {
        self.scrolls.entry((row, id.clone())).or_default().clone()
    }

    /// What the note drawn in place under this id keeps.
    pub fn embed(&mut self, id: &ElementId, cx: &mut Context<Self>) -> Entity<Page> {
        if let Some(page) = self.embeds.get(id) {
            return page.clone();
        }
        let page = cx.new(|_| Page::default());
        cx.observe(&page, |_, _, cx| cx.notify()).detach();
        self.embeds.insert(id.clone(), page.clone());
        page
    }

    fn stands(&mut self, row: usize, tall: Pixels, width: Pixels) {
        if self.width.is_none() {
            // what was guessed for another width is guessed again
            for height in &mut self.heights {
                *height = height.filter(|height| height.at.is_some());
            }
        }
        self.width = Some(width);
        if let Some(height) = self.heights.get_mut(row) {
            *height = Some(Height { tall, at: Some(width) });
        }
    }
}

impl Draw {
    /// Laid over a heading, for [`Self::tells_active`] to know where it stands.
    pub fn stands(&self, id: &str) -> Option<impl IntoElement + use<>> {
        let (headings, id) = (self.headings.clone()?, id.to_owned());
        let stand = move |bounds: Bounds<Pixels>, _: &mut Window, _: &mut App| {
            headings.tops.borrow_mut().insert(id.clone(), bounds.top());
        };
        Some(canvas(stand, |_, _, _, _| {}).absolute().inset_0())
    }

    /// After the text, tells the app which heading a reader is in, when it is another.
    pub fn tells_active(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let (level, told) = self.md.active.clone()?;
        let (headings, page, read) = (self.headings.clone()?, self.page.clone(), self.read.clone());
        let scroll = self.md.scroll.clone().or_else(|| innermost::<ScrollHandle>(cx));
        let find = move |_: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            let top = match &scroll {
                Some(scroll) => scroll.bounds().top(),
                None => window.content_mask().bounds.top(),
            };
            let at_end = scroll.as_ref().is_some_and(|scroll| {
                let down = -scroll.offset().y;
                down > px(0.0) && down >= scroll.max_offset().y - px(2.0)
            });
            let tops = headings.tops.borrow();
            let passed = |id: &str, row: Option<usize>| match tops.get(id) {
                Some(at) => *at - top <= AT_TOP,
                None => row.is_some_and(|row| row < headings.first.get()),
            };
            let active = read.outline.active(level, at_end, passed);
            if active == page.read(cx).active.as_deref() {
                return;
            }
            let active = active.map(|id| gpui::SharedString::from(id.to_owned()));
            let (page, told) = (page.clone(), told.clone());
            window.defer(cx, move |window, cx| {
                if page.read(cx).active == active {
                    return;
                }
                page.update(cx, |page, _| page.active = active.clone());
                if let Some(id) = active {
                    told(&id, window, cx);
                }
            });
        };
        Some(canvas(find, |_, _, _, _| {}).absolute().size_0())
    }

    pub fn is_long(&self) -> bool {
        self.read.outline.rows.len() > LONG
    }

    /// The text as rows, those in sight and those that something still holds drawn.
    pub fn in_view(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let measure = self.md.measure.then(|| self.measure(window)).flatten();
        let page = self.page.clone();
        let texts = page.read(cx).texts.clone();
        let kept = self.kept(texts.take_ends(cx), window, cx);
        let heights = self.heights(cx);
        let scroll = self.md.scroll.clone().or_else(|| innermost::<ScrollHandle>(cx));
        let unseen = ElementId::from((self.md.id.clone(), "unseen"));
        let headings = self.headings.clone();

        let draw = Rc::new(RefCell::new(self));
        let row = {
            let (draw, page) = (draw.clone(), page.clone());
            move |row: usize, window: &mut Window, cx: &mut App| {
                let drawn = draw.borrow_mut().row(row, measure, window, cx);
                let focus = cx.focus_handle();
                page.update(cx, |page, _| page.focus.insert(row, focus.clone()));
                let texts = texts.clone();
                let column = div().flex().flex_col().min_w_0().w_full().children(drawn);
                within(PageRow { row, texts }, column).holding(focus).into_any_element()
            }
        };
        let kept_row = row.clone();
        let sure = page.clone();
        let wide = Rc::new(Cell::new(WIDTH));
        let drawn_at = wide.clone();
        rows_in_view(heights, move |shown, width, window, cx| {
            drawn_at.set(width);
            if let Some(headings) = &headings {
                headings.first.set(shown.start);
            }
            shown.map(|at| row(at, window, cx)).collect()
        })
        .keeping(kept, kept_row)
        .unseen(move |rows, _, _| {
            let (draw, id) = (draw.clone(), (unseen.clone(), rows.start.to_string()));
            let words = move |cx: &mut App| match draw.try_borrow_mut() {
                Ok(mut draw) => draw.words(rows.clone(), cx),
                Err(_) => String::new(),
            };
            Unseen::new(id, words).into_any_element()
        })
        .steady(
            move |row, width, cx| {
                let height = sure.read(cx).heights.get(row).copied().flatten();
                height.is_some_and(|height| height.at == Some(width))
            },
            scroll,
        )
        .measured(move |row, tall, window, cx| {
            let (page, width) = (page.clone(), wide.get());
            window.defer(cx, move |_, cx| {
                page.update(cx, |page, cx| {
                    page.stands(row, tall, width);
                    cx.notify();
                });
            });
        })
    }

    /// The rows drawn wherever they stand: `ends` of the selection, the one a jump goes to, and
    /// the one that has the focus.
    fn kept(&self, ends: Vec<usize>, window: &Window, cx: &mut App) -> Vec<usize> {
        let mut kept = ends;
        let outline = &self.read.outline;
        kept.extend(self.goal.as_ref().and_then(|goal| outline.row_of(goal)));
        let rows = self.page.update(cx, |page, _| std::mem::take(&mut page.focus));
        let focused = rows.iter().find(|(_, focus)| focus.contains_focused(window, cx));
        if let Some((&row, _)) = focused.filter(|(row, _)| **row < outline.rows.len()) {
            // the Tab key goes from it to the nearest thing that takes the focus
            kept.push(row);
            kept.extend((row + 1..outline.rows.len()).find(|row| self.takes_focus(*row)));
            kept.extend((0..row).rev().find(|row| self.takes_focus(*row)));
        }
        kept
    }

    /// The blocks a row holds.
    fn held(&self, row: usize) -> &[Block] {
        let read = &self.read;
        match read.outline.rows[row] {
            Piece::Yaml => &[],
            Piece::Block(at) => std::slice::from_ref(&read.blocks[at]),
            Piece::Item(at, item) => match &read.blocks[at] {
                Block::List(_, items) => &items[item].blocks,
                block => std::slice::from_ref(block),
            },
            Piece::Note(at) => read.notes.get(&read.outline.notes[at]).map_or(&[], Vec::as_slice),
        }
    }

    fn takes_focus(&self, row: usize) -> bool {
        self.read.outline.rows[row] == Piece::Yaml || self.held(row).iter().any(|block| self.has_stop(block))
    }

    fn has_stop(&self, block: &Block) -> bool {
        let answers = &self.md.answers;
        let link = |link: &RunLink| match link {
            RunLink::Image { to, .. } => to.is_some(),
            RunLink::Note { .. } => answers.open.is_some(),
            RunLink::Mention(_) => answers.mention.is_some(),
            _ => true,
        };
        match block {
            Block::Code(..) | Block::Embed(..) => return true,
            Block::Part(id) => return self.part(id).is_some(),
            Block::Quote(Some(head), _) if head.fold.is_some() => return true,
            Block::Quote(_, inner) if inner.iter().any(|block| self.has_stop(block)) => return true,
            Block::List(_, items) => return items.iter().flat_map(|item| &item.blocks).any(|b| self.has_stop(b)),
            _ => {}
        }
        let runs = sentences(block).into_iter().flat_map(|text| self.runs(text));
        runs.into_iter().any(|run| run.link.as_ref().is_some_and(link))
    }

    /// How tall the rows are, those not drawn yet guessed from what they hold.
    fn heights(&self, cx: &mut App) -> RowHeights {
        let page = self.page.read(cx);
        let width = f32::from(page.width.unwrap_or(WIDTH));
        let missing = page.heights.iter().enumerate().filter(|(_, height)| height.is_none());
        let guessed: Vec<_> = missing.map(|(row, _)| (row, px(self.guess(row, width)))).collect();
        self.page.update(cx, |page, _| {
            for (row, tall) in guessed {
                page.heights[row] = Some(Height { tall, at: None });
            }
            RowHeights::each(page.heights.iter().flatten().map(|height| height.tall))
        })
    }

    fn guess(&self, row: usize, width: f32) -> f32 {
        match self.read.outline.rows[row] {
            Piece::Yaml => self.code_height(self.read.yaml.as_deref().unwrap_or_default()) + SET_OFF.1,
            Piece::Block(at) => self.gap(at) + self.height(&self.read.blocks[at], width),
            Piece::Item(at, item) => self.item_gap(at, item) + self.column(self.held(row), width - INDENT),
            Piece::Note(_) => PARAGRAPH.0 + self.column(self.held(row), width - INDENT),
        }
    }

    fn column(&self, blocks: &[Block], width: f32) -> f32 {
        let between = PARAGRAPH.0 * blocks.len().saturating_sub(1) as f32;
        blocks
            .iter()
            .map(|block| self.height(block, width))
            .sum::<f32>()
            .max(self.relaxed)
            + between
    }

    fn code_height(&self, code: &str) -> f32 {
        code.lines().count().max(1) as f32 * self.relaxed + 26.0
    }

    /// About how tall a block is, a letter taken to be half its size wide.
    fn height(&self, block: &Block, width: f32) -> f32 {
        let width = width.max(80.0);
        let lines = |text: &str, size: f32| (text.len() as f32 * size * 0.5 / width).ceil().max(1.0);
        match block {
            Block::Heading(level, text) => {
                let spec = self.heading(self.level(*level)).0;
                lines(text, spec.size) * spec.line_height
            }
            Block::Paragraph(text) => lines(text, self.body.size) * self.relaxed,
            Block::List(_, items) => {
                let item = |item: &ListItem| self.column(&item.blocks, width - INDENT) + 2.0;
                items.iter().map(item).sum()
            }
            Block::Quote(None, inner) => self.column(inner, width),
            Block::Quote(Some(_), inner) => self.relaxed + 22.0 + self.column(inner, width),
            Block::Code(_, code) => self.code_height(code),
            Block::Table(_, _, rows) => (rows.len() + 1) as f32 * (self.body.line_height + 9.0) + 1.0,
            Block::Math(..) => self.relaxed * 2.0,
            Block::Embed(..) | Block::Part(_) => self.relaxed * 4.0,
            Block::Rule => 1.0,
            Block::Footnote(..) => 0.0,
        }
    }

    /// Tells how tall a row stands while the text is not long yet, so that one still being
    /// written is known when it becomes so. `beside` is the room above the box this lies over.
    pub fn told(&self, row: Option<usize>, beside: f32) -> Option<impl IntoElement + use<>> {
        let count = self.read.outline.rows.len();
        let row = row.filter(|_| (LONG / 2 + 1..=LONG).contains(&count))?;
        let page = self.page.clone();
        let tell = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            let (tall, width) = (bounds.size.height + px(beside), bounds.size.width);
            let known = page.read(cx).heights.get(row).copied().flatten();
            if known.is_none_or(|known| known.tall != tall) {
                let page = page.clone();
                window.defer(cx, move |_, cx| {
                    page.update(cx, |page, _| page.stands(row, tall, width))
                });
            }
        };
        Some(canvas(tell, |_, _, _, _| {}).absolute().inset_0())
    }

    /// The words of these rows as a selection copies them, for the ones that are not drawn.
    fn words(&mut self, rows: Range<usize>, cx: &mut App) -> String {
        let read = self.read.clone();
        let mut out = Vec::new();
        for row in rows {
            let Some(piece) = read.outline.rows.get(row) else { break };
            self.begin(row);
            match *piece {
                Piece::Yaml => out.extend(read.yaml.clone()),
                Piece::Block(at) => {
                    self.path = vec![at];
                    self.words_of(&read.blocks[at], &mut out, cx);
                }
                Piece::Item(at, item) => {
                    if let Block::List(_, items) = &read.blocks[at] {
                        self.path = vec![at, item];
                        self.words_in(&items[item].blocks, &mut out, cx);
                    }
                }
                Piece::Note(at) => {
                    self.path = vec![note_path(at), 0];
                    self.back = Some(at + 1);
                    let blocks = read.notes.get(&read.outline.notes[at]);
                    self.words_in(blocks.map_or(&[], Vec::as_slice), &mut out, cx);
                }
            }
            self.path.clear();
            self.pending.clear();
        }
        out.retain(|words| !words.trim().is_empty());
        out.join("\n")
    }

    fn words_in(&mut self, blocks: &[Block], out: &mut Vec<String>, cx: &mut App) {
        for (index, block) in blocks.iter().enumerate() {
            self.path.push(index);
            self.words_of(block, out, cx);
            self.path.pop();
        }
    }

    fn words_of(&mut self, block: &Block, out: &mut Vec<String>, cx: &mut App) {
        let (spec, ink) = (self.body, Hsla::default());
        match block {
            Block::Paragraph(text) if self.pictures(text).is_some() => {}
            Block::Heading(_, text) | Block::Paragraph(text) => out.push(self.sentence(text, spec, ink, cx).words()),
            Block::List(_, items) => {
                for (index, item) in items.iter().enumerate() {
                    self.path.push(index);
                    self.words_in(&item.blocks, out, cx);
                    self.path.pop();
                }
            }
            Block::Quote(head, inner) => {
                if let Some(head) = head {
                    let title = callout_title(head, cx);
                    out.push(self.sentence(&title, spec, ink, cx).words());
                }
                if head.as_ref().is_none_or(|head| self.is_open(head) != Some(false)) {
                    self.words_in(inner, out, cx);
                }
            }
            Block::Embed(note, heading) => {
                let id = self.path_id("embed");
                match self.embedded(&id, note, heading.as_deref(), cx) {
                    Ok((view, page)) => {
                        let mut inner = view.begin(page, self.t.clone(), cx);
                        out.push(inner.words(0..inner.read.outline.rows.len(), cx));
                    }
                    Err(link) => out.push(self.sentence(&link, spec, ink, cx).words()),
                }
            }
            Block::Code(_, code) => out.push(code.clone()),
            Block::Math(formula, written) if self.md.math || written.is_empty() => out.push(formula.clone()),
            Block::Math(_, written) => out.push(self.sentence(written, spec, ink, cx).words()),
            Block::Table(_, head, rows) => {
                for cell in head.iter().chain(rows.iter().flatten()) {
                    out.push(self.sentence(cell, spec, ink, cx).words());
                }
            }
            Block::Rule | Block::Part(_) | Block::Footnote(..) => {}
        }
    }
}
