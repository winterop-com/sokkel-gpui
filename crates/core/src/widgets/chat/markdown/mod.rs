//! A Markdown text shown as prose. It supports GitHub's markdown with callouts, links between notes, tags and mentions,
//! embeds, frontmatter and the app's own parts.

mod entities;
#[cfg(test)]
mod fuzz;
mod html;
mod inline;
mod outline;
mod page;
mod parse;
mod table;
mod tree;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Div, ElementId, Entity, Hsla, Pixels, Role, ScrollHandle, SharedString,
    TextAlign, Window, canvas, div, img, point, prelude::*, px,
};

use self::inline::{Reading, Run, RunLink};
use self::outline::{Goal, Outline, Piece, note_path, sentences};
use self::page::{Headings, Page};
use self::parse::{Block, Callout, CalloutHead, ColumnAlign, Lines, ListItem, Source, UniqueIds};
use self::table::Table;
use super::code::CodeLanguage;
use super::code_block::CodeBlock;
use super::formula::Formula;
use super::rich_text::{Aside, Face, PAD_WIDTH, Press, RichLink, RichText, Wash, small_line};
use crate::links::open_link;
use crate::mentions::MentionPerson;
use crate::{
    Icon, PaintExt, TextExt, TextRole, TextSpec, Tokens, Weight, col, focus, focus_outline, icons, probe, ring, row,
    scrollbar_across, tokens, word,
};

pub use self::parse::{frontmatter_properties, heading_id, markdown_section, split_frontmatter};

/// The size of the headings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MarkdownScale {
    /// A reply in a conversation: its largest heading has the size of a detail title.
    #[default]
    Message,
    /// A document of its own: its largest heading has the size of a page title.
    Document,
}

/// The look of code in a sentence.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MarkdownInlineCode {
    #[default]
    Chip,
    Plain,
    /// A lighter background, and no background in a table.
    Wash,
}

/// What happens with a YAML block at the top of the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MarkdownFrontmatter {
    #[default]
    Hide,
    /// Shows its YAML as code above the text.
    Show,
    /// Reads it as any other markdown.
    Markdown,
}

/// The purpose of an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkdownUrlUse {
    Link,
    Image,
}

/// A heading of a text: its level, the id for links to it, and its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkdownHeading {
    pub level: u8,
    pub id: String,
    pub text: String,
}

/// The headings of a markdown text, in order, for a table of contents.
pub fn markdown_headings(text: &str) -> Vec<MarkdownHeading> {
    let mut ids = UniqueIds::default();
    let read = parse::lined(text);
    let blocks = read.blocks.into_iter();
    blocks
        .filter_map(|block| match block {
            Block::Heading(level, text) => {
                let text = inline::plain(&text, &read.links);
                let id = ids.take(heading_id(&text));
                Some(MarkdownHeading { level, id, text })
            }
            _ => None,
        })
        .collect()
}

/// The notes that a markdown text shows in its place, each one time and in order. These come from each
/// `![[Note#Heading]]` that is alone on its lines. [`MarkdownView::embed`] is called for these notes, so the app can
/// read them first. An embed inside a sentence is a link, and one in code is text.
pub fn markdown_embeds(text: &str) -> Vec<MarkdownNote> {
    fn gather(blocks: &[Block], notes: &mut Vec<MarkdownNote>) {
        for block in blocks {
            match block {
                Block::Embed(note, heading) => {
                    let note = MarkdownNote::new(note, heading.as_deref());
                    if !notes.contains(&note) {
                        notes.push(note);
                    }
                }
                Block::List(_, items) => items.iter().for_each(|item| gather(&item.blocks, notes)),
                Block::Quote(_, blocks) | Block::Footnote(_, blocks) => gather(blocks, notes),
                _ => {}
            }
        }
    }
    let mut notes = Vec::new();
    gather(&parse::lined(text).blocks, &mut notes);
    notes
}

/// The note that a `[[Note#Heading]]` names, and the heading after its `#`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkdownNote {
    pub note: SharedString,
    pub heading: Option<SharedString>,
}

impl MarkdownNote {
    fn new(note: &str, heading: Option<&str>) -> Self {
        Self {
            note: note.to_owned().into(),
            heading: heading.map(|heading| heading.to_owned().into()),
        }
    }
}

type Told<T = SharedString, R = ()> = Rc<dyn Fn(&T, &mut Window, &mut App) -> R>;
type AboutNote = Rc<dyn Fn(&MarkdownNote) -> Option<SharedString>>;
type Exists = Rc<dyn Fn(&str) -> bool>;
type Resolve = Rc<dyn Fn(&str, MarkdownUrlUse) -> String>;
type Part = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// What the app allows and answers, which a note drawn inside this one shares.
#[derive(Clone, Default)]
struct Answers {
    exists: Option<Exists>,
    label: Option<AboutNote>,
    embed: Option<AboutNote>,
    open: Option<Told<MarkdownNote>>,
    tag: Option<Told>,
    mention: Option<Told>,
    link: Option<Told<SharedString, bool>>,
    resolve: Option<Resolve>,
    schemes: Option<Rc<[String]>>,
    back: Option<Rc<dyn Fn(usize) -> SharedString>>,
}

