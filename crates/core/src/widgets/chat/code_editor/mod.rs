//! Code editor (sokkel-design `parts/code-editor`): a document that the user edits, in the `code-*` colors. It has line
//! numbers, folds, marks, suggested words, a JSON Schema check and a find bar. The editor of gpui-base has the text,
//! the cursors, undo and the layout. All other functions are here.
//!
//! The app keeps a [`CodeEditorState`] and gets [`CodeEditorEvent`]s from it.

mod find;
mod line;
mod offers;
mod paint;
mod popup;
mod shared;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, ContentMask, Context, CursorStyle, Entity, EventEmitter, FocusHandle, Focusable,
    FontStyle, FontWeight, HighlightStyle, HitboxBehavior, Hsla, KeyDownEvent, MouseButton, MouseDownEvent, Pixels,
    Point, Role, ScrollStrategy, SharedString, Subscription, Task, UnderlineStyle, UniformListScrollHandle, Window,
    canvas, div, prelude::*, px,
};
use gpui_base::input::{
    Editor, EditorState, Enter, Escape, GutterColumn, IndentInline, InputAccessibility, InputEditorStyle, InputEvent,
    InputHitArea, LineDecorationCollection, MoveDown, MovePageDown, MovePageUp, MoveUp, OutdentInline, RangeDecoration,
    RangeDecorationCollection, RangeDecorationStyle, Redo, RopeExt as _, Search, TextDecoration,
    TextDecorationCollection, ToggleCodeActions, Undo,
};
use serde_json::Value;

pub use offers::{CodeCompletion, CompletionKind};
pub use shared::{SharedDocument, SharedDocumentChange};

use super::code::check::{self, Rules};
use super::code::document::{self, ReadDocument};
use super::code::edit::{self, Offsets};
use super::code::{CodeLanguage, CodeTag, MarkTone, YamlVersion, complete};
use crate::wiki_links::{WikiLink, wiki_links_in};
use crate::{
    Align, MarkdownNote, PaintExt, Place, Side, TextRole, TextSpec, Tokens, Weight, attach, col, icons, phrase, probe,
    ring, row, tokens, word,
};
use find::Find;
use line::GoTo;
use offers::{Complete, Item, Sources};
use paint::{Highlighter, Inks, Numbers, Reading, Washes};
use popup::Tip;
use shared::Edit;

/// A document longer than this many bytes is neither colored nor folded, nor read and checked.
pub(in crate::widgets::chat) const LARGE_DOCUMENT: usize = 1_000_000;
/// A document longer than this many bytes is read and checked once typing pauses, not at each key.
const READ_AT_ONCE: usize = 50_000;
const PAUSE: Duration = Duration::from_millis(300);
/// The most matches selected at once.
const SELECTED: usize = 1000;
/// How long the pointer rests on a word before the editor says what it is.
const HOVER: Duration = Duration::from_millis(300);
/// How long typing in the address of a schema pauses before the schema is asked for.
const RESOLVE: Duration = Duration::from_millis(500);
/// Over the first line and under the last.
const PAD: Pixels = px(8.0);
/// Between the gutter and the text.
const AFTER_GUTTER: Pixels = px(12.0);
const DRAFT_2020: &str = "https://json-schema.org/draft/2020-12/schema";
const META_SCHEMA: &str = include_str!("../../../../tokens/json-schema-2020-12.json");

/// The schema of JSON Schema itself, draft 2020-12. Give it to an editor of a schema for the check, if the text does
/// not name a schema itself.
pub fn json_schema_2020_12() -> Rc<Value> {
    thread_local! {
        static SCHEMA: Rc<Value> = Rc::new(serde_json::from_str(META_SCHEMA).unwrap_or_default());
    }
    SCHEMA.with(Rc::clone)
}

/// The frame around the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CodeVariant {
    /// A form field: it has an edge, and is as high as its text.
    #[default]
    Field,
    /// A pane of a page: it has no edge, and fills its container.
    Pane,
    /// One line, as for a query bar, where Enter runs the text.
    Line,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CodeSize {
    Sm,
    #[default]
    Md,
    Lg,
}

/// When the line of the caret has a light tint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActiveLine {
    Off,
    /// While the editor has the focus.
    #[default]
    Focused,
    Always,
}

/// The place of a [`CodeMark`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkPlace {
    /// A line, counted from 1. It gets a light tint in the tone of the mark.
    Line(usize),
    /// Letters of a line, underlined. Both columns count from 1, and `to` is not included.
    Columns { line: usize, from: usize, to: usize },
    /// A range of bytes, underlined.
    Range(Range<usize>),
    /// The value at a JSON Pointer in a JSON or YAML document, with its key, underlined.
    Path(String),
}

/// A mark on a place in the code. A mark with a message has a dot in the gutter, and shows the message on hover.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeMark {
    pub place: MarkPlace,
    pub tone: MarkTone,
    pub message: Option<SharedString>,
}

impl CodeMark {
    pub fn new(place: MarkPlace, tone: MarkTone) -> Self {
        Self {
            place,
            tone,
            message: None,
        }
    }

    pub fn message(mut self, message: impl Into<SharedString>) -> Self {
        self.message = Some(message.into());
        self
    }
}

/// One problem that the editor shows. The problems are the issues from the schema and the marks with a message, in
/// document order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeProblem {
    /// The line where the problem starts, counted from 1.
    pub line: usize,
    pub range: Range<usize>,
    pub tone: MarkTone,
    pub message: SharedString,
    /// The place of the value with the problem, as a JSON Pointer, if the problem is about a value.
    pub at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CodeEditorEvent {
    Change,
    /// The user pressed Mod+Enter, or Enter in a [`CodeVariant::Line`].
    Run,
    /// The user pressed a `[[link]]` with Mod down. The value is its note and heading.
    Follow(MarkdownNote),
    /// The result of [`CodeEditorState::problems`] changed.
    Problems,
    Focus,
    Blur,
}

type Describe = Rc<dyn Fn(&str, &App) -> Option<SharedString>>;
type Resolve = Rc<dyn Fn(&str, &mut App) -> Task<Option<Rc<Value>>>>;
type Deferred = Rc<dyn Fn(&Value) -> bool>;

#[derive(Clone)]
struct Config {
    label: SharedString,
    language: CodeLanguage,
    variant: CodeVariant,
    size: CodeSize,
    read_only: bool,
    line_numbers: bool,
    active_line: ActiveLine,
    wrap: bool,
    placeholder: SharedString,
    marks: Vec<CodeMark>,
    completions: Rc<[CodeCompletion]>,
    complete: Option<Complete>,
    language_words: bool,
    describe: Option<Describe>,
    links: Option<Rc<[CodeCompletion]>>,
    schema: Option<Rc<Value>>,
    deferred: Option<Deferred>,
    resolve: Option<Resolve>,
    yaml_version: YamlVersion,
    search: bool,
    folding: bool,
    bracket_colors: bool,
    indent_guides: bool,
    max_height: Option<Pixels>,
    fill: bool,
    invalid: bool,
    phrases: Rc<HashMap<SharedString, SharedString>>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            label: "".into(),
            language: CodeLanguage::Text,
            variant: CodeVariant::Field,
            size: CodeSize::Md,
            read_only: false,
            line_numbers: true,
            active_line: ActiveLine::Focused,
            wrap: false,
            placeholder: "".into(),
            marks: Vec::new(),
            completions: Rc::new([]),
            complete: None,
            language_words: true,
            describe: None,
            links: None,
            schema: None,
            deferred: None,
            resolve: None,
            yaml_version: YamlVersion::default(),
            search: false,
            folding: false,
            bracket_colors: false,
            indent_guides: false,
            max_height: None,
            fill: false,
            invalid: false,
            phrases: Rc::default(),
        }
    }
}

/// A problem placed on the text.
#[derive(Clone, Debug, PartialEq)]
struct Placed {
    range: Range<usize>,
    tone: MarkTone,
    message: Option<SharedString>,
    /// Not for a whole line's mark, which is washed.
    underline: bool,
    at: Option<String>,
}

/// What a check read.
struct Wanted {
    version: usize,
    yaml: YamlVersion,
    marks: Vec<CodeMark>,
    schema: Option<Rc<Value>>,
}

impl PartialEq for Wanted {
    fn eq(&self, other: &Self) -> bool {
        let schema = match (&self.schema, &other.schema) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        schema && self.version == other.version && self.yaml == other.yaml && self.marks == other.marks
    }
}

#[derive(Default)]
struct Checked {
    wanted: Option<Wanted>,
    read: Option<ReadDocument>,
    placed: Vec<Placed>,
    lines: Vec<(usize, MarkTone)>,
    /// The worst of what is said on each line, in order.
    dots: Vec<(usize, MarkTone)>,
    /// The check to come once typing pauses.
    waiting: Option<Task<()>>,
}

/// The words offered, open.
struct Open {
    /// Where the word being completed starts.
    from: usize,
    caret: usize,
    shown: Rc<[Item]>,
    chosen: usize,
    scroll: UniformListScrollHandle,
}

/// A snippet's fields, Tab going from one to the next.
struct Snippet {
    fields: Vec<(usize, usize)>,
    at: usize,
    length: usize,
}

/// Where the pointer rests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    Text(usize),
    /// A line's dot in the gutter.
    Dot(usize),
}

struct Said {
    spot: Spot,
    at: usize,
    parts: Vec<Tip>,
    shown: bool,
    _wait: Task<()>,
}

