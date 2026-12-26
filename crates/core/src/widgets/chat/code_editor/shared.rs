//! One document that the user edits in two or more code editors at the same time. An example is a pane and the window
//! that it opens in.

use std::ops::Range;
use std::time::{Duration, Instant};

use gpui::{App, Context, EventEmitter, SharedString};

/// Keys typed within this of each other are undone as one.
const PAUSE: Duration = Duration::from_millis(500);

/// A document for more than one editor. Make the editors with
/// [`CodeEditorState::shared`](super::CodeEditorState::shared). Text that the user types in one of them shows in all,
/// and they have one undo history. Each editor keeps its own caret and selection.
pub struct SharedDocument {
    text: SharedString,
    /// What the editor used last has selected, where the next one opens.
    selection: Range<usize>,
    undone: Vec<Step>,
    done: Vec<Step>,
    /// When the last edit was made, while the next may still join it.
    last: Option<Instant>,
}

/// The event for a change of the text of a [`SharedDocument`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharedDocumentChange;

impl EventEmitter<SharedDocumentChange> for SharedDocument {}

/// One span put in another's place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Edit {
    pub at: usize,
    gone: String,
    pub come: String,
}

/// What one undo takes back.
struct Step {
    edits: Vec<Edit>,
    before: Range<usize>,
    after: Range<usize>,
}

impl Edit {
    /// The one edit that makes `from` into `to`, between their common start and common end.
    pub fn between(from: &str, to: &str) -> Option<Self> {
        if from == to {
            return None;
        }
        let same = |(a, b): &(u8, u8)| a == b;
        let mut start = from.bytes().zip(to.bytes()).take_while(same).count();
        while !from.is_char_boundary(start) || !to.is_char_boundary(start) {
            start -= 1;
        }
        let (a, b) = (&from[start..], &to[start..]);
        let mut end = a.bytes().rev().zip(b.bytes().rev()).take_while(same).count();
        while !a.is_char_boundary(a.len() - end) || !b.is_char_boundary(b.len() - end) {
            end -= 1;
        }
        Some(Self {
            at: start,
            gone: a[..a.len() - end].to_owned(),
            come: b[..b.len() - end].to_owned(),
        })
    }

    /// What it takes away from the text before it.
    pub fn range(&self) -> Range<usize> {
        self.at..self.at + self.gone.len()
    }

    /// Where a place in the text before it stands after it.
    pub fn moved(&self, place: usize) -> usize {
        let range = self.range();
        if place <= range.start {
            place
        } else if place < range.end {
            range.start + self.come.len()
        } else {
            place - self.gone.len() + self.come.len()
        }
    }

    fn undoing(&self) -> Self {
        Self {
            at: self.at,
            gone: self.come.clone(),
            come: self.gone.clone(),
        }
    }

    fn put(&self, text: &mut String) {
        text.replace_range(self.range(), &self.come);
    }

    /// Typed or deleted by hand right where `last` ended, and no line begun: undone with it.
    fn goes_on(&self, last: &Self) -> bool {
        let by_hand = self.come.chars().count() <= 2 && !self.come.contains('\n');
        by_hand && self.at <= last.at + last.come.len() && self.range().end >= last.at
    }
}