#[derive(IntoElement)]
pub struct MarkdownView {
    id: ElementId,
    text: SharedString,
    tree: Option<Rc<serde_json::Value>>,
    scale: MarkdownScale,
    inline_code: MarkdownInlineCode,
    frontmatter: MarkdownFrontmatter,
    streaming: bool,
    caret: bool,
    allow_html: bool,
    images: bool,
    math: bool,
    live: bool,
    heading_offset: u8,
    measure: bool,
    center: bool,
    inline: Option<(TextRole, &'static str)>,
    people: Rc<[MentionPerson]>,
    me: Option<SharedString>,
    parts: Rc<Vec<(SharedString, Part)>>,
    part_marker: SharedString,
    highlight: SharedString,
    line: Option<usize>,
    reveal: Option<SharedString>,
    scroll: Option<ScrollHandle>,
    answers: Answers,
    active: Option<(u8, Told)>,
    link_marks: bool,
    ending: Option<(SharedString, Option<SharedString>)>,
    ink: &'static str,
    /// What it keeps, where that is held by the page it is drawn in.
    page: Option<Entity<Page>>,
}

impl MarkdownView {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            tree: None,
            scale: MarkdownScale::Message,
            inline_code: MarkdownInlineCode::Chip,
            frontmatter: MarkdownFrontmatter::Hide,
            streaming: false,
            caret: false,
            allow_html: false,
            images: true,
            math: true,
            live: true,
            heading_offset: 0,
            measure: false,
            center: false,
            inline: None,
            people: Rc::from([]),
            me: None,
            parts: Rc::default(),
            part_marker: "part".into(),
            highlight: SharedString::default(),
            line: None,
            reveal: None,
            scroll: None,
            answers: Answers::default(),
            active: None,
            link_marks: false,
            ending: None,
            ink: "foreground",
            page: None,
        }
    }

    /// The ink of its words, by token: a model's thinking stands in the muted one.
    pub(crate) fn ink(mut self, ink: &'static str) -> Self {
        self.ink = ink;
        self
    }

    /// A small link icon before the words of every link to an address, as in a message.
    pub(crate) fn link_marks(mut self) -> Self {
        self.link_marks = true;
        self
    }

    /// Small muted words after its last ones, such as "(edited)", with what they say when pointed at.
    pub(crate) fn ending(mut self, words: impl Into<SharedString>, tooltip: Option<SharedString>) -> Self {
        self.ending = Some((words.into(), tooltip));
        self
    }

    /// Shows a tree that was read in another place, instead of the text. The tree is mdast, as sokkel-design's
    /// `markdown/README.md` describes it.
    pub fn tree(mut self, tree: Rc<serde_json::Value>) -> Self {
        self.tree = Some(tree);
        self
    }

    pub fn scale(mut self, scale: MarkdownScale) -> Self {
        self.scale = scale;
        self
    }

    pub fn inline_code(mut self, look: MarkdownInlineCode) -> Self {
        self.inline_code = look;
        self
    }

    pub fn frontmatter(mut self, frontmatter: MarkdownFrontmatter) -> Self {
        self.frontmatter = frontmatter;
        self
    }

    /// The text is not complete yet. `caret` shows a block after its last words.
    pub fn streaming(mut self, streaming: bool, caret: bool) -> Self {
        self.streaming = streaming;
        self.caret = caret;
        self
    }

    /// Shows raw HTML in the looks of markdown, without scripts and styles. Without this, the HTML shows as typed.
    pub fn allow_html(mut self) -> Self {
        self.allow_html = true;
        self
    }

    /// Whether images are fetched. If not, each image is its alt text and address.
    pub fn images(mut self, images: bool) -> Self {
        self.images = images;
        self
    }

    pub fn math(mut self, math: bool) -> Self {
        self.math = math;
        self
    }

    /// Whether the user can follow links. If not, each link is only its words.
    pub fn live(mut self, live: bool) -> Self {
        self.live = live;
        self
    }

    /// Lowers every heading by this number of levels, to level 6 at most.
    pub fn heading_offset(mut self, levels: u8) -> Self {
        self.heading_offset = levels;
        self
    }

    /// Limits the prose to the reading measure. Tables and code keep the width of the pane.
    pub fn measure(mut self) -> Self {
        self.measure = true;
        self
    }

    /// Limits all content to the reading measure, in the center of the pane.
    pub fn measure_center(mut self) -> Self {
        self.measure = true;
        self.center = true;
        self
    }

    /// Shows the full text as one run of words, for a row or a title. The text has the given role, and a color by its
    /// token.
    pub fn inline(mut self, role: TextRole, ink: &'static str) -> Self {
        self.inline = Some((role, ink));
        self
    }

    /// The people that an `@handle` can name, and which of them is the user.
    pub fn mentions(mut self, people: impl Into<Rc<[MentionPerson]>>, me: Option<SharedString>) -> Self {
        self.people = people.into();
        self.me = me;
        self
    }

    /// The app's own part, at the place where the text has `<!-- part:ID -->`.
    pub fn part<E: IntoElement>(
        mut self,
        id: impl Into<SharedString>,
        part: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        let part: Part = Rc::new(move |window, cx| part(window, cx).into_any_element());
        Rc::make_mut(&mut self.parts).push((id.into(), part));
        self
    }

    /// The word at the start of the marker of a part, in place of `part`.
    pub fn part_marker(mut self, word: impl Into<SharedString>) -> Self {
        self.part_marker = word.into();
        self
    }

    /// Marks these words everywhere in the text.
    pub fn highlight(mut self, words: impl Into<SharedString>) -> Self {
        self.highlight = words.into();
        self
    }

    /// Opens the text at a line of its source. The block from that line scrolls into view, gets the focus and has a
    /// mark for two seconds.
    pub fn line(mut self, line: Option<usize>) -> Self {
        self.line = line;
        self
    }

    /// Scrolls the heading with this id or these words into view, one time for each change of the value.
    pub fn reveal(mut self, heading: Option<SharedString>) -> Self {
        self.reveal = heading;
        self
    }

    /// The scroll position of the area that contains the view. `line`, `reveal`, a link to a heading and the links of a
    /// footnote move it.
    ///
    /// An area with the library's scrollbar gives its position to a long text automatically. A long text needs the
    /// position to draw only the visible part. It also keeps that part in its place while the heights above it change.
    /// If the area is the app's own, always set the position here.
    pub fn scrolls(mut self, handle: &ScrollHandle) -> Self {
        self.scroll = Some(handle.clone());
        self
    }

    /// Called with the id of the heading that the user reads, from the headings down to `level`. It is called at the
    /// start and each time the heading changes while the area scrolls. The heading is the last one that came within 96
    /// pixels of the top of the area, or else the first one. Use it for the entry that a [`crate::TableOfContents`]
    /// marks as `active`.
    pub fn on_active_heading(
        mut self,
        level: u8,
        active: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.active = Some((level, Rc::new(active)));
        self
    }

    /// Reads `[[links]]` between notes. `exists` tells whether a note exists. A link to a note that does not exist is
    /// faint.
    pub fn links(mut self, exists: impl Fn(&str) -> bool + 'static) -> Self {
        self.answers.exists = Some(Rc::new(exists));
        self
    }

    /// The words of a `[[link]]` that has no words of its own, from its note and heading.
    pub fn link_label(mut self, label: impl Fn(&MarkdownNote) -> Option<SharedString> + 'static) -> Self {
        self.answers.label = Some(Rc::new(label));
        self
    }

    /// The text of the note that `![[Note]]` shows in its place.
    pub fn embed(mut self, embed: impl Fn(&MarkdownNote) -> Option<SharedString> + 'static) -> Self {
        self.answers.embed = Some(Rc::new(embed));
        self
    }

    /// Called with the note and heading when the user presses a `[[link]]`.
    pub fn on_open(mut self, open: impl Fn(&MarkdownNote, &mut Window, &mut App) + 'static) -> Self {
        self.answers.open = Some(Rc::new(open));
        self
    }

    /// Makes each `#tag` a chip that the user can press.
    pub fn on_tag(mut self, tag: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.answers.tag = Some(Rc::new(tag));
        self
    }

    /// Makes each mention a button. Called with the person's id.
    pub fn on_mention(mut self, mention: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.answers.mention = Some(Rc::new(mention));
        self
    }

    /// Called when the user presses a link. It returns whether the app followed the link. If it returns false, a link
    /// that starts with `#` goes to its heading in the text, and any other link goes to [`open_link`].
    ///
    /// Without this and without [`crate::set_link_opener`], a link is live only when the system opens its address: an
    /// `http`, `https`, `mailto` or `tel` one.
    pub fn on_link(mut self, link: impl Fn(&SharedString, &mut Window, &mut App) -> bool + 'static) -> Self {
        self.answers.link = Some(Rc::new(link));
        self
    }

    /// The address of a link or an image, for a relative address in the text. A link that stays relative is live only
    /// if the app follows links itself.
    pub fn resolve_url(mut self, resolve: impl Fn(&str, MarkdownUrlUse) -> String + 'static) -> Self {
        self.answers.resolve = Some(Rc::new(resolve));
        self
    }

    /// The name of the link back from a footnote, from the number of the note. Use it for an app in another language,
    /// because the library has no message for it. The default is "Back to reference 1".
    pub fn back_name(mut self, name: impl Fn(usize) -> SharedString + 'static) -> Self {
        self.answers.back = Some(Rc::new(name));
        self
    }

    /// The only schemes that a link can have.
    pub fn link_schemes(mut self, schemes: &[&str]) -> Self {
        self.answers.schemes = Some(schemes.iter().map(|s| (*s).to_owned()).collect());
        self
    }
}

/// How a text is read, which reads it again when it changes.
#[derive(Clone, Debug, Default, PartialEq)]
struct Ways {
    part: Option<SharedString>,
    html: bool,
    frontmatter: MarkdownFrontmatter,
    notes: bool,
    tags: bool,
    math: bool,
    people: Rc<[MentionPerson]>,
}

/// A read text, kept until the text or the way it is read changes.
#[derive(Default)]
struct Kept {
    text: SharedString,
    tree: Option<Rc<serde_json::Value>>,
    ways: Option<Ways>,
    read: Rc<Read>,
}

impl Kept {
    fn same_tree(&self, other: &Option<Rc<serde_json::Value>>) -> bool {
        match (&self.tree, other) {
            (Some(one), Some(other)) => Rc::ptr_eq(one, other) || one == other,
            (one, other) => one.is_none() && other.is_none(),
        }
    }
}

/// A text's blocks and what its sentences share.
#[derive(Default)]
struct Read {
    ways: Ways,
    blocks: Vec<Block>,
    spans: Vec<Lines>,
    yaml: Option<String>,
    links: HashMap<String, String>,
    /// The footnotes by label, the last paragraph of each ending in its link back.
    notes: HashMap<String, Vec<Block>>,
    /// The sentences drawn so far as they are read, before the app is asked about their links.
    runs: RefCell<HashMap<String, Rc<Vec<Run>>>>,
    outline: Outline,
}

impl Read {
    fn runs(&self, text: &str) -> Rc<Vec<Run>> {
        if let Some(read) = self.runs.borrow().get(text) {
            return read.clone();
        }
        let reading = Reading {
            notes: self.ways.notes,
            tags: self.ways.tags,
            people: &self.ways.people,
            math: self.ways.math,
            links: Some(&self.links),
            within: 0,
        };
        let read = Rc::new(inline::read(&text.replace(parse::BREAK, "\n"), reading));
        self.runs.borrow_mut().insert(text.to_owned(), read.clone());
        read
    }

    /// The words of a sentence without its marks, parts and references.
    fn plain(&self, text: &str) -> String {
        inline::plain(&parse::take_parts(text).0, &self.links).replace([parse::BREAK, '\n'], " ")
    }
}

/// How long the block a `line` opens stays marked.
const REACHED: Duration = Duration::from_secs(2);