/// The schema a document names, by address.
#[derive(Default)]
struct Named {
    version: usize,
    address: Option<String>,
    found: Option<Rc<Value>>,
    asked: bool,
    _task: Option<Task<()>>,
}

/// What is drawn over the text, each with what it was worked out from: it is again when that differs.
struct Drawn {
    brackets: (RangeDecorationCollection, Option<Brackets>),
    matches: (RangeDecorationCollection, Option<Matches>),
    underlines: (TextDecorationCollection, Option<Underlines>),
    /// The words in a weight or a slant of their own, by the text's version and the weight. Said
    /// here and not by the inks, as this is what the editor wraps its lines by.
    faces: (TextDecorationCollection, Option<(usize, f32)>),
    washes: (LineDecorationCollection, Rc<Washes>),
    ground: Option<Hsla>,
}

/// The text's version, the caret and the look.
type Brackets = (usize, Option<usize>, crate::Paint);
/// The search, the selection and the looks of a match and of the one selected.
type Matches = (Option<(usize, edit::Query)>, Range<usize>, [Hsla; 2]);
/// The check, whether links are held, and the marks' colors.
type Underlines = (usize, bool, Vec<Option<Hsla>>);

/// What is left to do on the way to a place gone to.
enum Aim {
    /// To bring its line to the middle.
    Middle(Range<usize>),
    /// To scroll along its line.
    Along(Range<usize>),
}

/// A document that the user edits.
pub struct CodeEditorState {
    editor: Entity<EditorState>,
    reading: Rc<RefCell<Reading>>,
    config: Config,
    checked: Checked,
    /// One more for each check.
    checks: usize,
    /// The text's version the next check waits to read.
    awaited: Option<usize>,
    rules: Rules,
    problems: Rc<[CodeProblem]>,
    named: Named,
    open: Option<Open>,
    snippet: Option<Snippet>,
    find: Option<Find>,
    line: Option<GoTo>,
    said: Option<Said>,
    /// The document it edits together with others, and whether it was the last to be typed in.
    shared: Option<Entity<SharedDocument>>,
    focused: bool,
    /// What was selected as Escape was pressed with nothing open: the next Tab moves on instead of
    /// indenting, unless the caret moves first.
    leaving: Option<Range<usize>>,
    /// The next changes are the editor's own, not typed.
    quieted: bool,
    /// Mod is held over links.
    held: bool,
    /// The pointer is on a link while Mod is held.
    on_link: bool,
    frame: Rc<Cell<Bounds<Pixels>>>,
    aim: Option<Aim>,
    /// The text's laid-out height.
    height: Rc<Cell<Pixels>>,
    drawn: Drawn,
    _heard: Vec<Subscription>,
}

impl EventEmitter<CodeEditorEvent> for CodeEditorState {}

impl Focusable for CodeEditorState {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.editor.focus_handle(cx)
    }
}

impl CodeEditorState {
    pub fn new(text: impl Into<SharedString>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text: SharedString = text.into();
        let reading = Rc::new(RefCell::new(Reading::default()));
        reading.borrow_mut().read(text.to_string());
        let editor = cx.new(|cx| {
            let mut editor = EditorState::new(window, cx)
                .searchable(false)
                .soft_wrap(false)
                .folding(false)
                .indent_guides(false)
                // the frame around a pair is ours, in the color of its token
                .match_brackets(false)
                .scroll_beyond_last_line(Some(0))
                .gutter_order([GutterColumn::Icons, GutterColumn::FoldIcons, GutterColumn::LineNumbers]);
            editor.set_value(text, window, cx);
            let reading = reading.clone();
            editor.set_highlighter_factory(Rc::new(move |_| Some(Box::new(Highlighter(reading.clone())))), cx);
            editor
        });
        let drawn = editor.update(cx, |editor, cx| Drawn {
            brackets: (editor.create_range_decorations_collection(Vec::new(), cx), None),
            matches: (editor.create_range_decorations_collection(Vec::new(), cx), None),
            underlines: (editor.create_decorations_collection(Vec::new(), cx), None),
            faces: (editor.create_decorations_collection(Vec::new(), cx), None),
            washes: (
                editor.create_line_decorations_collection(Rc::new(Washes::default()), cx),
                Rc::default(),
            ),
            ground: None,
        });
        let heard = vec![
            cx.subscribe_in(&editor, window, Self::heard),
            cx.observe(&editor, |this, _, cx| this.moved(cx)),
        ];
        Self {
            editor,
            reading,
            config: Config::default(),
            checked: Checked::default(),
            checks: 0,
            awaited: None,
            rules: Rules::new(cx),
            problems: Rc::new([]),
            named: Named::default(),
            open: None,
            snippet: None,
            find: None,
            line: None,
            said: None,
            shared: None,
            focused: false,
            leaving: None,
            quieted: false,
            held: false,
            on_link: false,
            frame: Rc::default(),
            aim: None,
            height: Rc::default(),
            drawn,
            _heard: heard,
        }
    }

    /// An editor of a document that other editors also edit. It opens at the last position of the caret in the editor
    /// before it.
    pub fn shared(doc: &Entity<SharedDocument>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (text, selection) = {
            let doc = doc.read(cx);
            (doc.text(), doc.selection())
        };
        let mut this = Self::new(text, window, cx);
        this.select(selection, cx);
        this._heard.push(
            cx.subscribe_in(doc, window, |this, _, _: &SharedDocumentChange, window, cx| {
                this.follow_shared(window, cx)
            }),
        );
        this.shared = Some(doc.clone());
        this
    }

    /// Takes over what the document was made into elsewhere: only the span that differs, so the
    /// caret, the folds and the scroll stay.
    fn follow_shared(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &self.shared else { return };
        let text = doc.read(cx).text();
        let Some(edit) = Edit::between(&self.editor.read(cx).value(), &text) else {
            return;
        };
        self.quiet(cx);
        self.editor.update(cx, |editor, cx| {
            let scroll = editor.scroll_offset();
            let kept = editor.selections().into_iter();
            let kept = kept
                .map(|(range, reversed)| (edit.moved(range.start)..edit.moved(range.end), reversed))
                .collect();
            editor.set_selected_range(edit.range(), cx);
            editor.replace(edit.come.clone(), window, cx);
            editor.set_selections(kept, cx);
            editor.set_scroll_offset(scroll, cx);
        });
    }

    /// Undoes or does again in the document's one history, the caret where it then was.
    fn step_shared(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.shared.clone().filter(|_| !self.config.read_only) else {
            return;
        };
        let stepped = doc.update(cx, |doc, cx| if back { doc.undo(cx) } else { doc.redo(cx) });
        if stepped {
            self.follow_shared(window, cx);
            self.select(doc.read(cx).selection(), cx);
        }
    }

    /// One of the editor's own words, in the app's.
    fn phrase(&self, words: &'static str) -> SharedString {
        self.config.phrases.get(words).cloned().unwrap_or(words.into())
    }

    pub fn text(&self, cx: &App) -> SharedString {
        self.editor.read(cx).value()
    }

    /// Replaces the text and removes the undo history. For a shared document, this applies to every editor of it.
    pub fn set_text(&mut self, text: impl Into<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let text: SharedString = text.into();
        if let Some(doc) = &self.shared {
            doc.update(cx, |doc, cx| doc.set_text(text, cx));
            return;
        }
        self.editor
            .update(cx, |editor, cx| editor.set_value(text.clone(), window, cx));
        self.reading.borrow_mut().read(text.to_string());
        self.open = None;
        self.snippet = None;
        cx.notify();
    }

    /// The issues from the schema and the marks with a message, in document order.
    pub fn problems(&self) -> Rc<[CodeProblem]> {
        self.problems.clone()
    }

    /// The value of a JSON or YAML document, or `None` while it is empty or not correct.
    pub fn document(&self) -> Option<&Value> {
        let read = self.checked.read.as_ref()?;
        read.value.as_ref().filter(|_| read.broken.is_none())
    }

    pub fn selected_range(&self, cx: &App) -> Range<usize> {
        self.editor.read(cx).selected_range()
    }

