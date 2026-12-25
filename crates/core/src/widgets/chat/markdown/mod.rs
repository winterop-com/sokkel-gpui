//! A Markdown text drawn as prose: GitHub's markdown with callouts, links between notes, tags and
//! mentions, embeds, frontmatter and the app's own parts.

mod entities;
mod html;
mod inline;
mod parse;
mod table;
mod tree;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Div, ElementId, Hsla, Pixels, Role, ScrollHandle, SharedString, TextAlign,
    Window, canvas, div, img, point, prelude::*, px,
};

use self::inline::{Reading, Run, RunLink};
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
    scroll_state, scrollbar_across, tokens, word,
};

pub use self::parse::{frontmatter_properties, heading_id, markdown_section, split_frontmatter};

/// How large the headings stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MarkdownScale {
    /// A reply in a conversation: its largest heading a detail title.
    #[default]
    Message,
    /// A document of its own: its largest heading a page title.
    Document,
}

/// How code in a sentence looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MarkdownInlineCode {
    #[default]
    Chip,
    Plain,
    /// A lighter ground, and none in a table.
    Wash,
}

/// What a YAML block at the text's top becomes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MarkdownFrontmatter {
    #[default]
    Hide,
    /// Its YAML as code above the text.
    Show,
    /// Read as any other markdown.
    Markdown,
}

/// What an address is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkdownUrlUse {
    Link,
    Image,
}

/// A heading of a text: its level, the id its link has and its words.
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

/// The note a `[[Note#Heading]]` names, and the heading after its `#`.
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
    link_marks: bool,
    ending: Option<(SharedString, Option<SharedString>)>,
    ink: &'static str,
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
            link_marks: false,
            ending: None,
            ink: "foreground",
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

    /// Draws a tree read elsewhere (mdast, as sokkel-design's `markdown/README.md` has it) in
    /// place of the text.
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

    /// The text is still being written; `caret` shows a block after its last words.
    pub fn streaming(mut self, streaming: bool, caret: bool) -> Self {
        self.streaming = streaming;
        self.caret = caret;
        self
    }

    /// Reads raw HTML in markdown's own looks, scripts and styles dropped, in place of showing it
    /// as typed.
    pub fn allow_html(mut self) -> Self {
        self.allow_html = true;
        self
    }

    /// Whether images are fetched; else each is its alt text and address.
    pub fn images(mut self, images: bool) -> Self {
        self.images = images;
        self
    }

    pub fn math(mut self, math: bool) -> Self {
        self.math = math;
        self
    }

    /// Whether links can be followed; else each is its words.
    pub fn live(mut self, live: bool) -> Self {
        self.live = live;
        self
    }

    /// Draws every heading this many levels lower, level 6 at most.
    pub fn heading_offset(mut self, levels: u8) -> Self {
        self.heading_offset = levels;
        self
    }

    /// Holds the prose to the reading measure; tables and code keep the pane's width.
    pub fn measure(mut self) -> Self {
        self.measure = true;
        self
    }

    /// Holds everything to the reading measure, in the middle of the pane.
    pub fn measure_center(mut self) -> Self {
        self.measure = true;
        self.center = true;
        self
    }

    /// The whole text as one run of words in a role and an ink by token, for a row or a title.
    pub fn inline(mut self, role: TextRole, ink: &'static str) -> Self {
        self.inline = Some((role, ink));
        self
    }

    /// The people an `@handle` can name, and which of them is reading.
    pub fn mentions(mut self, people: impl Into<Rc<[MentionPerson]>>, me: Option<SharedString>) -> Self {
        self.people = people.into();
        self.me = me;
        self
    }

    /// The app's own part where the text says `<!-- part:ID -->`.
    pub fn part<E: IntoElement>(
        mut self,
        id: impl Into<SharedString>,
        part: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        let part: Part = Rc::new(move |window, cx| part(window, cx).into_any_element());
        Rc::make_mut(&mut self.parts).push((id.into(), part));
        self
    }

    /// The word a part's marker starts with in place of `part`.
    pub fn part_marker(mut self, word: impl Into<SharedString>) -> Self {
        self.part_marker = word.into();
        self
    }

    /// Marks these words where the text has them.
    pub fn highlight(mut self, words: impl Into<SharedString>) -> Self {
        self.highlight = words.into();
        self
    }

    /// Opens the text at a line of its source: the block written there is brought into view, given
    /// the focus and marked for two seconds.
    pub fn line(mut self, line: Option<usize>) -> Self {
        self.line = line;
        self
    }

    /// Brings the heading with this id or these words into view, once each time it changes.
    pub fn reveal(mut self, heading: Option<SharedString>) -> Self {
        self.reveal = heading;
        self
    }

    /// The scroll position of the area the view stands in: what `line`, `reveal` and a footnote's
    /// links move.
    pub fn scrolls(mut self, handle: &ScrollHandle) -> Self {
        self.scroll = Some(handle.clone());
        self
    }

    /// Reads `[[links]]` between notes; `exists` says whether a note does, and one that does not
    /// is drawn faint.
    pub fn links(mut self, exists: impl Fn(&str) -> bool + 'static) -> Self {
        self.answers.exists = Some(Rc::new(exists));
        self
    }

    /// The words of a `[[link]]` with none of its own, by its note and heading.
    pub fn link_label(mut self, label: impl Fn(&MarkdownNote) -> Option<SharedString> + 'static) -> Self {
        self.answers.label = Some(Rc::new(label));
        self
    }

    /// The text of a note that `![[Note]]` draws in place.
    pub fn embed(mut self, embed: impl Fn(&MarkdownNote) -> Option<SharedString> + 'static) -> Self {
        self.answers.embed = Some(Rc::new(embed));
        self
    }

    /// Told of a press on a `[[link]]`: its note and heading.
    pub fn on_open(mut self, open: impl Fn(&MarkdownNote, &mut Window, &mut App) + 'static) -> Self {
        self.answers.open = Some(Rc::new(open));
        self
    }

    /// Makes each `#tag` a chip to press.
    pub fn on_tag(mut self, tag: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.answers.tag = Some(Rc::new(tag));
        self
    }

    /// Makes each mention a press, told the person's id.
    pub fn on_mention(mut self, mention: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.answers.mention = Some(Rc::new(mention));
        self
    }

    /// Told of a press on a link, and answers whether the app followed it. One it did not goes to its
    /// heading in the text where it starts with `#`, and else where [`open_link`] takes it.
    pub fn on_link(mut self, link: impl Fn(&SharedString, &mut Window, &mut App) -> bool + 'static) -> Self {
        self.answers.link = Some(Rc::new(link));
        self
    }

    /// The address a link or an image goes to, for one the text writes relative.
    pub fn resolve_url(mut self, resolve: impl Fn(&str, MarkdownUrlUse) -> String + 'static) -> Self {
        self.answers.resolve = Some(Rc::new(resolve));
        self
    }

    /// The only schemes a link may have.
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