impl RenderOnce for MarkdownView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let page = self.page.clone();
        let page =
            page.unwrap_or_else(|| window.use_keyed_state((self.id.clone(), "page"), cx, |_, _| Page::default()));
        let mut draw = self.begin(page, t.clone(), cx);
        if let Some((role, ink)) = draw.md.inline {
            let ink = t.color(ink);
            return draw
                .sentence(&flat(&draw.read.clone().blocks), t.role(role), ink, cx)
                .role(Role::Label)
                .into_any_element();
        }
        let active = draw.tells_active(cx);
        if draw.is_long() {
            let text = draw.in_view(window, cx);
            return match active {
                Some(active) => col().min_w_0().w_full().child(text).child(active).into_any_element(),
                None => text.into_any_element(),
            };
        }
        let measure = draw.md.measure.then(|| draw.measure(window)).flatten();
        let mut out = col().min_w_0().w_full();
        if draw.read.outline.rows.first() == Some(&Piece::Yaml) {
            out = out.children(draw.row(0, measure, window, cx));
        }
        for at in 0..draw.read.blocks.len() {
            out = out.children(draw.outermost(at, None, measure, window, cx));
        }
        for at in 0..draw.read.outline.notes.len() {
            out = out.child(draw.note(at, window, cx));
        }
        out.children(active).into_any_element()
    }
}

impl MarkdownView {
    /// Reads the text where it changed, and what the app asks of it in this frame.
    fn begin(self, page: Entity<Page>, t: Rc<Tokens>, cx: &mut App) -> Draw {
        let ways = self.ways();
        let (read, seek, fresh_line) = page.update(cx, |page, cx| {
            // a text still being written goes on from what it was
            let kept = &page.kept;
            let other = !self.text.starts_with(kept.text.as_ref()) || !kept.same_tree(&self.tree);
            if kept.ways.as_ref() != Some(&ways) || kept.text != self.text || other {
                page.read(self.read(ways.clone()));
                page.kept.text = self.text.clone();
                page.kept.tree = self.tree.clone();
                page.kept.ways = Some(ways);
            }
            if other {
                page.folds.clear();
            }
            let read = page.kept.read.clone();
            let opened = self.line.map(|line| (line, self.text.clone()));
            let target = self
                .line
                .and_then(|line| parse::block_at(&read.blocks, &read.spans, line));
            let fresh_line = target.is_some() && page.line != opened;
            if let Some(target) = target.clone().filter(|_| fresh_line) {
                page.line = opened;
                page.go(Goal::Line(target));
                page.marked += 1;
                cx.spawn(async move |page, cx| {
                    cx.background_executor().timer(REACHED).await;
                    let _ = page.update(cx, |page, cx| {
                        page.marked -= 1;
                        cx.notify();
                    });
                })
                .detach();
            }
            if page.revealed != self.reveal {
                let found = self.reveal.as_ref().map(|name| read.outline.named(name));
                if found.as_ref().is_none_or(Option::is_some) {
                    page.revealed = self.reveal.clone();
                }
                if let Some(goal) = found.flatten() {
                    page.go(goal);
                }
            }
            (read, (page.seek(), target), fresh_line)
        });
        let body = t.role(TextRole::Body);
        let (goal, target) = seek;
        Draw {
            follows: self.answers.link.is_some() || crate::links::has_opener(cx),
            relaxed: (body.size * 1.625).round(),
            body,
            marked: page.read(cx).marked > 0,
            folds: page.read(cx).folds.clone(),
            page,
            headings: self.active.is_some().then(Rc::default),
            goal,
            row: 0,
            count: 0,
            only: None,
            path: Vec::new(),
            target,
            fresh_line,
            read,
            back: None,
            referred: HashSet::new(),
            cell: false,
            pending: Vec::new(),
            caret: false,
            arriving: false,
            ending: None,
            t,
            md: self,
        }
    }
}

impl MarkdownView {
    fn ways(&self) -> Ways {
        Ways {
            part: (!self.parts.is_empty()).then(|| self.part_marker.clone()),
            html: self.allow_html,
            frontmatter: self.frontmatter,
            notes: self.answers.exists.is_some() || !self.live,
            tags: self.answers.tag.is_some() && self.live,
            math: self.math,
            people: if self.live { self.people.clone() } else { Rc::from([]) },
        }
    }

    fn read(&self, ways: Ways) -> Read {
        let mut read = Read::default();
        if let Some(tree) = &self.tree {
            let reading = tree::TreeReading {
                notes: self.answers.exists.is_some() && self.live,
                parts: ways.part.is_some(),
                html: ways.html,
            };
            let tree = tree::read(tree, reading);
            (read.blocks, read.spans, read.yaml) = (tree.blocks, tree.lines, tree.yaml);
        } else {
            let source = Source {
                parts: ways.part.as_deref(),
                html: ways.html,
                frontmatter: ways.frontmatter == MarkdownFrontmatter::Markdown,
                math: ways.math,
            };
            let text = parse::read(&self.text, source);
            (read.blocks, read.spans, read.links) = (text.blocks, text.lines, text.links);
            read.yaml = split_frontmatter(&self.text).0.map(str::to_owned);
        }
        for block in &read.blocks {
            let Block::Footnote(label, inner) = block else { continue };
            read.notes.entry(label.to_lowercase()).or_insert_with(|| {
                let mut inner = inner.clone();
                match inner.last_mut() {
                    Some(Block::Paragraph(text)) => text.push(BACK),
                    _ => inner.push(Block::Paragraph(BACK.to_string())),
                }
                inner
            });
        }
        read.ways = ways;
        let yaml = self.frontmatter == MarkdownFrontmatter::Show && read.yaml.is_some();
        read.outline = Outline::of(&read, yaml);
        read
    }
}

/// The text of blocks as one line, each block's text parted from the next by a space.
fn flat(read: &[Block]) -> String {
    let mut out: Vec<String> = Vec::new();
    for block in read {
        match block {
            Block::Heading(_, text) | Block::Paragraph(text) => out.push(text.clone()),
            Block::List(_, items) => out.extend(items.iter().map(|item| flat(&item.blocks))),
            Block::Quote(_, inner) => out.push(flat(inner)),
            Block::Embed(note, _) => out.push(note.clone()),
            Block::Code(_, code) | Block::Math(code, _) => out.push(format!("`{}`", code.replace('`', ""))),
            Block::Rule | Block::Footnote(..) | Block::Part(_) => {}
            Block::Table(_, head, rows) => out.extend(head.iter().chain(rows.iter().flatten()).cloned()),
        }
    }
    out.retain(|s| !s.is_empty());
    out.join(" ")
}

/// The room above and below a block.
type Room = (f32, f32);

const PARAGRAPH: Room = (8.0, 8.0);
const SET_OFF: Room = (12.0, 12.0);
const RULE: Room = (16.0, 16.0);
/// Where a note's link back goes in its last paragraph, a character no text writes.
const BACK: char = '\u{e000}';
/// The room between a list's items, and between the notes.
const ITEMS: f32 = 2.0;
/// A list's items stand this far in, their markers in the room before.
const INDENT: f32 = 20.0;

/// Small words after a text's last, as wide as this at their size.
struct Ending {
    words: SharedString,
    tooltip: Option<SharedString>,
    size: f32,
    width: f32,
}

impl Ending {
    /// The room before the words.
    const GAP: f32 = 4.0;
}

struct Draw {
    md: MarkdownView,
    /// Whether the app follows links itself, so that an address the system does not open is live.
    follows: bool,
    t: Rc<Tokens>,
    body: TextSpec,
    relaxed: f32,
    page: Entity<Page>,
    headings: Option<Rc<Headings>>,
    /// The place to bring into view.
    goal: Option<Goal>,
    marked: bool,
    folds: HashMap<Vec<usize>, bool>,
    /// The row being drawn, and the sentences and code blocks in it so far, for their ids: they are
    /// the same whichever other rows are drawn.
    row: usize,
    count: usize,
    /// The one item of the list drawn next that is drawn.
    only: Option<usize>,
    /// The indexes down to the block being drawn, and those of the one `line` opens.
    path: Vec<usize>,
    target: Option<Vec<usize>>,
    fresh_line: bool,
    read: Rc<Read>,
    /// The footnote whose link back is due.
    back: Option<usize>,
    /// The footnotes whose first reference was drawn.
    referred: HashSet<usize>,
    /// Inside a table's cell.
    cell: bool,
    /// Parts named inside sentences, drawn under the block they stand in.
    pending: Vec<String>,
    /// The sentence being drawn is the text's last words, still coming.
    caret: bool,
    /// The block being drawn is the last of a text still being written.
    arriving: bool,
    /// What the sentence drawn next ends with.
    ending: Option<Ending>,
}

impl Draw {
    fn id(&mut self, kind: &'static str) -> ElementId {
        self.count += 1;
        let place = format!("{}-{}", self.row, self.count);
        (ElementId::from((self.md.id.clone(), kind)), place).into()
    }

    /// An id for a thing there is one of in the block being drawn.
    fn path_id(&self, kind: &'static str) -> ElementId {
        let path: Vec<String> = self.path.iter().map(usize::to_string).collect();
        (ElementId::from((self.md.id.clone(), kind)), path.join("-")).into()
    }

    fn begin(&mut self, row: usize) {
        (self.row, self.count) = (row, 0);
    }

    fn level(&self, level: u8) -> u8 {
        level.saturating_add(self.md.heading_offset).min(6)
    }