    /// Selects a place in the text, scrolls its line to the middle and moves the focus there. Returns false if there is
    /// no such place.
    pub fn reveal(&mut self, place: &MarkPlace, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let shown = self.show(place, cx);
        if shown {
            self.editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
        shown
    }

    /// The same as [`CodeEditorState::reveal`], but the focus stays where it is. Use it for a place that the user
    /// chooses in a part beside the editor.
    pub fn show(&mut self, place: &MarkPlace, cx: &mut Context<Self>) -> bool {
        self.check(cx);
        let range = {
            let text = &self.reading.borrow().text;
            find_place(place, text, &Offsets::new(text), self.checked.read.as_ref())
        };
        let Some(range) = range else { return false };
        self.select_in_middle(range, cx);
        true
    }

    /// Selects a range and scrolls so that its first line is in the middle, as far as the text
    /// goes.
    fn select_in_middle(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        self.select(range.clone(), cx);
        self.aim = Some(match self.center(range.start, cx) {
            true => Aim::Along(range),
            false => Aim::Middle(range),
        });
    }

    /// The next step to a place gone to, once the text is laid out: the editor knows how far along
    /// its line a place stands only while the line is in sight.
    fn take_aim(&mut self, cx: &mut Context<Self>) {
        match self.aim.take() {
            Some(Aim::Middle(range)) => {
                self.aim = Some(match self.center(range.start, cx) {
                    true => Aim::Along(range),
                    false => Aim::Middle(range),
                });
            }
            Some(Aim::Along(range)) => self.scroll_along(&range, cx),
            None => {}
        }
    }

    /// Scrolls the line at `at` to the middle; false while the text is not laid out.
    fn center(&self, at: usize, cx: &mut Context<Self>) -> bool {
        let room = self.frame.get().size.height;
        self.editor.update(cx, |editor, cx| {
            let Some(line) = editor.line_height().filter(|_| room > px(0.0)) else {
                return false;
            };
            let row = editor.display_map().offset_to_display_row(at, false);
            let middle = (row as f64 + 0.5) * f64::from(line);
            let y = f64::from(room) / 2.0 - f64::from(PAD) - middle;
            editor.set_scroll_y_f64(y.min(0.0), cx);
            true
        })
    }

    /// Scrolls sideways until both ends of `range` are in sight, or its start where there is no
    /// room for both.
    fn scroll_along(&self, range: &Range<usize>, cx: &mut Context<Self>) {
        let first = {
            let text = &self.reading.borrow().text;
            text.get(..range.start)
                .map_or(0, |before| before.rfind('\n').map_or(0, |at| at + 1))
        };
        self.editor.update(cx, |editor, cx| {
            let left = |at: usize| Some(editor.range_to_bounds(&(at..at))?.left());
            let (Some(line), Some(start)) = (left(first), left(range.start)) else {
                return;
            };
            let end = left(range.end).unwrap_or(start);
            let offset = editor.scroll_offset();
            let (from, to) = (line - offset.x, editor.input_bounds().right() - px(10.0));
            let mut by = px(0.0);
            for place in [end, start] {
                by += (to - place - by).min(px(0.0));
                by += (from - place - by).max(px(0.0));
            }
            if by != px(0.0) {
                editor.set_scroll_offset(gpui::point((offset.x + by).min(px(0.0)), offset.y), cx);
            }
        });
    }

    fn select(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        self.editor
            .update(cx, |editor, cx| editor.set_selected_range(range, cx));
    }

    /// Selects the word at the caret, or adds the next place that reads as what is selected.
    fn select_next(&mut self, cx: &mut Context<Self>) {
        let selected = self.editor.read(cx).selections().into_iter().map(|(range, _)| range);
        let selected: Vec<Range<usize>> = selected.collect();
        let Some(first) = selected.first().cloned() else { return };
        let next = {
            let text = &self.reading.borrow().text;
            if first.is_empty() {
                edit::word_at(text, first.start).map(|(from, to)| from..to)
            } else {
                let last = selected.iter().map(|range| range.end).max().unwrap_or(first.end);
                let wanted = &text[first.clone()];
                let after = text[last..].match_indices(wanted).map(|(at, _)| last + at);
                let round = text.match_indices(wanted).map(|(at, _)| at);
                let found = after.chain(round).map(|at| at..at + wanted.len());
                found.into_iter().find(|range| !selected.contains(range))
            }
        };
        match next {
            Some(range) if first.is_empty() => self.select(range, cx),
            Some(range) => self.editor.update(cx, |editor, cx| editor.add_selection(range, cx)),
            None => {}
        }
    }

    /// Selects every place that reads as what is selected.
    fn select_alike(&mut self, cx: &mut Context<Self>) {
        let selected = self.editor.read(cx).selected_range();
        let ranges: Vec<(usize, usize)> = {
            let text = &self.reading.borrow().text;
            let wanted = &text[selected.clone()];
            if wanted.is_empty() {
                return;
            }
            let found = text.match_indices(wanted);
            found.map(|(at, found)| (at, at + found.len())).collect()
        };
        self.select_each(&ranges, selected.start, cx);
    }

    /// Selects ranges, the one that starts at `first` as the main one.
    fn select_each(&mut self, ranges: &[(usize, usize)], first: usize, cx: &mut Context<Self>) {
        let ranges = ranges.iter().take(SELECTED).map(|&(from, to)| (from..to, false));
        let mut ranges: Vec<_> = ranges.collect();
        ranges.sort_by_key(|(range, _)| range.start != first);
        self.editor.update(cx, |editor, cx| {
            editor.set_selections(ranges, cx);
            cx.notify();
        });
    }

    /// Selects the line of the caret.
    pub fn select_line(&mut self, cx: &mut Context<Self>) {
        let range = {
            let text = &self.reading.borrow().text;
            let offsets = Offsets::new(text);
            let selected = self.editor.read(cx).selected_range();
            let last = offsets.line_of(selected.end);
            let end = if last + 1 < offsets.lines() {
                offsets.line_start(last + 1)
            } else {
                text.len()
            };
            offsets.line_start(offsets.line_of(selected.start))..end
        };
        self.select(range, cx);
    }

    /// Folds or unfolds the block that contains the caret.
    pub fn fold(&mut self, folded: bool, cx: &mut Context<Self>) {
        let line = {
            let reading = self.reading.borrow();
            let line = Offsets::new(&reading.text).line_of(self.editor.read(cx).cursor());
            let around = reading
                .folds
                .iter()
                .filter(|fold| fold.line <= line && line <= fold.last);
            around.map(|fold| fold.line).max()
        };
        if let Some(line) = line {
            self.editor.update(cx, |editor, cx| {
                editor.set_folded(line, folded, cx);
            });
        }
    }

    pub fn fold_all(&mut self, folded: bool, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| match folded {
            true => editor.fold_all(cx),
            false => editor.unfold_all(cx),
        });
    }

    fn quiet(&mut self, cx: &mut Context<Self>) {
        self.quieted = true;
        let this = cx.weak_entity();
        // the events of the edits made now are heard before this runs
        cx.defer(move |cx| {
            this.update(cx, |this, _| this.quieted = false).ok();
        });
    }