impl SharedDocument {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            selection: 0..0,
            undone: Vec::new(),
            done: Vec::new(),
            last: None,
        }
    }

    pub fn text(&self) -> SharedString {
        self.text.clone()
    }

    /// Replaces the text and removes the undo history, as for a file that is read again.
    pub fn set_text(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let text = text.into();
        let Some(edit) = Edit::between(&self.text, &text) else {
            return;
        };
        self.select_through(&edit);
        self.text = text;
        self.done.clear();
        self.undone.clear();
        self.last = None;
        cx.emit(SharedDocumentChange);
        cx.notify();
    }

    /// Replaces the text as one edit that the user can undo. Use it for a form or a graph that writes its own change
    /// back into the text. Only the part that is different changes, so the carets in other places stay. If `join` is
    /// true, the edit can join the edit directly before it, as typed keys do.
    pub fn replace(&mut self, text: &str, join: bool, cx: &mut Context<Self>) {
        let Some(edit) = Edit::between(&self.text, text) else {
            return;
        };
        if !join {
            self.last = None;
        }
        let after = edit.moved(self.selection.start)..edit.moved(self.selection.end);
        self.keep(edit, after, join, cx);
        if !join {
            self.last = None;
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// Undoes the last edit from any of the editors. Returns false if there is none.
    pub fn undo(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(step) = self.done.pop() else { return false };
        let mut text = self.text.to_string();
        for edit in step.edits.iter().rev() {
            edit.undoing().put(&mut text);
        }
        self.settle(text, step.before.clone(), cx);
        self.undone.push(step);
        true
    }

    /// Does the last undone edit again. Returns false if there is none.
    pub fn redo(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(step) = self.undone.pop() else { return false };
        let mut text = self.text.to_string();
        for edit in &step.edits {
            edit.put(&mut text);
        }
        self.settle(text, step.after.clone(), cx);
        self.done.push(step);
        true
    }

    fn settle(&mut self, text: String, selection: Range<usize>, cx: &mut Context<Self>) {
        self.text = text.into();
        self.selection = selection;
        self.last = None;
        cx.emit(SharedDocumentChange);
        cx.notify();
    }

    fn select_through(&mut self, edit: &Edit) {
        self.selection = edit.moved(self.selection.start)..edit.moved(self.selection.end);
    }

    pub(super) fn selection(&self) -> Range<usize> {
        self.selection.clone()
    }

    /// The caret was put elsewhere: what is typed there is a step of its own.
    pub(super) fn select(&mut self, selection: Range<usize>) {
        if self.selection != selection {
            self.selection = selection;
            self.last = None;
        }
    }

    /// One of its editors has another text now.
    pub(super) fn edited(&mut self, text: &str, selection: Range<usize>, cx: &mut Context<Self>) {
        if let Some(edit) = Edit::between(&self.text, text) {
            self.keep(edit, selection, false, cx);
        }
    }

    /// Makes an edit and keeps it to undo, in the last step where it goes on from it or `joins`.
    fn keep(&mut self, edit: Edit, after: Range<usize>, joins: bool, cx: &mut Context<Self>) {
        let now = now(cx);
        let mut text = self.text.to_string();
        edit.put(&mut text);
        self.text = text.into();
        let soon = self.last.is_some_and(|last| now.duration_since(last) < PAUSE);
        let step = self.done.last_mut().filter(|_| soon);
        let step = step.filter(|step| joins || step.edits.last().is_some_and(|last| edit.goes_on(last)));
        match step {
            Some(step) => {
                step.edits.push(edit);
                step.after = after.clone();
            }
            None => self.done.push(Step {
                edits: vec![edit],
                before: self.selection.clone(),
                after: after.clone(),
            }),
        }
        self.undone.clear();
        self.selection = after;
        self.last = Some(now);
        cx.emit(SharedDocumentChange);
        cx.notify();
    }
}

fn now(cx: &App) -> Instant {
    cx.background_executor().now()
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext as _, Entity, TestAppContext};

    use super::*;

    #[test]
    fn an_edit_is_the_span_that_differs() {
        let edit = Edit::between("port: 80", "port: 8080").unwrap();
        assert_eq!((edit.range(), edit.come.as_str()), (8..8, "80"));
        // letters of two bytes that share their first are whole
        let edit = Edit::between("å", "ä").unwrap();
        assert_eq!((edit.range(), edit.come.as_str()), (0..2, "ä"));
        assert_eq!(Edit::between("same", "same"), None);
        let edit = Edit::between("a long word", "a word").unwrap();
        assert_eq!((edit.moved(1), edit.moved(4), edit.moved(11)), (1, 2, 6));
    }

    fn typed(doc: &Entity<SharedDocument>, text: &str, cx: &mut TestAppContext) {
        doc.update(cx, |doc, cx| doc.edited(text, text.len()..text.len(), cx));
    }

    #[gpui::test]
    fn a_word_typed_is_undone_as_one(cx: &mut TestAppContext) {
        let doc = cx.new(|_| SharedDocument::new(""));
        for text in ["h", "ha", "har"] {
            typed(&doc, text, cx);
        }
        cx.executor().advance_clock(Duration::from_secs(1));
        typed(&doc, "harb", cx);
        typed(&doc, "harb\n  ", cx);
        doc.update(cx, |doc, cx| {
            let mut back = || {
                assert!(doc.undo(cx));
                doc.text()
            };
            assert_eq!([back(), back(), back()], ["harb", "har", ""]);
            assert!(!doc.can_undo() && !doc.undo(cx));
            assert!(doc.redo(cx) && doc.text() == "har" && doc.selection() == (3..3));
        });
        typed(&doc, "hard", cx);
        doc.read_with(cx, |doc, _| assert!(!doc.can_redo()));
    }

    #[gpui::test]
    fn an_apps_edit_is_a_step_of_its_own(cx: &mut TestAppContext) {
        let doc = cx.new(|_| SharedDocument::new("a: 1"));
        typed(&doc, "a: 12", cx);
        doc.update(cx, |doc, cx| doc.replace("a: 123", false, cx));
        typed(&doc, "a: 1234", cx);
        doc.update(cx, |doc, cx| {
            doc.undo(cx);
            assert_eq!(doc.text(), "a: 123");
            doc.undo(cx);
            assert_eq!(doc.text(), "a: 12");
            doc.set_text("b: 1", cx);
            assert!(!doc.can_undo() && !doc.can_redo());
        });
    }
}