    /// A heading's text and the room around it. An h5 or h6 is the body's text.
    fn heading(&self, level: u8) -> (TextSpec, Room) {
        let t = &self.t;
        let role = |role| t.role(role);
        match (self.md.scale, level) {
            (_, 5..) => (
                TextSpec {
                    line_height: self.relaxed,
                    ..self.body
                },
                (0.0, 0.0),
            ),
            (_, 4) => (role(TextRole::Head), (12.0, 4.0)),
            (MarkdownScale::Message, 3) => (role(TextRole::SectionTitle), (12.0, 6.0)),
            (MarkdownScale::Message, 2) => (
                TextSpec {
                    weight: t.weight(Weight::Semibold),
                    ..role(TextRole::SectionTitle)
                },
                (16.0, 8.0),
            ),
            (MarkdownScale::Message, _) => (role(TextRole::DetailTitle), (20.0, 8.0)),
            (MarkdownScale::Document, 3) => (role(TextRole::SectionTitle), (16.0, 6.0)),
            (MarkdownScale::Document, 2) => (role(TextRole::DetailTitle), (20.0, 8.0)),
            (MarkdownScale::Document, _) => (role(TextRole::PageTitle), (24.0, 12.0)),
        }
    }

    fn room(&self, block: &Block, paragraph: Room) -> Room {
        match block {
            Block::Heading(level, _) => self.heading(self.level(*level)).1,
            Block::Paragraph(_) | Block::List(..) => paragraph,
            Block::Quote(None, _) => PARAGRAPH,
            Block::Rule => RULE,
            Block::Footnote(..) => (0.0, 0.0),
            _ => SET_OFF,
        }
    }

    fn part(&self, id: &str) -> Option<Part> {
        self.md
            .parts
            .iter()
            .find(|(key, _)| key == id)
            .map(|(_, part)| part.clone())
    }

    /// Whether a block is drawn where it stands.
    fn is_drawn(&self, block: &Block) -> bool {
        match block {
            Block::Footnote(..) => false,
            Block::Part(id) => self.part(id).is_some(),
            _ => true,
        }
    }

    /// Blocks one under another, the larger of their rooms between two of them.
    fn blocks(
        &mut self,
        read: &[Block],
        ink: Hsla,
        paragraph: Room,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let last = read.iter().rposition(|b| !matches!(b, Block::Footnote(..)));
        let mut out = Vec::new();
        let mut below: Option<f32> = None;
        let caret = self.caret;
        for (index, block) in read.iter().enumerate() {
            if !self.is_drawn(block) {
                continue;
            }
            let (above, after) = self.room(block, paragraph);
            let gap = below.map_or(0.0, |below| below.max(above));
            self.path.push(index);
            self.caret = Some(index) == last && caret;
            let drawn = self.block(block, ink, window, cx);
            let drawn = self.targeted(block, drawn, window, cx);
            self.path.pop();
            out.push(div().min_w_0().pt(px(gap)).child(drawn).into_any_element());
            below = Some(after);
            self.parts_under(&mut below, &mut out, window, cx);
        }
        self.caret = caret;
        out
    }

    /// The parts named in the sentences just drawn.
    fn parts_under(&mut self, below: &mut Option<f32>, out: &mut Vec<AnyElement>, window: &mut Window, cx: &mut App) {
        for id in std::mem::take(&mut self.pending) {
            if let Some(part) = self.part(&id) {
                let gap = below.unwrap_or(0.0).max(SET_OFF.0);
                out.push(div().pt(px(gap)).child(part(window, cx)).into_any_element());
                *below = Some(SET_OFF.1);
            }
        }
    }

    /// The room above one of the text's own blocks.
    fn gap(&self, index: usize) -> f32 {
        let blocks = &self.read.blocks;
        let before = blocks[..index].iter().rev().find(|block| self.is_drawn(block));
        before.map_or(0.0, |before| {
            let mut below = self.room(before, PARAGRAPH).1;
            let named = |text: &str| parse::take_parts(text).1.iter().any(|id| self.part(id).is_some());
            if !self.md.parts.is_empty() && sentences(before).into_iter().any(named) {
                below = SET_OFF.1;
            }
            below.max(self.room(&blocks[index], PARAGRAPH).0)
        })
    }

    /// The room above an item of one of the text's own lists.
    fn item_gap(&self, index: usize, item: usize) -> f32 {
        if item == 0 { self.gap(index) } else { ITEMS }
    }

    /// One of the text's own blocks with what stands under it, or `item` alone of a list.
    fn outermost(
        &mut self,
        index: usize,
        item: Option<usize>,
        measure: Option<f32>,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let read = self.read.clone();
        let block = &read.blocks[index];
        if !self.is_drawn(block) {
            return Vec::new();
        }
        self.path = vec![index];
        let row = read.outline.row(&self.path);
        self.begin(row.unwrap_or(0));
        let ends = match (block, item) {
            (Block::List(_, items), Some(item)) => item + 1 == items.len(),
            _ => true,
        };
        let last = read.blocks.iter().rposition(|b| !matches!(b, Block::Footnote(..)));
        let last = Some(index) == last && ends;
        self.caret = self.md.streaming && self.md.caret && last;
        self.arriving = self.md.streaming && last;
        let ink = self.t.color(self.md.ink);
        let ending = self.md.ending.clone().filter(|_| last);
        let (inside, under) = match block {
            Block::Paragraph(_) => (ending, None),
            _ => (None, ending),
        };
        self.ending = inside.map(|(words, tooltip)| {
            let size = self.t.role(TextRole::Xs).size;
            let width = small_line(&words, size, ink, &self.t, window).width.into();
            Ending {
                words,
                tooltip,
                size,
                width,
            }
        });
        self.only = item;
        let mut drawn = self.block(block, ink, window, cx);
        self.ending = None;
        if item.is_none_or(|item| item == 0) {
            drawn = self.targeted(block, drawn, window, cx);
        }
        let gap = self.item_gap(index, item.unwrap_or(0));
        let told = self.told(row.filter(|_| !read.outline.is_split(index)), 0.0);
        let mut out = vec![self.slot(block, drawn, gap, measure, told)];
        // what its block had no place for stands under it
        if let Some((words, _)) = under {
            let words = div()
                .pl(px(Ending::GAP))
                .text_role(&self.t, TextRole::Xs)
                .text_color(self.t.color("muted-foreground"))
                .child(words);
            out.push(words.into_any_element());
        }
        let mut below = Some(self.room(block, PARAGRAPH).1);
        self.parts_under(&mut below, &mut out, window, cx);
        self.path.clear();
        out
    }

    /// What stands in a row of a long text.
    fn row(&mut self, row: usize, measure: Option<f32>, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
        let read = self.read.clone();
        match read.outline.rows[row] {
            Piece::Yaml => {
                self.begin(row);
                let gap = if read.blocks.is_empty() { 0.0 } else { SET_OFF.1 };
                let yaml = self.code("yaml", read.yaml.as_deref().unwrap_or_default(), true, cx);
                vec![div().pb(px(gap)).child(yaml).into_any_element()]
            }
            Piece::Block(index) => self.outermost(index, None, measure, window, cx),
            Piece::Item(index, item) => self.outermost(index, Some(item), measure, window, cx),
            Piece::Note(note) => vec![self.note(note, window, cx)],
        }
    }

    /// The block `line` opens in its mark.
    fn targeted(&mut self, block: &Block, drawn: AnyElement, window: &mut Window, cx: &mut App) -> AnyElement {
        if self.target.as_ref() != Some(&self.path) {
            return drawn;
        }
        let words = self.read.plain(&flat(std::slice::from_ref(block)));
        self.reached(drawn, words, window, cx)
    }

    /// Brings `goal` into view where it is what is sought: laid over its box.
    fn spot(&self, goal: &Goal) -> Option<impl IntoElement + use<>> {
        if self.goal.as_ref() != Some(goal) {
            return None;
        }
        let arrive = self.arrive(matches!(goal, Goal::Line(_)));
        Some(canvas(arrive, |_, _, _, _| {}).absolute().inset_0())
    }

    /// Scrolls to a box in this frame, and looks again in the next whether it stands there.
    fn arrive(&self, middle: bool) -> impl Fn(Bounds<Pixels>, &mut Window, &mut App) + use<> {
        let (page, scroll) = (self.page.clone(), self.md.scroll.clone());
        move |bounds, window, cx| {
            let moved = scroll.as_ref().is_some_and(|scroll| {
                let room = match middle {
                    true => ((scroll.bounds().size.height - bounds.size.height) / 2.0).max(px(0.0)),
                    false => px(16.0),
                };
                scroll_to(scroll, bounds, room)
            });
            let page = page.clone();
            window.defer(cx, move |_, cx| {
                page.update(cx, |page, cx| match moved {
                    true => cx.notify(),
                    false => page.arrived(),
                })
            });
        }
    }