    fn heard(&mut self, _: &Entity<EditorState>, event: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change => {
                self.leaving = None;
                self.said = None;
                let text = self.editor.read(cx).value();
                if self.config.variant == CodeVariant::Line && text.contains('\n') {
                    let joined = |text: &str| text.replace("\r\n", " ").replace('\n', " ");
                    let one = joined(&text);
                    let end = joined(&text[..self.editor.read(cx).cursor()]).len();
                    self.editor.update(cx, |editor, cx| {
                        editor.replace_all(one, window, cx);
                        editor.set_selected_range(end..end, cx);
                    });
                    return;
                }
                self.reading.borrow_mut().read(text.to_string());
                if let Some(doc) = &self.shared {
                    let selected = self.editor.read(cx).selected_range();
                    doc.update(cx, |doc, cx| doc.edited(&text, selected, cx));
                }
                if let Some(snippet) = &mut self.snippet {
                    let grown = text.len() as isize - snippet.length as isize;
                    snippet.length = text.len();
                    let moved = |at: usize| at.saturating_add_signed(grown);
                    let at = snippet.at;
                    snippet.fields[at].1 = moved(snippet.fields[at].1);
                    for field in &mut snippet.fields[at + 1..] {
                        *field = (moved(field.0), moved(field.1));
                    }
                }
                self.leave_snippet(cx);
                self.check(cx);
                if !self.quieted {
                    self.offer(false, cx);
                }
                cx.emit(CodeEditorEvent::Change);
                cx.notify();
            }
            InputEvent::Focus => {
                self.focused = true;
                cx.emit(CodeEditorEvent::Focus);
            }
            InputEvent::Blur => {
                self.focused = false;
                // the release of the key goes to another window
                self.held = false;
                self.on_link = false;
                self.open = None;
                self.leaving = None;
                cx.emit(CodeEditorEvent::Blur);
                cx.notify();
            }
            InputEvent::PressEnter { .. } => {}
        }
    }

    /// The caret moved without typing: what was offered for the old place goes.
    fn moved(&mut self, cx: &mut Context<Self>) {
        let editor = self.editor.read(cx);
        if self
            .leaving
            .as_ref()
            .is_some_and(|there| *there != editor.selected_range())
        {
            self.leaving = None;
        }
        if editor.text().len() == self.reading.borrow().text.len() {
            if self.open.as_ref().is_some_and(|open| open.caret != editor.cursor()) {
                self.open = None;
            }
            self.leave_snippet(cx);
        }
        if let Some(doc) = self.shared.as_ref().filter(|_| self.focused) {
            let editor = self.editor.read(cx);
            let selected = editor.selected_range();
            // after an edit the document hears of that first
            if *editor.text() == *doc.read(cx).text().as_ref() {
                doc.update(cx, |doc, _| doc.select(selected));
            }
        }
        cx.notify();
    }

    /// Drops the snippet once the caret is out of the field being filled in.
    fn leave_snippet(&mut self, cx: &App) {
        let selected = self.editor.read(cx).selected_range();
        self.snippet = self.snippet.take().filter(|snippet| {
            let (from, to) = snippet.fields[snippet.at];
            from <= selected.start && selected.end <= to
        });
    }

    /// Opens the words offered at the caret, or asks for them with nothing typed.
    fn offer(&mut self, explicit: bool, cx: &mut Context<Self>) {
        self.open = None;
        let editor = self.editor.read(cx);
        let caret = editor.cursor();
        if self.config.read_only || !editor.selected_range().is_empty() {
            return;
        }
        let schema = self.schema();
        let reading = self.reading.borrow();
        let words = |id: &str, args: &[(&str, crate::Arg)]| phrase(cx, id, args).to_string();
        let sources = Sources {
            language: self.config.language,
            completions: &self.config.completions,
            complete: self.config.complete.as_ref(),
            language_words: self.config.language_words,
            links: self.config.links.as_deref(),
            schema: schema.as_deref(),
            value: self.checked.read.as_ref().and_then(|read| read.value.as_ref()),
            words: &words,
        };
        if let Some((from, items)) = offers::offers(&reading.text, caret, explicit, &sources, &reading.tokens) {
            let typed = &reading.text[from..caret];
            let shown = offers::filter(&items, typed);
            let done = matches!(&shown[..], [only] if only.insert == typed);
            if !shown.is_empty() && !done {
                self.open = Some(Open {
                    from,
                    caret,
                    shown: shown.into(),
                    chosen: 0,
                    scroll: UniformListScrollHandle::new(),
                });
            }
        }
        cx.notify();
    }

    /// Puts in the word chosen from the list: its text in place of what was typed (a JSON string
    /// whole, its quotes included), what it selects selected, a snippet's fields kept.
    fn accept(&mut self, chosen: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.open.take() else { return };
        let Some(mut item) = open.shown.get(chosen).cloned() else {
            return;
        };
        let (start, end, length) = {
            let text = &self.reading.borrow().text;
            let (start, end, paired) = offers::place_of(text, (open.from, open.caret), &item);
            if paired {
                item.keep_name();
            }
            (start, end, text.len() - (end - start) + item.insert.len())
        };
        self.quiet(cx);
        self.editor.update(cx, |editor, cx| {
            editor.set_selected_range(start..end, cx);
            editor.replace(item.insert, window, cx);
            editor.set_selected_range(start + item.select.0..start + item.select.1, cx);
        });
        self.snippet = (item.fields.len() > 1).then(|| Snippet {
            fields: item
                .fields
                .iter()
                .map(|(from, to)| (start + from, start + to))
                .collect(),
            at: 0,
            length,
        });
        cx.notify();
    }

    fn choose(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.open {
            let count = open.shown.len() as isize;
            open.chosen = (open.chosen as isize + by).rem_euclid(count) as usize;
            open.scroll.scroll_to_item(open.chosen, ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    /// Goes as many words on as the list shows, no further than its ends.
    fn page(&mut self, down: bool, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.open {
            let last = open.shown.len() - 1;
            let size = open.scroll.0.borrow().last_item_size;
            let seen = size.map_or(1.0, |size| {
                size.item.height / size.contents.height * open.shown.len() as f32
            });
            let by = (seen as usize).saturating_sub(1).max(1);
            open.chosen = match down {
                true => (open.chosen + by).min(last),
                false => open.chosen.saturating_sub(by),
            };
            open.scroll.scroll_to_item(open.chosen, ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    /// Tab: the snippet's next field, or out of the editor after Escape; false to indent.
    fn tab(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.leaving.take().is_some() || self.config.variant == CodeVariant::Line {
            if back {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
            return true;
        }
        let Some(snippet) = &mut self.snippet else {
            return false;
        };
        let next = if back {
            snippet.at.checked_sub(1)
        } else {
            Some(snippet.at + 1)
        };
        let Some((at, &(from, to))) = next.and_then(|at| snippet.fields.get(at).map(|field| (at, field))) else {
            self.snippet = None;
            return false;
        };
        snippet.at = at;
        if at + 1 == snippet.fields.len() {
            self.snippet = None;
        }
        self.open = None;
        self.select(from..to, cx);
        true
    }

    fn escape(&mut self, cx: &mut Context<Self>) -> bool {
        cx.notify();
        if self.said.take().is_some_and(|said| said.shown) || self.open.take().is_some() {
            return true;
        }
        self.snippet = None;
        if self.config.variant != CodeVariant::Line && !self.config.read_only {
            self.leaving = Some(self.editor.read(cx).selected_range());
        }
        false
    }

    /// The keys the editor under this one leaves to it; true when one was meant.
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        let command = mods.secondary(cx);
        let point = matches!(key, "." | ">" | ":");
        let bracket = |one: &str, shifted: &str| self.config.folding && (key == one || key == shifted);
        let (opening, closing) = (bracket("[", "{"), bracket("]", "}"));
        let mac = cfg!(target_os = "macos");
        // CodeMirror's own keys for one block, and for every one
        let block = match mac {
            true => command && mods.alt,
            false => mods.control && mods.shift && !mods.alt,
        };
        let every = mods.control && mods.alt && !(mac && command);
        match (command, mods.shift, mods.alt) {
            (_, false, false) if key == "space" && mods.control && self.editor.focus_handle(cx).is_focused(window) => {
                self.offer(true, cx);
            }
            (false, false, true) if key == "l" => self.select_line(cx),
            (false, false, false) if mac && mods.control && key == "l" => self.select_line(cx),
            (true, false, false) if key == "d" => self.select_next(cx),
            (true, true, false) if key == "l" => self.select_alike(cx),
            _ if (block || every) && (opening || closing) => match every {
                true => self.fold_all(opening, cx),
                false => self.fold(opening, cx),
            },
            (true, true, false) if point && self.config.folding => self.fold(false, cx),
            (true, false, true) if point && self.config.folding => self.fold_all(true, cx),
            (true, true, true) if point && self.config.folding => self.fold_all(false, cx),
            (false, shift, false) if key == "f3" && self.find.is_some() => self.go(!shift, cx),
            (true, shift, false) if key == "g" && self.find.is_some() => self.go(!shift, cx),
            (true, false, true) if key == "g" && self.config.search => self.open_line(window, cx),
            (false, false, false) if key == "escape" && self.finding() => self.close_search(window, cx),
            _ => return false,
        }
        true
    }

    fn schema(&self) -> Option<Rc<Value>> {
        self.config.schema.clone().or_else(|| self.named.found.clone())
    }

    /// Asks for the schema the document names, the first at once and another once typing its
    /// address pauses. The 2020-12 dialect's own is at hand.
    fn look_up_schema(&mut self, cx: &mut Context<Self>) {
        let yaml = match self.config.language {
            CodeLanguage::Json => false,
            CodeLanguage::Yaml => true,
            _ => return,
        };
        let address = {
            let reading = self.reading.borrow();
            if self.config.schema.is_some() || reading.version == self.named.version {
                return;
            }
            self.named.version = reading.version;
            complete::named_schema(&reading.text, yaml)
        };
        if self.named.asked && address == self.named.address {
            return;
        }
        let wait = self.named.asked;
        self.named.address = address.clone();
        self.named.asked = true;
        self.named.found = None;
        self.named._task = None;
        let Some(address) = address else { return };
        let resolve = self.config.resolve.clone();
        self.named._task = Some(cx.spawn(async move |this, cx| {
            if wait {
                cx.background_executor().timer(RESOLVE).await;
            }
            let found = match resolve {
                Some(resolve) => cx.update(|cx| resolve(&address, cx)).await,
                None => None,
            };
            let found = found.or_else(|| {
                let own = address.trim_end_matches('#') == DRAFT_2020;
                own.then(json_schema_2020_12)
            });
            this.update(cx, |this, cx| {
                this.named.found = found;
                this.check(cx);
                cx.notify();
            })
            .ok();
        }));
    }

    /// Places the marks and the schema's findings on the text, when either or the text is new; a long
    /// text once typing pauses.
    fn check(&mut self, cx: &mut Context<Self>) {
        self.look_up_schema(cx);
        let wanted = self.wanted();
        if self.checked.wanted.as_ref() == Some(&wanted) {
            return;
        }
        let typed = self.checked.wanted.as_ref();
        let typed = typed.is_some_and(|old| old.version != wanted.version);
        if !typed || self.reading.borrow().text.len() <= READ_AT_ONCE {
            self.check_now(wanted, cx);
            return;
        }
        if self.awaited == Some(wanted.version) {
            return;
        }
        self.awaited = Some(wanted.version);
        self.checked.waiting = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            this.update(cx, |this, cx| {
                this.check_now(this.wanted(), cx);
                cx.notify();
            })
            .ok();
        }));
    }

    fn wanted(&self) -> Wanted {
        Wanted {
            version: self.reading.borrow().version,
            yaml: self.config.yaml_version,
            marks: self.config.marks.clone(),
            schema: self.schema(),
        }
    }

    fn check_now(&mut self, wanted: Wanted, cx: &mut Context<Self>) {
        let schema = wanted.schema.clone();
        let reading = self.reading.borrow();
        let text = reading.text.as_str();
        let offsets = Offsets::new(text);
        let read = match self.config.language {
            _ if text.len() > LARGE_DOCUMENT => None,
            CodeLanguage::Json => Some(document::read_json(text)),
            CodeLanguage::Yaml => Some(document::read_yaml(text, self.config.yaml_version)),
            _ => None,
        };
        let mut placed = Vec::new();
        let mut lines = Vec::new();
        for mark in &self.config.marks {
            let Some(range) = find_place(&mark.place, text, &offsets, read.as_ref()) else {
                continue;
            };
            if let MarkPlace::Line(line) = mark.place {
                lines.push((line - 1, mark.tone));
            }
            placed.push(Placed {
                range,
                tone: mark.tone,
                message: mark.message.clone(),
                underline: !matches!(mark.place, MarkPlace::Line(_)),
                at: match &mark.place {
                    MarkPlace::Path(at) => Some(at.clone()),
                    _ => None,
                },
            });
        }
        if let (Some(schema), Some(read)) = (&schema, &read) {
            let words = |id: &str, args: &[(&str, crate::Arg)]| phrase(cx, id, args).to_string();
            let language = if self.config.language == CodeLanguage::Json {
                "json"
            } else {
                "yaml"
            };
            let deferred = self.config.deferred.as_deref();
            for finding in check::findings(text, read, schema, language, &self.rules, &words, deferred) {
                placed.push(Placed {
                    range: finding.from..finding.to,
                    tone: finding.tone,
                    message: Some(finding.message.into()),
                    underline: true,
                    at: finding.at,
                });
            }
        }
        placed.sort_by_key(|one| (one.range.start, one.range.end));
        let problems: Rc<[CodeProblem]> = placed
            .iter()
            .filter_map(|one| {
                Some(CodeProblem {
                    line: offsets.line_of(one.range.start) + 1,
                    range: one.range.clone(),
                    tone: one.tone,
                    message: one.message.clone()?,
                    at: one.at.clone(),
                })
            })
            .collect();
        drop(reading);
        let mut dots: Vec<(usize, MarkTone)> = Vec::new();
        for problem in problems.iter() {
            match dots.last_mut().filter(|(line, _)| *line == problem.line - 1) {
                Some((_, tone)) if (problem.tone as u8) < (*tone as u8) => *tone = problem.tone,
                Some(_) => {}
                None => dots.push((problem.line - 1, problem.tone)),
            }
        }
        self.checks += 1;
        self.awaited = None;
        self.checked = Checked {
            wanted: Some(wanted),
            read,
            placed,
            lines,
            dots,
            waiting: None,
        };
        if problems != self.problems {
            self.problems = problems;
            cx.emit(CodeEditorEvent::Problems);
        }
    }

    /// What the document says under the pointer, shown once it rests there.
    fn point(&mut self, position: Option<Point<Pixels>>, window: &mut Window, cx: &mut Context<Self>) {
        let spot = position.and_then(|at| self.spot(at, cx));
        if self.said.as_ref().map(|said| said.spot) == spot {
            return;
        }
        let said = spot.and_then(|spot| self.about(spot, cx).map(|(at, parts)| (spot, at, parts)));
        if self.said.as_ref().is_some_and(|said| said.shown) {
            cx.notify();
        }
        // moving inside what is already said changes nothing
        if let (Some(old), Some((spot, at, parts))) = (&mut self.said, &said)
            && old.at == *at
            && old.parts == *parts
        {
            old.spot = *spot;
            return;
        }
        self.said = said.map(|(spot, at, parts)| Said {
            spot,
            at,
            parts,
            shown: false,
            _wait: cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(HOVER).await;
                this.update(cx, |this, cx| {
                    if let Some(said) = &mut this.said {
                        said.shown = true;
                    }
                    cx.notify();
                })
                .ok();
            }),
        });
    }

    fn spot(&self, position: Point<Pixels>, cx: &App) -> Option<Spot> {
        if !self.frame.get().contains(&position) {
            return None;
        }
        let editor = self.editor.read(cx);
        let hit = editor.hit_test(position)?;
        match hit.area {
            InputHitArea::Text { offset, .. } => {
                let text = &self.reading.borrow().text;
                let next = text.get(offset..)?.chars().next().map_or(0, char::len_utf8);
                let before = text[..offset].chars().next_back().map_or(0, char::len_utf8);
                let around = |range: Range<usize>| {
                    let bounds = editor.range_to_bounds(&range);
                    bounds.is_some_and(|b| b.left() <= position.x && position.x < b.right())
                };
                if around(offset..offset + next) {
                    Some(Spot::Text(offset))
                } else {
                    around(offset - before..offset).then_some(Spot::Text(offset - before))
                }
            }
            InputHitArea::Gutter { column, .. } => (column == Some(GutterColumn::Icons)).then_some(Spot::Dot(hit.row?)),
            _ => None,
        }
    }

    fn about(&self, spot: Spot, cx: &App) -> Option<(usize, Vec<Tip>)> {
        let reading = self.reading.borrow();
        let text = reading.text.as_str();
        let mut parts = Vec::new();
        let problem = |one: &Placed| Some(Tip::Problem(one.tone, one.message.clone()?));
        let at = match spot {
            Spot::Dot(line) => {
                let offsets = Offsets::new(text);
                let here = self.checked.placed.iter();
                parts.extend(
                    here.filter(|one| offsets.line_of(one.range.start) == line)
                        .filter_map(problem),
                );
                offsets.line_start(line)
            }
            Spot::Text(at) => {
                let here = |one: &&Placed| one.range.start <= at && at < one.range.end.max(one.range.start + 1);
                let line = text[..at].rfind('\n').map_or(0, |end| end + 1);
                let mut from = at;
                for one in self.checked.placed.iter().filter(here) {
                    from = one.range.start.max(line);
                    parts.extend(problem(one));
                }
                if let (Some(schema), Some(read)) = (self.schema(), &self.checked.read)
                    && let Some((kind, description, key)) = complete::hover(&schema, read, at)
                {
                    from = key.0;
                    parts.push(Tip::Detail(kind.into()));
                    parts.extend(description.map(|words| Tip::Text(words.into())));
                }
                if let Some(describe) = &self.config.describe
                    && let Some((a, b)) = edit::word_at(text, at)
                    && let Some(words) = describe(&text[a..b], cx).filter(|words| !words.is_empty())
                {
                    from = a;
                    parts.push(Tip::Text(words));
                }
                from
            }
        };
        (!parts.is_empty()).then_some((at, parts))
    }

    /// Whether the user can follow the links of this text.
    fn follows(&self) -> bool {
        self.config.links.is_some()
            && self.config.language == CodeLanguage::Markdown
            && self.reading.borrow().text.len() <= LARGE_DOCUMENT
    }

    fn link_at(&self, position: Point<Pixels>, cx: &App) -> Option<WikiLink> {
        let Some(Spot::Text(at)) = self.spot(position, cx) else {
            return None;
        };
        let links = wiki_links_in(&self.reading.borrow().text);
        links.into_iter().find(|link| link.from <= at && at < link.to)
    }

    /// Takes the state of Mod, with the pointer at `position`, or outside of the editor.
    fn hold(&mut self, held: bool, position: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let held = held && self.follows();
        let on_link = held && position.is_some_and(|at| self.link_at(at, cx).is_some());
        if (self.held, self.on_link) != (held, on_link) {
            (self.held, self.on_link) = (held, on_link);
            cx.notify();
        }
    }

    fn follow(&self, event: &MouseDownEvent, cx: &mut Context<Self>) -> bool {
        if !event.modifiers.secondary(cx) || !self.follows() {
            return false;
        }
        let Some(link) = self.link_at(event.position, cx) else {
            return false;
        };
        cx.emit(CodeEditorEvent::Follow(MarkdownNote {
            note: link.target.into(),
            heading: link.heading.map(Into::into),
        }));
        true
    }

    /// Takes up the options the element was given this frame.
    fn apply(&mut self, config: Config, window: &mut Window, cx: &mut Context<Self>) {
        let old = std::mem::replace(&mut self.config, config);
        // an app may make its schema anew at each render: the same one is not read again
        if let (Some(before), Some(schema)) = (&old.schema, &mut self.config.schema)
            && !Rc::ptr_eq(before, schema)
            && before == schema
        {
            *schema = before.clone();
        }
        let new = &self.config;
        {
            let mut reading = self.reading.borrow_mut();
            let plugin = new.language.plugin(cx);
            let installed = match (&reading.plugin, &plugin) {
                (Some(old), Some(new)) => !old.is(new),
                (old, new) => old.is_some() != new.is_some(),
            };
            if installed || (reading.language, reading.color_brackets) != (new.language, new.bracket_colors) {
                reading.language = new.language;
                reading.plugin = plugin;
                reading.color_brackets = new.bracket_colors;
                reading.again();
                self.editor.update(cx, |editor, cx| {
                    let reading = self.reading.clone();
                    let factory = move |_: &str| Some(Box::new(Highlighter(reading.clone())) as Box<_>);
                    editor.set_highlighter_factory(Rc::new(factory), cx);
                });
            }
        }
        let read_only = new.read_only;
        let line = new.variant == CodeVariant::Line;
        let numbers = new.line_numbers && !line;
        self.editor.update(cx, |editor, cx| {
            editor.set_line_number(numbers, window, cx);
            editor.set_readonly(read_only, cx);
            if old.wrap != new.wrap {
                editor.set_soft_wrap(new.wrap, window, cx);
            }
            if old.folding != new.folding {
                editor.set_folding(new.folding && !line, window, cx);
            }
            if old.indent_guides != new.indent_guides {
                editor.set_indent_guides(new.indent_guides, window, cx);
            }
            if old.active_line != new.active_line {
                editor.set_active_line_only_when_focused(new.active_line != ActiveLine::Always, window, cx);
            }
            if old.placeholder != new.placeholder {
                editor.set_placeholder(new.placeholder.clone(), window, cx);
            }
            editor.set_accessibility(
                InputAccessibility::new(Some(Role::MultilineTextInput)).with_label(Some(new.label.clone())),
            );
        });
        self.check(cx);
        self.count_matches();
    }

    /// Hands the editor under this one the inks and what is drawn with the text.
    fn dress(&mut self, focused: bool, ground: Hsla, t: &Tokens, cx: &mut Context<Self>) {
        let base = |key: &str| t.paint(&format!("code-editor.base.{key}"));
        let clear = gpui::transparent_black();
        let active = match self.config.active_line {
            ActiveLine::Off => None,
            ActiveLine::Focused => base("focus.activeLine").ground.filter(|_| focused),
            ActiveLine::Always => base("always.activeLine").ground,
        };
        let style = InputEditorStyle {
            foreground: base("rest.text").ink.unwrap_or(t.color("foreground")),
            muted_foreground: base("rest.placeholder").ink.unwrap_or(t.color("muted-foreground")),
            border: base("rest.indentGuide").rule.unwrap_or(t.color("border")),
            selection: base("rest.selection").ground.unwrap_or(clear),
            caret: t.color("foreground"),
            highlight_styles: Inks::of(t),
            editor_active_line: Some(active.unwrap_or(clear)),
            editor_gutter_background: Some(ground),
            // drawn beside the text instead: the editor under this one shows them on hover alone
            fold_icon_renderer: Some(Rc::new(|_, _| gpui::Empty.into_any_element())),
            ..Default::default()
        };
        let reading = self.reading.borrow();
        let editor = self.editor.read(cx);

        let selected = editor.selected_range();
        let look = base("focus.matchingBracket");
        let caret = (focused && selected.is_empty()).then_some(editor.cursor());
        let brackets = (reading.version, caret, look);
        let brackets = (self.drawn.brackets.1.as_ref() != Some(&brackets)).then(|| {
            let pair = caret.and_then(|caret| edit::matching_bracket(&reading.text, &reading.tokens, caret));
            let mut drawn = Vec::new();
            for at in pair.into_iter().flat_map(|(a, b)| [a, b]) {
                let here = RangeDecoration::new(at..at + 1);
                drawn.extend(
                    look.ground
                        .map(|color| here.clone().with_style(RangeDecorationStyle::Fill).with_color(color)),
                );
                drawn.extend(look.ring.map(|(color, _)| here.with_color(color)));
            }
            (drawn, brackets)
        });

        let find = self.find.as_ref().filter(|find| find.shown);
        let looks = ["rest", "selected"].map(|state| base(&format!("{state}.searchMatch")).ground.unwrap_or(clear));
        let matches = (find.and_then(|find| find.counted.clone()), selected.clone(), looks);
        let matches = (self.drawn.matches.1.as_ref() != Some(&matches)).then(|| {
            let found = find.iter().flat_map(|find| &find.matches);
            let drawn = found.map(|&(from, to)| {
                RangeDecoration::new(from..to)
                    .with_style(RangeDecorationStyle::Fill)
                    .with_color(looks[usize::from((from, to) == (selected.start, selected.end))])
            });
            (drawn.collect::<Vec<_>>(), matches)
        });

        let line = |color, wavy| HighlightStyle {
            underline: Some(UnderlineStyle {
                thickness: px(1.0),
                color,
                wavy,
            }),
            ..Default::default()
        };
        let marks: Vec<_> = MarkTone::ALL
            .map(|tone| base(&format!("{}.rangeMark", tone.key())).mark)
            .into();
        let held = self.held && self.follows();
        let underlines = (self.checks, held, marks);
        let underlines = (self.drawn.underlines.1.as_ref() != Some(&underlines)).then(|| {
            let placed = self.checked.placed.iter();
            let placed = placed.filter(|one| one.underline && !one.range.is_empty());
            let mut drawn: Vec<_> = placed
                .map(|one| TextDecoration::new(one.range.clone(), line(underlines.2[one.tone as usize], true)))
                .collect();
            if held {
                let links = wiki_links_in(&reading.text).into_iter();
                drawn.extend(links.map(|link| TextDecoration::new(link.from..link.to, line(None, false))));
            }
            (drawn, underlines)
        });

        let faces = (reading.version, t.weight(Weight::Semibold));
        let faces = (self.drawn.faces.1 != Some(faces)).then(|| {
            let drawn = reading.tokens.iter().filter_map(|token| {
                let style = match token.kind {
                    CodeTag::Heading | CodeTag::Strong => HighlightStyle {
                        font_weight: Some(FontWeight(faces.1)),
                        ..Default::default()
                    },
                    CodeTag::Emphasis => HighlightStyle {
                        font_style: Some(FontStyle::Italic),
                        ..Default::default()
                    },
                    _ => return None,
                };
                Some(TextDecoration::new(token.from..token.to, style))
            });
            (drawn.collect::<Vec<_>>(), faces)
        });

        let grounds = MarkTone::ALL.map(|tone| base(&format!("{}.lineMark", tone.key())).ground);
        let lines = self.checked.lines.iter();
        let washes = Washes {
            lines: lines
                .filter_map(|(line, tone)| Some((*line, grounds[*tone as usize]?)))
                .collect(),
            dots: self.has_dots(),
        };
        drop(reading);

        let drawn = &mut self.drawn;
        if let Some((decorations, from)) = brackets {
            drawn.brackets.0.set(decorations, cx);
            drawn.brackets.1 = Some(from);
        }
        if let Some((decorations, from)) = matches {
            drawn.matches.0.set(decorations, cx);
            drawn.matches.1 = Some(from);
        }
        if let Some((decorations, from)) = underlines {
            drawn.underlines.0.set(decorations, cx);
            drawn.underlines.1 = Some(from);
        }
        if let Some((decorations, from)) = faces {
            drawn.faces.0.set(decorations, cx);
            drawn.faces.1 = Some(from);
        }
        if *drawn.washes.1 != washes {
            drawn.washes.1 = Rc::new(washes);
            drawn.washes.0.set_provider(drawn.washes.1.clone(), cx);
        }
        let folds = drawn.ground != Some(ground);
        drawn.ground = Some(ground);
        let placeholder = base("rest.foldPlaceholder");
        self.editor.update(cx, |editor, cx| {
            editor.set_editor_style(style);
            if folds {
                editor.set_fold_placeholder_renderer(
                    Some(Rc::new(move |_| {
                        row()
                            .mx(px(4.0))
                            .px(px(6.0))
                            .rounded(px(3.0))
                            .paint(placeholder)
                            .cursor_pointer()
                            .child("…")
                            .into_any_element()
                    })),
                    cx,
                );
            }
        });
    }

    /// Whether the gutter keeps a column for dots: while anything is checked or said.
    fn has_dots(&self) -> bool {
        self.config.line_numbers
            && (self.config.schema.is_some()
                || self.named.found.is_some()
                || self.config.marks.iter().any(|mark| mark.message.is_some()))
    }
}