/// Where the text was last opened, and what of it is folded.
#[derive(Default)]
struct Place {
    line: Option<(usize, SharedString)>,
    marked: usize,
    revealed: Option<SharedString>,
    /// By a callout's title and how many before it have the same.
    folds: HashMap<(String, usize), bool>,
}

/// Where the headings, notes and their references stand, by name.
type Spots = Rc<RefCell<HashMap<String, Bounds<Pixels>>>>;

/// How long the block a `line` opens stays marked.
const REACHED: Duration = Duration::from_secs(2);

impl RenderOnce for MarkdownView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let kept = window.use_keyed_state((self.id.clone(), "read"), cx, |_, _| Kept::default());
        let place = window.use_keyed_state((self.id.clone(), "place"), cx, |_, _| Place::default());
        let spots: Spots = window
            .use_keyed_state((self.id.clone(), "spots"), cx, |_, _| Spots::default())
            .read(cx)
            .clone();
        let ways = self.ways();
        let same_tree = |kept: &Kept| match (&kept.tree, &self.tree) {
            (Some(one), Some(other)) => Rc::ptr_eq(one, other) || one == other,
            (one, other) => one.is_none() && other.is_none(),
        };
        let (read, other_text) = kept.update(cx, |kept, _| {
            // a text still being written goes on from what it was
            let other = !self.text.starts_with(kept.text.as_ref()) || !same_tree(kept);
            if kept.ways.as_ref() != Some(&ways) || kept.text != self.text || other {
                kept.text = self.text.clone();
                kept.tree = self.tree.clone();
                kept.read = Rc::new(self.read(ways.clone()));
                kept.ways = Some(ways);
            }
            (kept.read.clone(), other)
        });
        if other_text && !place.read(cx).folds.is_empty() {
            place.update(cx, |place, _| place.folds.clear());
        }
        let (blocks, spans) = (&read.blocks, &read.spans);

        let target = self.line.and_then(|line| parse::block_at(blocks, spans, line));
        let opened = self.line.map(|line| (line, self.text.clone()));
        let fresh_line = target.is_some() && place.read(cx).line != opened;
        if fresh_line {
            place.update(cx, |place, _| {
                place.line = opened;
                place.marked += 1;
            });
            let place = place.clone();
            cx.spawn(async move |cx| {
                cx.background_executor().timer(REACHED).await;
                place.update(cx, |place, cx| {
                    place.marked -= 1;
                    cx.notify();
                });
            })
            .detach();
        }
        if self.reveal.is_none() && place.read(cx).revealed.is_some() {
            place.update(cx, |place, _| place.revealed = None);
        }
        let fresh_heading = self.reveal.is_some() && place.read(cx).revealed != self.reveal;

        let body = t.role(TextRole::Body);
        let mut draw = Draw {
            relaxed: (body.size * 1.625).round(),
            body,
            marked: place.read(cx).marked > 0,
            folds: place.read(cx).folds.clone(),
            place,
            spots,
            count: 0,
            callouts: HashMap::new(),
            ids: UniqueIds::default(),
            path: Vec::new(),
            target,
            fresh_line,
            fresh_heading,
            found: false,
            read: read.clone(),
            cited: Vec::new(),
            backs: VecDeque::new(),
            referred: HashSet::new(),
            cell: false,
            pending: Vec::new(),
            caret: false,
            arriving: false,
            ending: None,
            t: t.clone(),
            md: self,
        };
        if let Some((role, ink)) = draw.md.inline {
            let ink = t.color(ink);
            return draw
                .sentence(&flat(blocks), t.role(role), ink, cx)
                .role(Role::Label)
                .into_any_element();
        }
        let shown = read.yaml.as_ref();
        let shown = shown.filter(|_| draw.md.frontmatter == MarkdownFrontmatter::Show);
        let mut out = col().min_w_0().w_full();
        if let Some(yaml) = shown {
            let gap = if blocks.is_empty() { 0.0 } else { 12.0 };
            out = out.child(div().pb(px(gap)).child(draw.code("yaml", yaml, true)));
        }
        let ink = t.color(draw.md.ink);
        out = out.children(draw.blocks(blocks, ink, PARAGRAPH, true, window, cx));
        let out = out.children(draw.footnotes(ink, window, cx)).into_any_element();
        if draw.found {
            let reveal = draw.md.reveal.clone();
            draw.place.update(cx, |place, _| place.revealed = reveal);
        }
        out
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
    t: Rc<Tokens>,
    body: TextSpec,
    relaxed: f32,
    place: gpui::Entity<Place>,
    spots: Spots,
    marked: bool,
    folds: HashMap<(String, usize), bool>,
    /// Sentences and code blocks so far, for their ids.
    count: usize,
    /// The callouts so far, by title.
    callouts: HashMap<String, usize>,
    ids: UniqueIds,
    /// The indexes down to the block being drawn, and those of the one `line` opens.
    path: Vec<usize>,
    target: Option<Vec<usize>>,
    fresh_line: bool,
    fresh_heading: bool,
    /// The heading `reveal` names was drawn.
    found: bool,
    read: Rc<Read>,
    /// The footnotes referred to, in order, and those whose link back is due.
    cited: Vec<String>,
    backs: VecDeque<usize>,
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
        (ElementId::from((self.md.id.clone(), kind)), self.count.to_string()).into()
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

    /// Blocks one under another, the larger of their rooms between two of them.
    fn blocks(
        &mut self,
        read: &[Block],
        ink: Hsla,
        paragraph: Room,
        outermost: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let measure = (outermost && self.md.measure).then(|| self.measure(window)).flatten();
        let last = read.iter().rposition(|b| !matches!(b, Block::Footnote(..)));
        let mut out = Vec::new();
        let mut below: Option<f32> = None;
        for (index, block) in read.iter().enumerate() {
            if matches!(block, Block::Footnote(..)) || matches!(block, Block::Part(id) if self.part(id).is_none()) {
                continue;
            }
            let (above, after) = self.room(block, paragraph);
            let gap = below.map_or(0.0, |below| below.max(above));
            self.path.push(index);
            let here = self.target.as_ref() == Some(&self.path);
            let caret = self.caret;
            let coming = if outermost {
                self.md.streaming && self.md.caret
            } else {
                caret
            };
            self.caret = Some(index) == last && coming;
            if outermost {
                self.arriving = self.md.streaming && Some(index) == last;
            }
            let ends = outermost && Some(index) == last && matches!(block, Block::Paragraph(_));
            self.ending = self.md.ending.clone().filter(|_| ends).map(|(words, tooltip)| {
                let size = self.t.role(TextRole::Xs).size;
                let width = small_line(&words, size, ink, &self.t, window).width.into();
                Ending {
                    words,
                    tooltip,
                    size,
                    width,
                }
            });
            let mut drawn = self.block(block, ink, window, cx);
            // what its block had no place for stands under it
            let under = outermost && Some(index) == last && !ends;
            self.ending = None;
            self.caret = caret;
            if here {
                let words = self.read.plain(&flat(std::slice::from_ref(block)));
                drawn = self.reached(drawn, words, window, cx);
            }
            self.path.pop();
            out.push(self.slot(block, drawn, gap, measure));
            below = Some(after);
            if let Some((words, _)) = self.md.ending.clone().filter(|_| under) {
                let words = div()
                    .pl(px(Ending::GAP))
                    .text_role(&self.t, TextRole::Xs)
                    .text_color(self.t.color("muted-foreground"))
                    .child(words);
                out.push(words.into_any_element());
            }
            for id in std::mem::take(&mut self.pending) {
                if let Some(part) = self.part(&id) {
                    let gap = below.unwrap_or(0.0).max(SET_OFF.0);
                    out.push(div().pt(px(gap)).child(part(window, cx)).into_any_element());
                    below = Some(SET_OFF.1);
                }
            }
        }
        out
    }

    /// A block in its place in the column, `gap` under the one before.
    fn slot(&self, block: &Block, drawn: AnyElement, gap: f32, measure: Option<f32>) -> AnyElement {
        let prose = !matches!(
            block,
            Block::Code(..) | Block::Table(..) | Block::Math(..) | Block::Part(_)
        );
        let center = self.md.center;
        let mut slot = div().min_w_0().pt(px(gap)).child(drawn);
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
        let scroll = self.md.scroll.clone().filter(|_| self.fresh_line);
        div()
            .id((self.md.id.clone(), "reached"))
            .relative()
            .track_focus(&focus.handle)
            .role(Role::Paragraph)
            .aria_label(words)
            .rounded(t.radius("sm"))
            .when(self.marked, |el| el.bg(t.color_at("warning", 0.10)))
            .child(spot(move |bounds, window, cx| {
                if let Some(scroll) = &scroll {
                    let room = (scroll.bounds().size.height - bounds.size.height) / 2.0;
                    scroll_to(scroll, bounds, room.max(px(0.0)), window, cx);
                }
            }))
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
                let held = self.blocks(inner, self.t.color("muted-foreground"), PARAGRAPH, false, window, cx);
                quote(held, &self.t)
            }
            Block::Quote(Some(head), inner) => self.callout(head, inner, window, cx),
            Block::Embed(note, heading) => self.embed(note, heading.as_deref(), ink, cx),
            Block::Code(language, code) => self.code(language, code, true).into_any_element(),
            Block::Math(formula, written) if self.md.math => {
                let closed = written.len() > 2 && (written.ends_with("$$") || written.ends_with("\\]"));
                self.formula(formula, self.arriving && !closed, ink, cx)
            }
            Block::Math(formula, written) if written.is_empty() => self.code("math", formula, true).into_any_element(),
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
        let words = self.read.plain(text);
        let id = self.ids.take(heading_id(&words));
        let named = |r: &SharedString| heading_id(r) == id || *r == words;
        let wanted = self.fresh_heading && self.md.reveal.as_ref().is_some_and(named);
        self.found |= wanted;
        let scroll = self.md.scroll.clone().filter(|_| wanted);
        let spots = self.spots.clone();
        div()
            .relative()
            .child(spot(move |bounds, window, cx| {
                spots.borrow_mut().insert(format!("heading-{id}"), bounds);
                if let Some(scroll) = &scroll {
                    scroll_to(scroll, bounds, px(16.0), window, cx);
                }
            }))
            .child(heading)
            .into_any_element()
    }

    fn paragraph(&mut self, text: &str, body: TextSpec, ink: Hsla, window: &mut Window, cx: &mut App) -> AnyElement {
        let runs = self.runs(text);
        let picture = |r: &Run| matches!(&r.link, Some(RunLink::Image { address, .. }) if !address.is_empty());
        let pictures =
            self.md.images && runs.iter().any(picture) && runs.iter().all(|r| picture(r) || r.text.trim().is_empty());
        if pictures {
            return row()
                .flex_wrap()
                .items_end()
                .gap(px(4.0))
                .children(runs.iter().filter_map(|run| self.picture(run, window, cx)))
                .into_any_element();
        }
        self.sentence(text, body, ink, cx).into_any_element()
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
        let goes = url.strip_prefix('#').map(|id| self.goes(format!("heading-{id}")));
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

    /// A press that brings a named spot of the text into view.
    fn goes(&self, to: String) -> Press {
        let (scroll, spots) = (self.md.scroll.clone(), self.spots.clone());
        Rc::new(move |_, window, cx| {
            let spot = spots.borrow().get(&to).copied();
            if let (Some(scroll), Some(spot)) = (&scroll, spot) {
                scroll_to(scroll, spot, px(16.0), window, cx);
            }
        })
    }

    /// A formula on lines of its own, moved sideways where it is wider than the pane; its source in
    /// the ink of a failure when it is not LaTeX, and in the text's while it still arrives.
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
        let ((over, under), width) = (formula.reach(), formula.width());
        let drawn = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| formula.paint(bounds.origin + point(px(0.0), px(over)), ink, window),
        );
        div()
            .id(id)
            .role(Role::Math)
            .aria_label(source.to_owned())
            .flex()
            .py(px(4.0))
            .overflow_x_scroll()
            .child(drawn.flex_none().mx_auto().w(px(width)).h(px(over + under)))
            .into_any_element()
    }

    fn code(&mut self, language: &str, code: &str, copy: bool) -> CodeBlock {
        CodeBlock::new(self.id("code"), code.to_owned())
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
        let scroll = scroll_state(id.clone(), window, cx);
        let center = self.md.center;
        div()
            .relative()
            .min_w_0()
            .child(
                div()
                    .id((id.clone(), "scroll"))
                    .overflow_x_scroll()
                    .track_scroll(&scroll)
                    .child(div().when(center, |el| el.flex().justify_center()).child(Table::new(
                        (id.clone(), "cells"),
                        cells,
                        with_head,
                        window,
                    ))),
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
        let mut held = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            self.path.push(index);
            self.caret = caret && index + 1 == items.len();
            held.push(self.blocks(&item.blocks, ink, PARAGRAPH, false, window, cx));
            self.path.pop();
        }
        self.caret = caret;
        self.list_of(start, items, held, ink)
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
            col()
                .relative()
                .min_w_0()
                .pl(px(INDENT))
                .min_h(px(relaxed))
                .child(mark)
                .children(held)
        };
        col()
            .min_w_0()
            .gap(px(2.0))
            .children(items.iter().zip(held).enumerate().map(item))
            .into_any_element()
    }

    fn callout(&mut self, head: &CalloutHead, inner: &[Block], window: &mut Window, cx: &mut App) -> AnyElement {
        let (frame, title, open) = self.callout_head(head, window, cx);
        let held = (open && !inner.is_empty())
            .then(|| self.blocks(inner, self.t.color("foreground"), (4.0, 4.0), false, window, cx));
        callout(frame, title, held)
    }

    /// A callout's frame with its icon, its title, and whether it is open.
    fn callout_head(&mut self, head: &CalloutHead, window: &mut Window, cx: &mut App) -> (Div, AnyElement, bool) {
        let t = self.t.clone();
        let (icon, kind): (Icon, &str) = match head.kind {
            Callout::Note => (icons::INFO, "note"),
            Callout::Tip => (icons::LIGHTBULB, "tip"),
            Callout::Important => (icons::MESSAGE_SQUARE_WARNING, "important"),
            Callout::Warning => (icons::TRIANGLE_ALERT, "warning"),
            Callout::Caution => (icons::CIRCLE_ALERT, "caution"),
        };
        let paint = t.paint(&format!("markdown-view.{kind}.rest.container"));
        let title_ink = paint.ink.unwrap_or(t.color("foreground"));
        let title = head
            .title
            .clone()
            .unwrap_or_else(|| word(cx, &format!("markdown.{kind}")).to_string());
        let before = self.callouts.entry(title.clone()).or_default();
        *before += 1;
        let fold = (title.clone(), *before);
        let open = head.fold.map(|start| self.folds.get(&fold).copied().unwrap_or(start));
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
                let id = ElementId::from((self.md.id.clone(), format!("fold-{}-{}", fold.1, fold.0)));
                let focus = focus(id.clone(), window, cx);
                let place = self.place.clone();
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
                        place.update(cx, |place, cx| {
                            place.folds.insert(fold.clone(), !open);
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

    /// `![[Note]]` on a line of its own: the note's text one level deep behind a rule, or, when the
    /// app has none, its link in a frame.
    fn embed(&mut self, note: &str, heading: Option<&str>, ink: Hsla, cx: &mut App) -> AnyElement {
        let t = self.t.clone();
        let text = self
            .md
            .answers
            .embed
            .as_ref()
            .and_then(|embed| embed(&MarkdownNote::new(note, heading)));
        if let Some(text) = text {
            let mut inner = MarkdownView::new(self.id("embed"), text)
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
            return div()
                .min_w_0()
                .pl(px(12.0))
                .border_l_2()
                .border_color(t.color("border-strong"))
                .child(inner)
                .into_any_element();
        }
        let link = match heading {
            Some(heading) => format!("[[{note}#{heading}]]"),
            None => format!("[[{note}]]"),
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

    /// The notes referred to, in the order their references came, each ending in its link back.
    fn footnotes(&mut self, ink: Hsla, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
        let mut out = Vec::new();
        // a note may refer to a further one, drawn after it
        while out.len() < self.cited.len() {
            let number = out.len() + 1;
            let blocks = self
                .read
                .notes
                .get(&self.cited[number - 1])
                .cloned()
                .unwrap_or_default();
            self.backs.push_back(number);
            let spots = self.spots.clone();
            let item = ListItem { task: None, blocks };
            let note = self.list(Some(number as u32), std::slice::from_ref(&item), ink, window, cx);
            out.push(
                div()
                    .relative()
                    .min_w_0()
                    .pt(px(if number == 1 { PARAGRAPH.0 } else { 2.0 }))
                    .child(spot(move |bounds, _, _| {
                        spots.borrow_mut().insert(format!("note-{number}"), bounds);
                    }))
                    .child(note)
                    .into_any_element(),
            );
        }
        out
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
                inline::link_allowed(&resolved, schemes.as_deref()).then_some(RunLink::Url(resolved))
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
                    let key = label.to_lowercase();
                    if self.read.notes.contains_key(&key) {
                        let at = self.cited.iter().position(|c| *c == key).unwrap_or_else(|| {
                            self.cited.push(key);
                            self.cited.len() - 1
                        });
                        run.text = (at + 1).to_string();
                    } else {
                        run.text = format!("[^{label}]");
                        run.link = None;
                    }
                }
                _ => {}
            }
            if run.link.is_none()
                && let Some((before, after)) = run.text.split_once(BACK)
                && let Some(number) = self.backs.pop_front()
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
                made.press = Some(self.goes(format!("note-{number}")));
                if self.referred.insert(number) {
                    let spots = self.spots.clone();
                    made.placed = Some(Rc::new(move |bounds| {
                        spots.borrow_mut().insert(format!("ref-{number}"), bounds);
                    }));
                }
            }
            RunLink::FootnoteBack(number) => {
                made.name = format!("Back to reference {number}").into();
                made.press = Some(self.goes(format!("ref-{number}")));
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

/// Told where the box it is laid over stands.
fn spot(told: impl Fn(Bounds<Pixels>, &mut Window, &mut App) + 'static) -> impl IntoElement {
    gpui::canvas(told, |_, _, _, _| {}).absolute().inset_0()
}

/// Scrolls so that a box stands `room` under the area's top, as far as the area goes.
fn scroll_to(scroll: &ScrollHandle, to: Bounds<Pixels>, room: Pixels, window: &mut Window, cx: &mut App) {
    let mut offset = scroll.offset();
    offset.y -= to.top() - scroll.bounds().top() - room;
    offset.y = offset.y.clamp(-scroll.max_offset().y, px(0.0));
    scroll.set_offset(offset);
    window.defer(cx, |window, _| window.refresh());
}