    /// A block in its place in the column, `gap` under the one before.
    fn slot(
        &self,
        block: &Block,
        drawn: AnyElement,
        gap: f32,
        measure: Option<f32>,
        told: Option<impl IntoElement>,
    ) -> AnyElement {
        let prose = !matches!(
            block,
            Block::Code(..) | Block::Table(..) | Block::Math(..) | Block::Part(_)
        );
        let center = self.md.center;
        let mut slot = div().relative().min_w_0().pt(px(gap)).children(told).child(drawn);
        if let Some(measure) = measure.filter(|_| prose || center) {
            slot = slot.w_full().max_w(px(measure)).when(center, |el| el.mx_auto());
        }
        slot.into_any_element()
    }

    /// The reading measure: its `ch` are the width of a `0` at the body's size.
    fn measure(&self, window: &Window) -> Option<f32> {
        let word = self.t.word("reading-measure")?;
        let (count, unit) = word.split_at(word.find(|c: char| !(c.is_ascii_digit() || c == '.'))?);
        let count: f32 = count.parse().ok()?;
        match unit {
            "ch" => {
                let mut zero = RichText::new("measure", self.body);
                zero.push("0", &Face::new(self.t.sans(400.0), gpui::black()));
                Some(count * zero.widths(window).1)
            }
            "px" => Some(count),
            _ => None,
        }
    }

    /// The block `line` opens: marked for a while, focused and brought to the middle once.
    fn reached(&mut self, block: AnyElement, words: String, window: &mut Window, cx: &mut App) -> AnyElement {
        let t = &self.t;
        let focus = focus((self.md.id.clone(), "line"), window, cx);
        if self.fresh_line {
            window.focus(&focus.handle, cx);
        }
        div()
            .id((self.md.id.clone(), "reached"))
            .relative()
            .track_focus(&focus.handle)
            .role(Role::Paragraph)
            .aria_label(words)
            .rounded(t.radius("sm"))
            .when(self.marked, |el| el.bg(t.color_at("warning", 0.10)))
            .children(self.spot(&Goal::Line(self.path.clone())))
            .child(block)
            .into_any_element()
    }

    /// One block. Blocks hold blocks, and every frame on the way down is kept while the deepest is
    /// built, so what builds an element stands in a function of its own.
    fn block(&mut self, block: &Block, ink: Hsla, window: &mut Window, cx: &mut App) -> AnyElement {
        let body = TextSpec {
            line_height: self.relaxed,
            ..self.body
        };
        match block {
            Block::Heading(level, text) => self.heading_block(*level, text, ink, cx),
            Block::Paragraph(text) => self.paragraph(text, body, ink, window, cx),
            Block::List(start, items) => self.list(*start, items, ink, window, cx),
            Block::Quote(None, inner) => {
                let held = self.blocks(inner, self.t.color("muted-foreground"), PARAGRAPH, window, cx);
                quote(held, &self.t)
            }
            Block::Quote(Some(head), inner) => self.callout(head, inner, window, cx),
            Block::Embed(note, heading) => self.embed(note, heading.as_deref(), ink, cx),
            Block::Code(language, code) => self.code(language, code, true, cx).into_any_element(),
            Block::Math(formula, written) if self.md.math => {
                let closed = written.len() > 2 && (written.ends_with("$$") || written.ends_with("\\]"));
                self.formula(formula, self.arriving && !closed, ink, cx)
            }
            Block::Math(formula, written) if written.is_empty() => {
                self.code("math", formula, true, cx).into_any_element()
            }
            Block::Math(_, written) => self.sentence(written, body, ink, cx).into_any_element(),
            Block::Rule => rule(&self.t),
            Block::Table(aligns, head, rows) => self.table(aligns, head, rows, ink, window, cx),
            Block::Part(id) => match self.part(id) {
                Some(part) => part(window, cx),
                None => div().into_any_element(),
            },
            Block::Footnote(..) => div().into_any_element(),
        }
    }

    fn heading_block(&mut self, level: u8, text: &str, ink: Hsla, cx: &mut App) -> AnyElement {
        let level = self.level(level);
        let spec = self.heading(level).0;
        let heading = self.sentence(text, spec, ink, cx).heading(level);
        let id = self.read.outline.heading(&self.path).unwrap_or_default().to_owned();
        div()
            .relative()
            .children(self.stands(&id))
            .children(self.spot(&Goal::Heading(id)))
            .child(heading)
            .into_any_element()
    }

    fn paragraph(&mut self, text: &str, body: TextSpec, ink: Hsla, window: &mut Window, cx: &mut App) -> AnyElement {
        if let Some(runs) = self.pictures(text) {
            return row()
                .flex_wrap()
                .items_end()
                .gap(px(4.0))
                .children(runs.iter().filter_map(|run| self.picture(run, window, cx)))
                .into_any_element();
        }
        self.sentence(text, body, ink, cx).into_any_element()
    }

    /// The runs of a paragraph that is images alone, which are drawn.
    fn pictures(&self, text: &str) -> Option<Vec<Run>> {
        if !self.md.images {
            return None;
        }
        let runs = self.runs(text);
        let picture = |r: &Run| matches!(&r.link, Some(RunLink::Image { address, .. }) if !address.is_empty());
        let alone = runs.iter().any(picture) && runs.iter().all(|r| picture(r) || r.text.trim().is_empty());
        alone.then_some(runs)
    }

    /// An image that stands alone, at the size its text gives, a press where it is a link's words.
    fn picture(&mut self, run: &Run, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let Some(RunLink::Image { address, to, size }) = &run.link else {
            return None;
        };
        let id = self.id("image");
        let picture = img(address.clone())
            .max_w_full()
            .when_some(*size, |el, (width, height)| {
                let el = el.w(px(width as f32));
                el.when_some(height, |el, height| el.h(px(height as f32)))
            });
        let words = run.text.clone();
        let Some(RunLink::Url(url)) = to.as_deref() else {
            return Some(picture.id(id).role(Role::Image).aria_label(words).into_any_element());
        };
        let follow = self.follow(url.clone());
        let focus = focus(id.clone(), window, cx);
        let ring = focus
            .visible
            .then(|| ring(focus_outline(&self.t), self.t.radius("sm"), px(0.0)));
        let link = div()
            .id(id)
            .relative()
            .max_w_full()
            .cursor_pointer()
            .track_focus(&focus.handle.clone().tab_stop(true))
            .role(Role::Link)
            .aria_label(if words.trim().is_empty() { url.clone() } else { words })
            .on_click(move |event, window, cx| follow(event, window, cx))
            .child(picture)
            .children(ring);
        Some(link.into_any_element())
    }

    /// What a press on an address does: what the app says, else in this text or by the opener.
    fn follow(&self, url: String) -> Press {
        let own = self.md.answers.link.clone();
        let goes = url.strip_prefix('#').map(|id| self.goes(Goal::Heading(id.to_owned())));
        let url = SharedString::from(url);
        Rc::new(move |event, window, cx| {
            if own.as_ref().is_some_and(|own| own(&url, window, cx)) {
                return;
            }
            match &goes {
                Some(goes) => goes(event, window, cx),
                None => open_link(&url, window, cx),
            }
        })
    }

    /// A press that brings a place in the text into view.
    fn goes(&self, goal: Goal) -> Press {
        let page = self.page.clone();
        let there = self.md.scroll.is_some() && self.read.outline.row_of(&goal).is_some();
        Rc::new(move |_, _, cx| {
            if there {
                page.update(cx, |page, cx| {
                    page.go(goal.clone());
                    cx.notify();
                });
            }
        })
    }

    /// Where the thing with this id in the row being drawn is scrolled to.
    fn scroll(&self, id: &ElementId, cx: &mut App) -> ScrollHandle {
        self.page.update(cx, |page, _| page.scroll(self.row, id))
    }

    /// A formula on lines of its own, selected as its source and moved sideways where it is wider
    /// than the pane; its source in the ink of a failure when it is not LaTeX, and in the text's
    /// while it still arrives.
    fn formula(&mut self, source: &str, arriving: bool, ink: Hsla, cx: &mut App) -> AnyElement {
        let id = self.id("formula");
        let read = (!arriving).then(|| Formula::read(source, true, self.body.size, cx));
        let Some(formula) = read.flatten() else {
            let ink = if arriving {
                ink
            } else {
                self.t.color("status-failed-ink")
            };
            let mut words = RichText::new(id, self.body);
            words = words.caret(self.caret);
            words.push(source, &Face::new(self.t.mono_within(400.0, self.body.size), ink));
            return div().py(px(4.0)).child(words).into_any_element();
        };
        let width = formula.width();
        let plain = self.t.sans(400.0);
        let drawn = RichText::new((id.clone(), "source"), self.body).role(Role::Math);
        let drawn = drawn.display(formula, source.to_owned(), &plain, ink);
        let scroll = self.scroll(&id, cx);
        div()
            .id(id)
            .track_scroll(&scroll)
            .flex()
            .py(px(4.0))
            .overflow_x_scroll()
            .child(div().flex_none().mx_auto().w(px(width)).child(drawn))
            .into_any_element()
    }

