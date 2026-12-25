//! The pages, and what they draw alike.

pub mod cql;
pub mod fhirpath;
pub mod overview;
pub mod panel;
pub mod resource;
pub mod resources;
pub mod search;

use std::rc::Rc;

use gpui::{IntoElement, SharedString, div, prelude::*};
use sokkel_gpui::{
    CodeCompletion, CodeEditor, CodeMark, CodeSize, Column, CompletionKind, MarkPlace, MarkTone, PageState, PaneHeader,
    ReadOutcome, Table, col,
};

use crate::data::evaluate::Completion;
use crate::data::model::{Issue, Part, Severity};
use crate::ui::{Prefs, TextSize};

/// A head over what fills the rest.
fn pane(header: PaneHeader, content: impl IntoElement) -> gpui::Div {
    col()
        .size_full()
        .min_h_0()
        .child(header)
        .child(div().flex_1().min_h_0().child(content))
}

/// An editor dressed as the settings say.
fn dressed(editor: CodeEditor, prefs: &Prefs) -> CodeEditor {
    editor.line_numbers(prefs.line_numbers).size(match prefs.size {
        TextSize::Small => CodeSize::Sm,
        TextSize::Regular => CodeSize::Md,
    })
}

/// A list in a panel or a pane: rows without heads, a bar or a frame, each opening what it names.
fn list<R: 'static>(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    rows: impl Into<Rc<Vec<R>>>,
    key: impl Fn(&R) -> SharedString + 'static,
    columns: impl IntoIterator<Item = Column<R>>,
) -> Table<R> {
    Table::new(id, label, rows, key, columns)
        .list()
        .unframed()
        .bar(false)
        .no_heads()
        .fixed_columns()
        .min_width(None)
}

/// What stands for a resource the server does not hold.
fn missing(why: impl Into<SharedString>) -> PageState {
    PageState::failed("missing", why).outcome(ReadOutcome::Status(404))
}

/// A path as a JSON Pointer.
fn pointer(path: &[Part]) -> String {
    let parts = path.iter().map(|part| match part {
        Part::Name(name) => format!("/{}", name.replace('~', "~0").replace('/', "~1")),
        Part::Index(index) => format!("/{index}"),
    });
    parts.collect()
}

/// The server's findings as marks on the values they are about.
fn issue_marks(issues: &[Issue]) -> Vec<CodeMark> {
    let marks = issues.iter().map(|issue| {
        let place = match issue.path.as_deref() {
            None | Some([]) => MarkPlace::Line(1),
            Some(path) => MarkPlace::Path(pointer(path)),
        };
        let tone = match issue.severity {
            Severity::Error => MarkTone::Error,
            Severity::Warning => MarkTone::Warning,
            Severity::Information => MarkTone::Info,
        };
        CodeMark::new(place, tone).message(issue.message.clone())
    });
    marks.collect()
}

/// A word of the data's as the editor offers it.
fn offered(word: Completion) -> CodeCompletion {
    let kind = match word.kind {
        "function" => CompletionKind::Function,
        "keyword" => CompletionKind::Keyword,
        "variable" => CompletionKind::Variable,
        "type" => CompletionKind::Type,
        _ => CompletionKind::Property,
    };
    CodeCompletion {
        label: word.label.into(),
        kind,
        detail: word.detail.map(Into::into),
        info: word.docs.map(Into::into),
        apply: None,
    }
}
