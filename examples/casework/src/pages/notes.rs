//! A case's notes in markdown: the list of them, and one written beside its preview, its
//! `[[links]]` completed from the case's entities and notes and opening them.

use std::rc::Rc;
use std::time::Duration;

use gpui::{Context, Entity as State, SharedString, Task, Window, div, prelude::*, px};
use sokkel_gpui::wiki_links::wiki_links_in;
use sokkel_gpui::{
    Button, Cell, CodeCompletion, CodeEditor, CodeEditorEvent, CodeEditorState, CodeLanguage, CodeVariant, Column,
    CompletionKind, EditPreview, EditPreviewView, InlineEdit, MarkdownNote, MarkdownScale, MarkdownView, PageHeader,
    Segment, Segmented, ShellPage, Sort, StackPlace, Table, Toast, icons, now, tokens,
};
use tidevann_shared::Demo as _;

use super::{strong, two_lines};
use crate::app::{Casework, Hand};
use crate::desk::CaseView;
use crate::dialogs::Asked;
use crate::format::Clock;
use crate::model::{ME, Note};

/// How long typing rests before a note is kept.
const KEEP_AFTER: Duration = Duration::from_millis(600);

const VIEWS: [(EditPreviewView, &str); 3] = [
    (EditPreviewView::Both, "Both"),
    (EditPreviewView::Edit, "Markdown"),
    (EditPreviewView::Preview, "Preview"),
];

/// A note while it is written.
pub struct Writing {
    note: SharedString,
    editor: State<CodeEditorState>,
    /// What was typed since it was kept, and when.
    draft: Option<(SharedString, i64)>,
    view: EditPreviewView,
    keeping: Task<()>,
}

impl Writing {
    fn new(note: &Note, window: &mut Window, cx: &mut Context<Casework>) -> Self {
        let editor = cx.new(|cx| CodeEditorState::new(note.body.clone(), window, cx));
        let case = note.case.clone();
        cx.subscribe_in(&editor, window, move |app, editor, event, window, cx| match event {
            CodeEditorEvent::Change => {
                let text = editor.read(cx).text(cx);
                app.write(text, cx);
            }
            CodeEditorEvent::Follow(link) => app.follow(&case, &link.note, window, cx),
            _ => {}
        })
        .detach();
        Self {
            note: note.id.clone(),
            editor,
            draft: None,
            view: EditPreviewView::Both,
            keeping: Task::ready(()),
        }
    }
}