    fn code(&mut self, language: &str, code: &str, copy: bool, cx: &mut App) -> CodeBlock {
        let id = self.id("code");
        let scroll = self.scroll(&id, cx);
        CodeBlock::new(id, code.to_owned())
            .scrolls(scroll)
            .language(CodeLanguage::named(language).unwrap_or_default())
            .lines(self.relaxed)
            .copy(copy)
            .caret(self.caret)
    }

    fn table(
        &mut self,
        aligns: &[ColumnAlign],
        head: &[String],
        rows: &[Vec<String>],
        ink: Hsla,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let t = self.t.clone();
        let with_head = head.iter().any(|cell| !cell.is_empty());
        let head_spec = TextSpec {
            weight: t.weight(Weight::Medium),
            ..t.role(TextRole::ColumnHead)
        };
        let caret = std::mem::take(&mut self.caret);
        self.cell = true;
        let last = rows.len();
        let cells = with_head
            .then_some(head)
            .into_iter()
            .chain(rows.iter().map(Vec::as_slice))
            .enumerate()
            .map(|(n, row)| {
                let is_head = with_head && n == 0;
                let spec = if is_head { head_spec } else { self.body };
                row.iter()
                    .zip(aligns)
                    .enumerate()
                    .map(|(column, (text, align))| {
                        self.caret = caret && n == last - usize::from(!with_head) && column + 1 == row.len();
                        self.sentence(text, spec, ink, cx)
                            .role(if is_head { Role::ColumnHeader } else { Role::Cell })
                            .align(match align {
                                ColumnAlign::Start => TextAlign::Left,
                                ColumnAlign::Center => TextAlign::Center,
                                ColumnAlign::End => TextAlign::Right,
                            })
                    })
                    .collect()
            })
            .collect::<Vec<Vec<RichText>>>();
        self.cell = false;
        self.caret = caret;
        let id = self.id("table");
        let scroll = self.scroll(&id, cx);
        let center = self.md.center;
        let table = Table::new((id.clone(), "cells"), cells, with_head, window);
        div()
            .relative()
            .min_w_0()
            .child(
                div()
                    .id((id.clone(), "scroll"))
                    .overflow_x_scroll()
                    .track_scroll(&scroll)
                    .child(
                        // as wide as the table at its least, which is how far the area scrolls
                        div()
                            .min_w(px(table.least()))
                            .when(center, |el| el.flex().justify_center())
                            .child(table),
                    ),
            )
            .child(scrollbar_across((id, "bar"), &scroll, &t))
            .into_any_element()
    }

    fn list(
        &mut self,
        start: Option<u32>,
        items: &[ListItem],
        ink: Hsla,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let caret = self.caret;
        let from = self.only.take();
        let drawn = from.map_or(0..items.len(), |item| item..item + 1);
        let from = drawn.start;
        let mut held = Vec::with_capacity(drawn.len());
        for index in drawn.clone() {
            self.path.push(index);
            // an item of the text's own list has a row of its own
            if let Some(row) = self
                .read
                .outline
                .row(&self.path)
                .filter(|row| self.path.len() == 2 && *row != self.row)
            {
                self.begin(row);
            }
            self.caret = caret && index + 1 == items.len();
            held.push(self.blocks(&items[index].blocks, ink, PARAGRAPH, window, cx));
            self.path.pop();
        }
        self.caret = caret;
        let start = start.map(|start| start.saturating_add(from as u32));
        self.list_of(start, &items[drawn], held, ink)
    }

    fn list_of(&self, start: Option<u32>, items: &[ListItem], held: Vec<Vec<AnyElement>>, ink: Hsla) -> AnyElement {
        let t = &self.t;
        let relaxed = self.relaxed;
        let item = |(index, (item, held)): (usize, (&ListItem, Vec<AnyElement>))| {
            let line = row().absolute().top_0().h(px(relaxed));
            let mark = match (item.task, start) {
                (Some(done), _) => line.left(px(3.0)).child(task_box(done, t)),
                (None, Some(first)) => line
                    .right_full()
                    .mr(px(-INDENT))
                    .pr(px(5.0))
                    .text_role(t, TextRole::Body)
                    .tabular()
                    .text_color(ink)
                    .child(format!("{}.", first as usize + index)),
                (None, None) => line.left(px(4.0)).child(crate::dot(px(5.0), ink)),
            };
            let told = match self.path[..] {
                [list] if self.read.outline.is_split(list) => {
                    self.told(self.read.outline.row(&[list, index]), self.item_gap(list, index))
                }
                _ => None,
            };
            col()
                .relative()
                .min_w_0()
                .pl(px(INDENT))
                .min_h(px(relaxed))
                .children(told)
                .child(mark)
                .children(held)
        };
        col()
            .min_w_0()
            .gap(px(ITEMS))
            .children(items.iter().zip(held).enumerate().map(item))
            .into_any_element()
    }

    fn callout(&mut self, head: &CalloutHead, inner: &[Block], window: &mut Window, cx: &mut App) -> AnyElement {
        let (frame, title, open) = self.callout_head(head, window, cx);
        let held =
            (open && !inner.is_empty()).then(|| self.blocks(inner, self.t.color("foreground"), (4.0, 4.0), window, cx));
        callout(frame, title, held)
    }

    /// Whether the callout being drawn is open; none where it does not fold.
    fn is_open(&self, head: &CalloutHead) -> Option<bool> {
        head.fold
            .map(|start| self.folds.get(&self.path).copied().unwrap_or(start))
    }

    /// A callout's frame with its icon, its title, and whether it is open.
    fn callout_head(&mut self, head: &CalloutHead, window: &mut Window, cx: &mut App) -> (Div, AnyElement, bool) {
        let t = self.t.clone();
        let (icon, kind) = callout_kind(head);
        let paint = t.paint(&format!("markdown-view.{kind}.rest.container"));
        let title_ink = paint.ink.unwrap_or(t.color("foreground"));
        let title = callout_title(head, cx);
        let open = self.is_open(head);
        let spec = TextSpec {
            weight: t.weight(Weight::Medium),
            line_height: self.relaxed,
            ..self.body
        };
        let caret = std::mem::take(&mut self.caret);
        let words = self.sentence(&title, spec, title_ink, cx);
        self.caret = caret;
        let name = words.words();
        let title: AnyElement = match open {
            None => words.into_any_element(),
            Some(open) => {
                let id = self.path_id("fold");
                let focus = focus(id.clone(), window, cx);
                let (page, path) = (self.page.clone(), self.path.clone());
                row()
                    .id(id)
                    .relative()
                    .gap(px(10.0))
                    .items_start()
                    .cursor_pointer()
                    .track_focus(&focus.handle.clone().tab_stop(true))
                    .role(Role::Button)
                    .aria_label(name.clone())
                    .aria_expanded(open)
                    .on_click(move |_, _, cx| {
                        page.update(cx, |page, cx| {
                            page.folds.insert(path.clone(), !open);
                            cx.notify();
                        })
                    })
                    .child(probe(name))
                    .when(focus.visible, |el| {
                        el.child(ring(focus_outline(&t), t.radius("sm"), px(0.0)))
                    })
                    .child(div().flex_1().min_w_0().child(words))
                    .child(
                        row().h(px(self.relaxed)).child(
                            if open {
                                icons::CHEVRON_DOWN
                            } else {
                                icons::CHEVRON_RIGHT
                            }
                            .size(px(16.0))
                            .ink(title_ink),
                        ),
                    )
                    .into_any_element()
            }
        };
        let frame = row()
            .items_start()
            .gap(px(10.0))
            .px(px(12.0))
            .py(px(10.0))
            .border_1()
            .corner(&t, "surface")
            .paint(paint)
            .child(row().h(px(self.relaxed)).child(icon.size(px(16.0)).ink(title_ink)));
        (frame, title, open != Some(false))
    }

    /// The note `![[Note]]` draws in place, one level deep, and what it keeps; or, when the app has
    /// none, the link it is.
    fn embedded(
        &self,
        id: &ElementId,
        note: &str,
        heading: Option<&str>,
        cx: &mut App,
    ) -> Result<(MarkdownView, Entity<Page>), String> {
        let embed = self.md.answers.embed.as_ref();
        let Some(text) = embed.and_then(|embed| embed(&MarkdownNote::new(note, heading))) else {
            return Err(match heading {
                Some(heading) => format!("[[{note}#{heading}]]"),
                None => format!("[[{note}]]"),
            });
        };
        let mut inner = MarkdownView::new(id.clone(), text)
            .scale(self.md.scale)
            .inline_code(self.md.inline_code)
            .images(self.md.images)
            .math(self.md.math)
            .heading_offset(self.md.heading_offset)
            .mentions(self.md.people.clone(), self.md.me.clone())
            .part_marker(self.md.part_marker.clone())
            .highlight(self.md.highlight.clone())
            .live(self.md.live);
        inner.allow_html = self.md.allow_html;
        inner.parts = self.md.parts.clone();
        inner.scroll = self.md.scroll.clone();
        inner.answers = Answers {
            embed: None,
            ..self.md.answers.clone()
        };
        let page = self.page.update(cx, |page, cx| page.embed(id, cx));
        Ok((inner, page))
    }