/// Where a place stands in a text, none for one that is not there.
fn find_place(place: &MarkPlace, text: &str, offsets: &Offsets, read: Option<&ReadDocument>) -> Option<Range<usize>> {
    let line_of = |line: usize| {
        let line = line.checked_sub(1).filter(|line| *line < offsets.lines())?;
        let from = offsets.line_start(line);
        Some(from..offsets.line_end(text, line).max(from))
    };
    match place {
        MarkPlace::Line(line) => line_of(*line),
        MarkPlace::Columns { line, from, to } => {
            let line = line_of(*line)?;
            let words = &text[line.clone()];
            let column = |at: usize| {
                let at = words.char_indices().nth(at.saturating_sub(1));
                line.start + at.map_or(words.len(), |(at, _)| at)
            };
            Some(column(*from)..column(*to).max(column(*from)))
        }
        MarkPlace::Range(range) => {
            let from = edit::floor_char(text, range.start);
            Some(from..edit::floor_char(text, range.end).max(from))
        }
        MarkPlace::Path(at) => check::path_range(read?, at).map(|(from, to)| from..to),
    }
}

/// Code to edit, or to read with `read_only`.
#[derive(IntoElement)]
pub struct CodeEditor {
    state: Entity<CodeEditorState>,
    config: Config,
}