impl Casework {
    /// Takes what was typed, kept a moment after typing rests.
    fn write(&mut self, text: SharedString, cx: &mut Context<Self>) {
        let at = now(cx);
        let Some(writing) = &mut self.writing else { return };
        if self.desk.notes.get(&writing.note).is_some_and(|note| note.body == text) {
            writing.draft = None;
        } else {
            writing.draft = Some((text, at));
        }
        writing.keeping = cx.spawn(async move |app, cx| {
            cx.background_executor().timer(KEEP_AFTER).await;
            app.update(cx, |app, cx| {
                app.keep_note();
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    /// Keeps what was typed in the note that is open.
    pub fn keep_note(&mut self) {
        let Some(writing) = &mut self.writing else { return };
        if let Some((text, at)) = writing.draft.take() {
            let put = |note: &mut Note| {
                (note.body, note.updated) = (text, at);
                note.author = ME.into();
            };
            // a note deleted meanwhile has nothing left to keep
            let _ = self.desk.edit().notes.update(&writing.note, put);
        }
    }

    /// Opens what a `[[link]]` names, or says that nothing is called that.
    fn follow(&mut self, case: &str, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        match self.desk.view(case).and_then(|view| view.resolve(name)) {
            Some(path) => self.go(&path),
            None => {
                Toast::new(format!("Nothing in the case is called {name}"))
                    .description("Add it as an entity to link to it.")
                    .show(window, cx);
            }
        }
        cx.notify();
    }
}

/// What a note links to, each once, in the order it names them.
fn targets(note: &Note) -> String {
    let mut named: Vec<String> = Vec::new();
    for link in wiki_links_in(&note.body) {
        if !named.contains(&link.target) {
            named.push(link.target);
        }
    }
    match named.is_empty() {
        true => "Links to nothing yet".to_owned(),
        false => named.join(", "),
    }
}

/// The case's notes, the latest written first; a row opens its note.
pub fn list(view: &CaseView, hand: &Hand, cx: &mut Context<Casework>) -> ShellPage {
    let clock = Clock::read(cx);
    let case = view.row.id.clone();
    let new = Button::new("new", "New")
        .icon(icons::PLUS)
        .on_click(hand.press(move |app, window, cx| app.asked = Some(Asked::note(&case, window, cx))));
    let header = PageHeader::new("header", "Notes")
        .count(view.notes.len().to_string())
        .description("The analysts’ notes in markdown. A [[link]] names an entity or another note, and opens it.")
        .action(new);
    let columns = [
        Column::drawn("title", "Note", |note: &Note, window, cx| {
            let t = tokens(window, cx);
            Cell::element(two_lines(strong(&note.title, &t), targets(note), &t))
        })
        .share(px(224.0), 2.0)
        .always()
        .free_title()
        .sort(|note| note.title.clone()),
        Column::new("author", "Author", |note: &Note| note.author.clone())
            .width(px(112.0))
            .stack(StackPlace::Secondary)
            .sort(|note| note.author.clone()),
        Column::new("updated", "Written", move |note: &Note| clock.ago(note.updated))
            .width(px(112.0))
            .end()
            .stack(StackPlace::Secondary)
            .sort(|note| note.updated as f64),
    ];
    let table = Table::new("notes", "Notes", view.notes.clone(), |note| note.id.clone(), columns)
        .named(|note| note.title.clone())
        .auto_rows()
        .on_open(hand.hear(|app, note: &Note, _, _| app.go(&format!("cases/{}/notes/{}", note.case, note.id))))
        .default_sort(Sort::down("updated"))
        .search_by(|note| format!("{} {}", note.title, note.body))
        .empty("No note yet. New starts one.");
    ShellPage::new().child(header).child(table)
}

/// The names `[[` offers: every entity's and every other note's.
fn completions(view: &CaseView, note: &Note) -> Vec<CodeCompletion> {
    let named = |name: &SharedString, detail: &'static str| {
        CodeCompletion::new(name.clone())
            .kind(CompletionKind::Text)
            .detail(detail)
    };
    let entities = view.entities.iter().map(|row| named(&row.name, row.kind.word()));
    let notes = view.notes.iter().filter(|one| one.id != note.id);
    entities.chain(notes.map(|one| named(&one.title, "Note"))).collect()
}

/// One note, written in markdown beside its preview.
pub fn note(
    app: &mut Casework,
    view: &Rc<CaseView>,
    id: &SharedString,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Casework>,
) -> ShellPage {
    let Some(note) = view.note(id) else {
        let gone = PageHeader::new("header", "Not found").description("This note was deleted.");
        return ShellPage::new().child(gone);
    };
    if app.writing.as_ref().is_none_or(|writing| writing.note != *id) {
        app.writing = Some(Writing::new(note, window, cx));
    }
    let Some(writing) = &app.writing else {
        return ShellPage::new();
    };

    let renamed = id.clone();
    let title = InlineEdit::text(SharedString::from(format!("title-{id}")), "Title", note.title.clone())
        .title()
        .check(|title: &SharedString| title.trim().is_empty().then_some("Give the note a title."))
        .on_save(hand.hear(move |app, title: &SharedString, _, cx| {
            let at = now(cx);
            let put = |note: &mut Note| (note.title, note.updated) = (title.trim().to_owned().into(), at);
            app.change(|rows| rows.notes.update(&renamed, put), cx);
        }));
    let shown = VIEWS
        .iter()
        .find(|(view, _)| *view == writing.view)
        .map_or("", |(_, label)| label);
    let views = Segmented::new("view", "Show", VIEWS.map(|(_, label)| Segment::from(label)))
        .value(SharedString::from(shown))
        .on_change(hand.hear(|app, to: &SharedString, _, _| {
            let view = VIEWS.into_iter().find(|(_, label)| to == label);
            if let (Some(writing), Some((view, _))) = (&mut app.writing, view) {
                writing.view = view;
            }
        }));
    let deleted = id.clone();
    let delete = Button::new("delete", "Delete")
        .outline()
        .icon(icons::TRASH_2)
        .on_click(hand.press(move |app, _, _| app.asked = Some(Asked::DeleteNote(deleted.clone()))));
    let header = PageHeader::new("header", note.title.clone())
        .title_element(title)
        .description(format!(
            "By {}. Hold Cmd or Ctrl and click a [[link]] to open what it names.",
            note.author
        ))
        .action(views)
        .action(delete);

    let editor = CodeEditor::new(&writing.editor, format!("{} as markdown", note.title))
        .language(CodeLanguage::Markdown)
        .variant(CodeVariant::Pane)
        .links(completions(view, note))
        .wrap(app.prefs.wrap)
        .search(true)
        .placeholder("Write in markdown; [[ links to an entity or a note");
    let (known, case) = (view.clone(), view.row.id.clone());
    let page = MarkdownView::new(
        SharedString::from(format!("page-{id}")),
        writing.editor.read(cx).text(cx),
    )
    .scale(MarkdownScale::Document)
    .links(move |name| known.resolve(name).is_some())
    .on_open(hand.hear(move |app, link: &MarkdownNote, window, cx| app.follow(&case, &link.note, window, cx)));
    let both = EditPreview::new("casework-note", editor, page).view(writing.view);
    ShellPage::new()
        .fill()
        .child(header)
        .child(div().flex_1().min_h(px(384.0)).child(both))
}