    /// `![[Note]]` on a line of its own: the note's text behind a rule, or its link in a frame.
    fn embed(&mut self, note: &str, heading: Option<&str>, ink: Hsla, cx: &mut App) -> AnyElement {
        let t = self.t.clone();
        let link = match self.embedded(&self.path_id("embed"), note, heading, cx) {
            Ok((mut inner, page)) => {
                inner.page = Some(page);
                return div()
                    .min_w_0()
                    .pl(px(12.0))
                    .border_l_2()
                    .border_color(t.color("border-strong"))
                    .child(inner)
                    .into_any_element();
            }
            Err(link) => link,
        };
        let body = TextSpec {
            line_height: self.relaxed,
            ..self.body
        };
        row()
            .child(
                div()
                    .min_w_0()
                    .px(px(4.0))
                    .border_1()
                    .border_color(t.color("border"))
                    .rounded(t.radius("sm"))
                    .child(self.sentence(&link, body, ink, cx)),
            )
            .into_any_element()
    }

    /// One of the notes referred to, in the order their references came, ending in its link back.
    fn note(&mut self, note: usize, window: &mut Window, cx: &mut App) -> AnyElement {
        let read = self.read.clone();
        let number = note + 1;
        self.path = vec![note_path(note)];
        let row = read.outline.row(&self.path);
        self.begin(row.unwrap_or(0));
        self.back = Some(number);
        self.caret = false;
        let blocks = read.notes.get(&read.outline.notes[note]).cloned().unwrap_or_default();
        let item = ListItem { task: None, blocks };
        let ink = self.t.color(self.md.ink);
        let drawn = self.list(Some(number as u32), std::slice::from_ref(&item), ink, window, cx);
        self.path.clear();
        div()
            .relative()
            .min_w_0()
            .pt(px(if number == 1 { PARAGRAPH.0 } else { ITEMS }))
            .children(self.told(row, 0.0))
            .children(self.spot(&Goal::Note(number)))
            .child(drawn)
            .into_any_element()
    }

    /// The runs of a sentence, its links resolved and held to what the app allows.
    fn runs(&self, text: &str) -> Vec<Run> {
        let mut read = self.read.runs(text).to_vec();
        for run in &mut read {
            if let Some(RunLink::Note {
                target,
                heading,
                labeled: false,
            }) = &run.link
                && let Some(label) = &self.md.answers.label
                && let Some(words) = label(&MarkdownNote::new(target, heading.as_deref()))
            {
                run.text = parse::foreign(&words).into_owned();
            }
            run.link = run.link.take().and_then(|link| self.allowed(link));
        }
        read
    }

    /// A link as the app lets it be: its address resolved, and none where nothing can be followed.
    fn allowed(&self, link: RunLink) -> Option<RunLink> {
        let answers = &self.md.answers;
        match link {
            RunLink::Image { address, to, size } => Some(RunLink::Image {
                address: self.image_address(&address),
                to: to.and_then(|to| self.allowed(*to)).map(Box::new),
                size,
            }),
            RunLink::Footnote(_) => Some(link),
            _ if !self.md.live => None,
            RunLink::Url(address) => {
                let resolved = match &answers.resolve {
                    Some(resolve) => resolve(&address, MarkdownUrlUse::Link),
                    None => address,
                };
                let schemes: Option<Vec<&str>> =
                    answers.schemes.as_ref().map(|s| s.iter().map(String::as_str).collect());
                // a link that a press does nothing with is not a link
                let goes = self.follows || resolved.starts_with('#') || crate::links::system_opens(&resolved);
                (goes && inline::link_allowed(&resolved, schemes.as_deref())).then_some(RunLink::Url(resolved))
            }
            _ => Some(link),
        }
    }

    /// An image's address as it is fetched: the app's where it gives one, which may be a `blob:` or
    /// `data:image/` address the text itself never can.
    fn image_address(&self, address: &str) -> String {
        let starts = |s: &str, scheme: &str| s.trim().to_ascii_lowercase().starts_with(scheme);
        let resolved = match &self.md.answers.resolve {
            Some(resolve) => resolve(address, MarkdownUrlUse::Image),
            None => address.to_owned(),
        };
        let own = resolved != address && !starts(address, "blob:") && !starts(address, "data:");
        if own && (starts(&resolved, "blob:") || starts(&resolved, "data:image/")) {
            return resolved;
        }
        if inline::never_live(&resolved) || starts(&resolved, "blob:") {
            String::new()
        } else {
            resolved
        }
    }

    /// The runs as they are drawn: an image among words its alt text and address, a footnote's
    /// reference its number, and the mark at a note's end its link back.
    fn drawn_runs(&mut self, text: &str) -> Vec<Run> {
        let mut out = Vec::new();
        for mut run in self.runs(text) {
            let (bare, ids) = parse::take_parts(&run.text);
            if !ids.is_empty() {
                run.text = bare;
                self.pending.extend(ids);
                if run.text.is_empty() {
                    continue;
                }
            }
            match run.link.clone() {
                Some(RunLink::Image { address, to, .. }) => {
                    let (alt, address) = (run.text.trim(), address.trim());
                    run.text = match (alt.is_empty(), address.is_empty()) {
                        (false, false) => format!("{alt} ({address})"),
                        (false, true) => alt.to_owned(),
                        _ => address.to_owned(),
                    };
                    run.link = to.map(|to| *to);
                }
                Some(RunLink::Footnote(label)) => {
                    if let Some(number) = self.read.outline.number(&label) {
                        run.text = number.to_string();
                    } else {
                        run.text = format!("[^{label}]");
                        run.link = None;
                    }
                }
                _ => {}
            }
            if run.link.is_none()
                && let Some((before, after)) = run.text.split_once(BACK)
                && let Some(number) = self.back.take()
            {
                let (before, after) = (before.to_owned(), after.to_owned());
                out.push(Run {
                    text: before,
                    ..run.clone()
                });
                out.push(Run {
                    text: "\u{21a9}\u{fe0e}".into(),
                    bold: false,
                    italic: false,
                    strike: false,
                    marked: false,
                    code: false,
                    math: false,
                    link: Some(RunLink::FootnoteBack(number)),
                });
                out.push(Run { text: after, ..run });
                continue;
            }
            out.push(run);
        }
        out.retain(|run| !run.text.is_empty());
        out
    }