macro_rules! options {
    ($($(#[$doc:meta])* $name:ident: $type:ty;)*) => {
        $($(#[$doc])* pub fn $name(mut self, $name: $type) -> Self {
            self.config.$name = $name;
            self
        })*
    };
}

impl CodeEditor {
    /// `label` is the accessible name of the editor.
    pub fn new(state: &Entity<CodeEditorState>, label: impl Into<SharedString>) -> Self {
        Self {
            state: state.clone(),
            config: Config {
                label: label.into(),
                ..Default::default()
            },
        }
    }

    options! {
        language: CodeLanguage;
        variant: CodeVariant;
        size: CodeSize;
        read_only: bool;
        line_numbers: bool;
        active_line: ActiveLine;
        /// Long lines go on below instead of past the edge.
        wrap: bool;
        marks: Vec<CodeMark>;
        /// Whether the language's own words, jq's built-ins, are offered beside the app's.
        language_words: bool;
        /// As which version of YAML a plain `yes` or `010` is read.
        yaml_version: YamlVersion;
        /// Mod+F opens a bar to find and replace, and Mod+Alt+G one that goes to a line.
        search: bool;
        folding: bool;
        /// Brackets colored by how deep they stand.
        bracket_colors: bool;
        indent_guides: bool;
        invalid: bool;
    }

    pub fn placeholder(mut self, words: impl Into<SharedString>) -> Self {
        self.config.placeholder = words.into();
        self
    }

    /// The app's words for the editor's own bars, by their English text, such as `Find` or `replace all`.
    pub fn phrases<A: Into<SharedString>, B: Into<SharedString>>(
        mut self,
        words: impl IntoIterator<Item = (A, B)>,
    ) -> Self {
        let words = words.into_iter().map(|(english, own)| (english.into(), own.into()));
        self.config.phrases = Rc::new(words.collect());
        self
    }

    /// The maximum height of a field. A field with more text scrolls.
    pub fn max_height(mut self, height: impl Into<Pixels>) -> Self {
        self.config.max_height = Some(height.into());
        self
    }

    /// Makes a field as high as its container, for any length of text. The text scrolls inside it.
    pub fn fill(mut self) -> Self {
        self.config.fill = true;
        self
    }

    /// The app's own words, which the editor suggests while the user types.
    pub fn completions(mut self, words: impl Into<Rc<[CodeCompletion]>>) -> Self {
        self.config.completions = words.into();
        self
    }

    /// The app's own words, from a function. It is called with the word that the user types and the text before it on
    /// its line.
    pub fn complete(mut self, words: impl Fn(&str, &str) -> Vec<CodeCompletion> + 'static) -> Self {
        self.config.complete = Some(Rc::new(words));
        self
    }

    /// The description of a word, which shows when the pointer stays on it.
    pub fn describe(mut self, words: impl Fn(&str, &App) -> Option<SharedString> + 'static) -> Self {
        self.config.describe = Some(Rc::new(words));
        self
    }

    /// The names that a Markdown `[[link]]` can go to. The editor suggests them while the user types a link. A
    /// `detail`, such as the folder of a note, separates two notes with the same name.
    ///
    /// With links, also an empty list, a click with Mod held (Cmd on a Mac, Ctrl elsewhere) follows the link:
    /// the state emits [`CodeEditorEvent::Follow`].
    pub fn links(mut self, names: impl Into<Rc<[CodeCompletion]>>) -> Self {
        self.config.links = Some(names.into());
        self
    }

    /// The JSON Schema for the check and the suggestions in a JSON or YAML document.
    pub fn schema(mut self, schema: impl Into<Option<Rc<Value>>>) -> Self {
        self.config.schema = schema.into();
        self
    }

    /// The values that the schema check ignores and leaves to the app, such as an expression that gets its value later.
    pub fn deferred(mut self, deferred: impl Fn(&Value) -> bool + 'static) -> Self {
        self.config.deferred = Some(Rc::new(deferred));
        self
    }

    /// Finds, by its address, the schema that a document names itself.
    pub fn resolve_schema(mut self, resolve: impl Fn(&str, &mut App) -> Task<Option<Rc<Value>>> + 'static) -> Self {
        self.config.resolve = Some(Rc::new(resolve));
        self
    }
}

/// The size and line of the text in the code face.
fn spec(size: CodeSize, t: &Tokens) -> TextSpec {
    let mut spec = t.role(match size {
        CodeSize::Sm => TextRole::Xs,
        CodeSize::Md => TextRole::Sm,
        CodeSize::Lg => TextRole::Base,
    });
    if size == CodeSize::Md {
        spec.line_height = t.length("leading-code").as_f32();
    }
    spec.size *= t.mono_scale(spec.size);
    spec
}

impl RenderOnce for CodeEditor {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let state = self.state;
        let config = self.config.clone();
        state.update(cx, |state, cx| state.apply(self.config, window, cx));
        let handle = state.focus_handle(cx);
        let focused = handle.is_focused(window);

        let line = config.variant == CodeVariant::Line;
        let pane = config.variant == CodeVariant::Pane;
        let fills = pane || (config.fill && !line);
        let text = spec(config.size, &t);
        let control = t.target(t.density("control"));
        let pad = if line {
            ((control - px(text.line_height)) / 2.0 - px(1.0)).max(px(0.0))
        } else {
            PAD
        };
        let paint = t.paint(&format!(
            "code-editor.base.{}.box",
            match (config.invalid, focused, config.read_only) {
                (true, true, _) => "invalid+focus",
                (true, false, _) => "invalid",
                (_, true, _) => "focus",
                (_, _, true) => "readOnly",
                _ => "rest",
            }
        ));
        let radius = if pane { px(0.0) } else { t.radius("control") };
        let background = t.color("background");
        let ground = background
            .blend(paint.ground.filter(|_| !pane).unwrap_or(background))
            .blend(t.color("editor-ground"));
        state.update(cx, |state, cx| state.dress(focused, ground, &t, cx));

        let this = state.read(cx);
        let on_link = this.on_link;
        let editor = this.editor.clone();
        let numbers = Numbers {
            lines: editor.read(cx).text().lines_len(),
            ink: t
                .paint("code-editor.base.rest.gutter")
                .ink
                .unwrap_or(t.color("muted-foreground")),
            active: t
                .paint(match (config.active_line, focused) {
                    (ActiveLine::Always, _) => "code-editor.base.always.gutter",
                    (ActiveLine::Focused, true) => "code-editor.base.focus.gutter",
                    _ => "code-editor.base.rest.gutter",
                })
                .ink
                .unwrap_or(t.color("foreground")),
        };
        let frame = this.frame.clone();
        let origin = frame.get().origin;
        let laid = this.height.clone();
        let place = |at: usize| {
            let bounds = editor.read(cx).range_to_bounds(&(at..at))?;
            let here = bounds.origin - origin;
            Some(
                div()
                    .absolute()
                    .left(here.x)
                    .top(here.y)
                    .w(px(1.0))
                    .h(bounds.size.height),
            )
        };
        let offered = this.open.as_ref().and_then(|open| {
            let typed = this.reading.borrow().text.get(open.from..open.caret)?.to_owned();
            // the list's own icon and padding stand before its words
            let place = place(open.from)?;
            let list = popup::list(&state, &open.shown, typed, open.chosen, &open.scroll, &t);
            Some(
                attach(place)
                    .place(Place::new(Side::Bottom, Align::Start).gap(px(2.0)))
                    .popup(move |_, _, _| list),
            )
        });
        let said = this.said.as_ref().filter(|said| said.shown && this.open.is_none());
        let said = said.and_then(|said| {
            let tip = popup::tip(&said.parts, &t);
            let side = match said.parts.first() {
                Some(Tip::Problem(..)) => Side::Bottom,
                _ => Side::Top,
            };
            Some(
                attach(place(said.at)?)
                    .place(Place::new(side, Align::Start).gap(px(2.0)))
                    .popup(move |_, _, _| tip),
            )
        });
        let dotted = this.has_dots();
        let grounds = MarkTone::ALL.map(|tone| t.paint(&format!("code-editor.base.{}.lintDot", tone.key())).ground);
        let dots = this.checked.dots.iter().filter(|_| dotted);
        let dots: Vec<(usize, Hsla)> = dots
            .filter_map(|(line, tone)| Some((*line, grounds[*tone as usize]?)))
            .collect();

        let folds: Vec<usize> = if config.folding && !line {
            let reading = this.reading.borrow();
            let mut folds: Vec<usize> = reading.folds.iter().map(|fold| fold.line).collect();
            folds.dedup();
            folds
        } else {
            Vec::new()
        };
        let bar = find::bar(&state, &t, window, cx);
        let line_bar = line::bar(&state, &t, window, cx);
        let fold_ink = ["rest", "hover"].map(|state| {
            let paint = t.paint(&format!("code-editor.base.{state}.foldGutter"));
            paint.ink.unwrap_or(t.color("muted-foreground"))
        });
        // the text is laid out by now, so what stands beside it can be placed
        let beside = gpui::canvas(
            {
                let (editor, state, laid) = (editor.clone(), state.clone(), laid.clone());
                move |bounds, window, cx| {
                    frame.set(bounds);
                    if state.read(cx).aim.is_some() {
                        let state = state.clone();
                        window.defer(cx, move |_, cx| state.update(cx, |state, cx| state.take_aim(cx)));
                    }
                    let tall = laid_out(editor.read(cx));
                    if (tall - laid.get()).abs() > px(0.5) {
                        laid.set(tall);
                        window.defer(cx, move |_, cx| state.update(cx, |_, cx| cx.notify()));
                    }
                    let marks = beside(
                        editor.read(cx),
                        &dots,
                        dotted,
                        &folds,
                        fold_ink,
                        window.mouse_position(),
                    );
                    window.with_content_mask(Some(ContentMask { bounds }), |window| {
                        marks
                            .into_iter()
                            .map(|(center, side, mut mark)| {
                                let origin = center - gpui::point(side / 2.0, side / 2.0);
                                mark.prepaint_as_root(origin, gpui::size(side, side).into(), window, cx);
                                mark
                            })
                            .collect::<Vec<_>>()
                    })
                }
            },
            |bounds, marks, window, cx| {
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    for mut mark in marks {
                        mark.paint(window, cx);
                    }
                });
            },
        )
        .absolute()
        .inset_0();

        let rows = numbers.lines.max(1);
        let tall = if laid.get() > px(0.0) {
            laid.get()
        } else {
            px(rows as f32 * text.line_height)
        };
        editor.update(cx, |editor, _| {
            editor.set_editor_paddings(gpui::Edges {
                top: pad,
                bottom: pad,
                left: px(0.0),
                right: px(0.0),
            });
        });
        let area = div()
            .relative()
            .flex()
            .flex_col()
            .when(fills, |el| el.flex_1().min_h_0())
            .when(!fills, |el| {
                let height = tall + pad * 2.0;
                let least = if line { control - px(2.0) } else { px(94.0) };
                let most = config.max_height.unwrap_or(px(f32::MAX));
                el.flex_none().h(height.max(least).min(most.max(least)))
            })
            .font_family(crate::assets::EDITOR)
            .text_size(px(text.size))
            .line_height(px(text.line_height))
            .child(Editor::new(&editor).with_line_number_renderer(numbers))
            .child(beside)
            .children(offered)
            .children(said);

        col()
            .relative()
            .w_full()
            .min_w_0()
            .when(fills, |el| el.h_full().min_h_0())
            .paint(paint)
            .when(!pane, |el| el.border_1().rounded(radius))
            .when(pane, |el| el.bg(t.color("background")))
            .child(
                // the editor's ground washes the frame's own
                div()
                    .absolute()
                    .inset_0()
                    .rounded((radius - px(1.0)).max(px(0.0)))
                    .bg(t.color("editor-ground")),
            )
            .children(bar)
            .child(area)
            .children(line_bar)
            .when_some(paint.ring.filter(|_| !pane), |el, (color, width)| {
                el.child(ring(
                    crate::Outline {
                        color,
                        width,
                        offset: px(0.0),
                    },
                    radius,
                    px(1.0),
                ))
            })
            .child(probe(config.label.clone()))
            .capture_action({
                let state = state.clone();
                move |_: &MoveDown, _, cx| {
                    if state.read(cx).open.is_some() {
                        cx.stop_propagation();
                        state.update(cx, |state, cx| state.choose(1, cx));
                    }
                }
            })
            .capture_action({
                let state = state.clone();
                move |_: &MoveUp, _, cx| {
                    if state.read(cx).open.is_some() {
                        cx.stop_propagation();
                        state.update(cx, |state, cx| state.choose(-1, cx));
                    }
                }
            })
            .capture_action({
                let state = state.clone();
                move |_: &MovePageDown, _, cx| {
                    if state.read(cx).open.is_some() {
                        cx.stop_propagation();
                        state.update(cx, |state, cx| state.page(true, cx));
                    }
                }
            })
            .capture_action({
                let state = state.clone();
                move |_: &MovePageUp, _, cx| {
                    if state.read(cx).open.is_some() {
                        cx.stop_propagation();
                        state.update(cx, |state, cx| state.page(false, cx));
                    }
                }
            })
            .capture_action({
                let state = state.clone();
                move |enter: &Enter, window, cx| {
                    let this = state.read(cx);
                    if !this.editor.focus_handle(cx).is_focused(window) {
                        return;
                    }
                    if enter.secondary || (this.open.is_none() && this.config.variant == CodeVariant::Line) {
                        cx.stop_propagation();
                        state.update(cx, |_, cx| cx.emit(CodeEditorEvent::Run));
                    } else if let Some(chosen) = this.open.as_ref().map(|open| open.chosen) {
                        cx.stop_propagation();
                        state.update(cx, |state, cx| state.accept(chosen, window, cx));
                    }
                }
            })
            .capture_action({
                let state = state.clone();
                move |_: &Escape, window, cx| {
                    let typing = state.focus_handle(cx).is_focused(window);
                    let taken = state.update(cx, |state, cx| {
                        (typing && state.escape(cx)) || state.close_line(window, cx)
                    });
                    if taken {
                        cx.stop_propagation();
                    } else if state.read(cx).finding() {
                        cx.stop_propagation();
                        state.update(cx, |state, cx| state.close_search(window, cx));
                    }
                }
            })
            .capture_action({
                let state = state.clone();
                move |_: &IndentInline, window, cx| {
                    let typing = state.focus_handle(cx).is_focused(window);
                    if typing && state.update(cx, |state, cx| state.tab(false, window, cx)) {
                        cx.stop_propagation();
                    }
                }
            })
            .capture_action({
                let state = state.clone();
                move |_: &OutdentInline, window, cx| {
                    let typing = state.focus_handle(cx).is_focused(window);
                    if typing && state.update(cx, |state, cx| state.tab(true, window, cx)) {
                        cx.stop_propagation();
                    }
                }
            })
            .capture_action({
                let state = state.clone();
                move |_: &Undo, window, cx| {
                    if state.focus_handle(cx).is_focused(window) && state.read(cx).shared.is_some() {
                        cx.stop_propagation();
                        state.update(cx, |state, cx| state.step_shared(true, window, cx));
                    }
                }
            })
            .capture_action({
                let state = state.clone();
                move |_: &Redo, window, cx| {
                    if state.focus_handle(cx).is_focused(window) && state.read(cx).shared.is_some() {
                        cx.stop_propagation();
                        state.update(cx, |state, cx| state.step_shared(false, window, cx));
                    }
                }
            })
            .capture_action({
                let state = state.clone();
                move |_: &Search, window, cx| {
                    if state.read(cx).config.search {
                        cx.stop_propagation();
                        state.update(cx, |state, cx| state.open_search(window, cx));
                    }
                }
            })
            .capture_action({
                let state = state.clone();
                // Mod+., which the editor under this one gives to code actions
                move |_: &ToggleCodeActions, _, cx| {
                    cx.stop_propagation();
                    if state.read(cx).config.folding {
                        state.update(cx, |state, cx| state.fold(true, cx));
                    }
                }
            })
            .capture_key_down({
                let state = state.clone();
                move |event, window, cx| {
                    if state.update(cx, |state, cx| state.key(event, window, cx)) {
                        cx.stop_propagation();
                    }
                }
            })
            .on_modifiers_changed({
                let state = state.clone();
                move |event, window, cx| {
                    let held = event.modifiers.secondary(cx);
                    let at = window.mouse_position();
                    state.update(cx, |state, cx| state.hold(held, Some(at), cx));
                }
            })
            .capture_any_mouse_down({
                let state = state.clone();
                move |event, _, cx| {
                    if event.button == MouseButton::Left && state.update(cx, |state, cx| state.follow(event, cx)) {
                        cx.stop_propagation();
                    }
                }
            })
            .id(("code-editor", state.entity_id()))
            .role(Role::Group)
            .when(!line && !config.read_only, |el| {
                el.aria_description(word(cx, "codeEditor.leave"))
            })
            .on_mouse_move({
                let state = state.clone();
                move |event, window, cx| {
                    // a key event goes only to the element with the focus
                    let held = event.modifiers.secondary(cx);
                    state.update(cx, |state, cx| {
                        state.hold(held, Some(event.position), cx);
                        state.point(Some(event.position), window, cx);
                    });
                }
            })
            .on_hover(move |over, window, cx| {
                if !over {
                    state.update(cx, |state, cx| {
                        state.hold(false, None, cx);
                        state.point(None, window, cx);
                    });
                }
            })
            // after the text, whose own pointer is the one for typing
            .when(on_link, |el| {
                let hand = canvas(
                    |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                    |_, hitbox, window, _| window.set_cursor_style(CursorStyle::PointingHand, &hitbox),
                );
                el.child(hand.absolute().inset_0()).child(probe("follow the link"))
            })
    }
}

/// The dots and the fold marks beside the lines in sight: where each centers and how large it is.
fn beside(
    editor: &EditorState,
    dots: &[(usize, Hsla)],
    dotted: bool,
    folds: &[usize],
    fold_ink: [Hsla; 2],
    pointer: Point<Pixels>,
) -> Vec<(Point<Pixels>, Pixels, AnyElement)> {
    let seen = editor.visible_row_range().unwrap_or_default();
    let height = editor.line_height().unwrap_or_default();
    let column = height * 0.8;
    let center = |line: usize, before: Pixels| {
        let start = editor.text().line_start_offset(line);
        let text = editor.range_to_bounds(&(start..start))?.left() - editor.scroll_offset().x;
        let top = editor.row_bounds(line)?.top();
        Some(gpui::point(text - AFTER_GUTTER - before, top + height / 2.0))
    };
    let marked = dots
        .iter()
        .filter(|(line, _)| seen.contains(line))
        .filter_map(|(line, color)| {
            let dot = crate::dot(px(8.0), *color).into_any_element();
            Some((center(*line, column / 2.0)?, px(8.0), dot))
        });
    let folded = folds.iter().filter(|line| seen.contains(line)).filter_map(|&line| {
        let before = if dotted { column } else { px(0.0) };
        let at = center(line, before + px(9.0))?;
        let shut = seen.contains(&(line + 1)) && editor.row_bounds(line + 1).is_none();
        let over = Bounds::centered_at(at, gpui::size(px(18.0), height)).contains(&pointer);
        let icon = if shut {
            icons::CHEVRON_RIGHT
        } else {
            icons::CHEVRON_DOWN
        };
        let mark = icon.size(px(14.0)).ink(fold_ink[usize::from(over)]);
        Some((at, px(14.0), mark.into_any_element()))
    });
    marked.chain(folded).collect()
}

/// How tall the lines are that the editor laid out, folded ones gone and wrapped ones whole.
fn laid_out(editor: &EditorState) -> Pixels {
    let seen = editor.visible_row_range().unwrap_or_default();
    let last = seen.rev().find_map(|line| editor.row_bounds(line));
    match (editor.row_bounds(0), last) {
        (Some(first), Some(last)) => last.bottom() - first.top(),
        _ => px(editor.content_height_f64() as f32),
    }
}