    fn sentence(&mut self, text: &str, spec: TextSpec, ink: Hsla, cx: &mut App) -> RichText {
        let t = self.t.clone();
        let paint = |piece: &str| t.paint(&format!("markdown-view.base.rest.{piece}"));
        let mut out = RichText::new(self.id("text"), spec)
            .line_height(spec.line_height)
            .caret(self.caret);
        let plain = t.sans(spec.weight);
        let link_ink = paint("link").ink.unwrap_or(t.color("primary-ink"));
        let ending = self.ending.take();
        let mut open: Option<(RunLink, std::ops::Range<usize>, String)> = None;
        let mut after_note = false;
        for run in self.drawn_runs(text) {
            let same = open.as_ref().is_some_and(|(link, ..)| run.link.as_ref() == Some(link));
            if !same && let Some(link) = open.take() {
                self.add_link(&mut out, link);
            }
            let marked =
                (self.md.link_marks && open.is_none() && matches!(run.link, Some(RunLink::Url(_)))).then(|| {
                    let mark = Aside::Icon(icons::LINK, spec.size, link_ink);
                    out.push_aside(mark, spec.size + 2.0, String::new(), &plain).start
                });
            let pieces = if run.code || run.math || self.md.highlight.trim().is_empty() {
                vec![(run.text.clone(), false)]
            } else {
                inline::marks(&run.text, &self.md.highlight)
            };
            for (piece, found) in pieces {
                if piece.is_empty() {
                    continue;
                }
                let weight = if run.bold {
                    t.weight(Weight::Semibold)
                } else if matches!(run.link, Some(RunLink::Mention(_))) {
                    t.weight(Weight::Medium)
                } else {
                    spec.weight
                };
                let code = run.code || run.math;
                let mut face = Face::new(
                    if code {
                        t.mono_within(spec.weight, spec.size)
                    } else {
                        t.sans(weight)
                    },
                    if run.link.is_some() { link_ink } else { ink },
                );
                face.italic = run.italic;
                face.strike = run.strike;
                let formula = run
                    .math
                    .then(|| Formula::read(&run.text, false, spec.size, cx))
                    .flatten();
                if run.math && formula.is_none() {
                    face.ink = t.color("status-failed-ink");
                }
                let mut chip = None;
                match &run.link {
                    Some(RunLink::Note { target, .. }) => {
                        if self.md.answers.exists.as_ref().is_some_and(|exists| !exists(target)) {
                            face.ink = face.ink.opacity(0.6);
                        }
                        face.underline = Some(face.ink);
                    }
                    Some(RunLink::Url(_) | RunLink::FootnoteBack(_)) => face.underline = Some(face.ink),
                    Some(RunLink::Tag(_)) => chip = Some((paint("tag"), 4.0)),
                    Some(RunLink::Mention(id)) => {
                        let me = self.md.me.as_ref().is_some_and(|me| me == id);
                        chip = Some((paint(if me { "mentionMe" } else { "mention" }), 2.0));
                    }
                    _ => {}
                }
                if run.code {
                    match self.md.inline_code {
                        MarkdownInlineCode::Chip => chip = Some((paint("inlineCode"), 4.0)),
                        MarkdownInlineCode::Wash if !self.cell => {
                            let wash = crate::Paint {
                                ground: Some(t.color("secondary")),
                                ..Default::default()
                            };
                            chip = Some((wash, 2.0));
                        }
                        _ => {}
                    }
                }
                let range = if let Some(formula) = formula {
                    out.push_formula(formula, run.text.clone(), &plain, face.ink)
                } else if matches!(run.link, Some(RunLink::Footnote(_))) {
                    if after_note {
                        out.push_room(&plain);
                    }
                    out.push_raised(&piece, "Sokkel Sa75 400".into(), link_ink)
                } else if let Some((paint, pad)) = chip {
                    if let Some(ink) = paint.ink
                        && !run.code
                    {
                        face.ink = ink;
                    }
                    let range = out.push_chip(&piece, &face, &plain);
                    let room = f32::from(out_room(spec.size));
                    out.wash(Wash {
                        range: range.clone(),
                        color: paint.ground.unwrap_or(gpui::transparent_black()),
                        radius: t.radius("sm"),
                        past: pad - room,
                        scale: if code { t.mono_scale(spec.size) } else { 1.0 },
                    });
                    range
                } else if found || run.marked {
                    let mark = paint(if found { "searchMark" } else { "mark" });
                    if found && let Some(ink) = mark.ink {
                        face.ink = ink;
                    }
                    let range = out.push(&piece, &face);
                    out.wash(Wash {
                        range: range.clone(),
                        color: mark.ground.unwrap_or(gpui::transparent_black()),
                        radius: t.radius("mini"),
                        past: 0.0,
                        scale: 1.0,
                    });
                    range
                } else {
                    if matches!(run.link, Some(RunLink::FootnoteBack(_))) {
                        out.push_room(&plain);
                    }
                    out.push(&piece, &face)
                };
                if let Some(link) = &run.link {
                    match &mut open {
                        Some((_, whole, words)) => {
                            whole.end = range.end;
                            words.push_str(&piece);
                        }
                        None => {
                            let start = marked.unwrap_or(range.start);
                            open = Some((link.clone(), start..range.end, piece.clone()));
                        }
                    }
                }
            }
            after_note = matches!(run.link, Some(RunLink::Footnote(_)));
        }
        if let Some(link) = open.take() {
            self.add_link(&mut out, link);
        }
        if let Some(ending) = ending {
            let said = format!(" {}", ending.words);
            let aside = Aside::Words(ending.words.clone(), ending.size, t.color("muted-foreground"));
            let range = out.push_aside(aside, Ending::GAP + ending.width, said, &plain);
            if ending.tooltip.is_some() {
                out.link(RichLink {
                    range,
                    name: ending.words,
                    role: Role::Label,
                    press: None,
                    tooltip: ending.tooltip,
                    hover_line: None,
                    placed: None,
                });
            }
        }
        out
    }

    fn add_link(&mut self, out: &mut RichText, (link, range, words): (RunLink, std::ops::Range<usize>, String)) {
        let answers = self.md.answers.clone();
        let mut made = RichLink {
            range,
            name: words.clone().into(),
            role: Role::Link,
            press: None,
            tooltip: None,
            hover_line: None,
            placed: None,
        };
        let told = |told: Option<Told>, what: SharedString| {
            told.map(|told| {
                Rc::new(move |_: &ClickEvent, window: &mut Window, cx: &mut App| told(&what, window, cx)) as Press
            })
        };
        match link {
            RunLink::Note { target, heading, .. } => {
                let note = MarkdownNote::new(&target, heading.as_deref());
                made.press = answers.open.map(|open| {
                    Rc::new(move |_: &ClickEvent, window: &mut Window, cx: &mut App| open(&note, window, cx)) as Press
                });
            }
            RunLink::Tag(tag) => made.press = told(answers.tag, tag.into()),
            RunLink::Mention(id) => {
                let person = self.md.people.iter().find(|p| p.id == id);
                made.tooltip = person.map(|p| p.name.clone());
                made.role = Role::Label;
                if answers.mention.is_some() {
                    let me = self.md.me.as_ref().is_some_and(|me| *me == id);
                    made.role = Role::Button;
                    made.hover_line = Some(self.t.color(if me { "foreground" } else { "primary-ink" }));
                    made.press = told(answers.mention, id);
                }
            }
            RunLink::Url(url) => {
                made.press = Some(self.follow(url));
            }
            RunLink::Footnote(_) => {
                let number = words.parse::<usize>().unwrap_or(0);
                made.press = Some(self.goes(Goal::Note(number)));
                let first = self.read.outline.refers_first(&self.path, number) && self.referred.insert(number);
                if first && self.goal == Some(Goal::Reference(number)) {
                    made.placed = Some(Rc::new(self.arrive(false)));
                }
            }
            RunLink::FootnoteBack(number) => {
                made.name = match &answers.back {
                    Some(name) => name(number),
                    None => format!("Back to reference {number}").into(),
                };
                made.press = Some(self.goes(Goal::Reference(number)));
            }
            RunLink::Image { .. } => return,
        }
        out.link(made);
    }
}

/// The room a no-break space of the reading face gives a chip each side.
fn out_room(size: f32) -> Pixels {
    px(size * PAD_WIDTH)
}

fn quote(held: Vec<AnyElement>, t: &Tokens) -> AnyElement {
    col()
        .min_w_0()
        .pl(px(12.0))
        .border_l_2()
        .border_color(t.color("border-strong"))
        .children(held)
        .into_any_element()
}

fn callout(frame: Div, title: AnyElement, held: Option<Vec<AnyElement>>) -> AnyElement {
    let held = held.map(|held| col().min_w_0().pt(px(4.0)).children(held));
    frame
        .child(col().flex_1().min_w_0().child(title).children(held))
        .into_any_element()
}

fn rule(t: &Tokens) -> AnyElement {
    div().h(px(1.0)).w_full().bg(t.color("border")).into_any_element()
}

/// A checkbox that is only read: 13 square, filled with its check when done.
fn task_box(done: bool, t: &Tokens) -> impl IntoElement {
    let edge = t.color("border-strong");
    row()
        .justify_center()
        .square(px(13.0))
        .rounded(px(2.5))
        .border_1()
        .border_color(if done { t.color("primary") } else { edge })
        .when(done, |el| {
            el.bg(t.color("primary"))
                .child(icons::CHECK.size(px(11.0)).ink(t.color("primary-foreground")))
        })
        .opacity(0.7)
}

fn callout_kind(head: &CalloutHead) -> (Icon, &'static str) {
    match head.kind {
        Callout::Note => (icons::INFO, "note"),
        Callout::Tip => (icons::LIGHTBULB, "tip"),
        Callout::Important => (icons::MESSAGE_SQUARE_WARNING, "important"),
        Callout::Warning => (icons::TRIANGLE_ALERT, "warning"),
        Callout::Caution => (icons::CIRCLE_ALERT, "caution"),
    }
}

fn callout_title(head: &CalloutHead, cx: &App) -> String {
    let kind = callout_kind(head).1;
    let own = head.title.clone();
    own.unwrap_or_else(|| word(cx, &format!("markdown.{kind}")).to_string())
}

/// Scrolls so that a box stands `room` under the area's top, as far as the area goes, and says
/// whether that moved it.
fn scroll_to(scroll: &ScrollHandle, to: Bounds<Pixels>, room: Pixels) -> bool {
    let from = scroll.offset();
    let y = from.y - (to.top() - scroll.bounds().top() - room);
    let y = y.clamp(-scroll.max_offset().y, px(0.0));
    scroll.set_offset(point(from.x, y));
    (y - from.y).abs() > px(0.5)
}
