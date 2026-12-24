//! The app's state: the vault, the note being written, and what stands open over the page.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{Context, Entity, SharedString, Task, Window, prelude::*};
use serde::{Deserialize, Serialize};
use sokkel_gpui::{
    CodeEditorEvent, CodeEditorState, Day, InputEvent, InputState, MarkdownNote, SearchChosen, Toast, ToastKind, now,
    today,
};
use tidevann_shared::{Demo, Frame};

use crate::backend::{Asking, Backend, Follow, NewNote, Notice, Placing, SAVE_AFTER, TabClosed};
use crate::model::{Folder, Note, Prefs};
use crate::vault::{ROOT, Vault};

pub type Hand = tidevann_shared::Hand<Notes>;

/// What is kept for the next start; no notes while they are as the demo started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    prefs: Prefs,
    vault: Option<(Vec<Folder>, Vec<Note>)>,
}

/// The question being asked in a dialog, and what is answered so far.
pub struct Question {
    pub asking: Asking,
    pub name: Entity<InputState>,
    /// Why the app refused the name last given.
    pub refused: Option<SharedString>,
    /// The folder picked to move into, by its row's id.
    pub into: SharedString,
}

pub struct Notes {
    pub frame: Frame,
    pub backend: Backend,
    /// The editor of each note open, with its own undo and its own place.
    editors: HashMap<String, Entity<CodeEditorState>>,
    /// The heading the note shown was opened at.
    pub heading: Option<SharedString>,
    pub question: Option<Question>,
    /// What keeps the rail's rows.
    pub filter: Entity<InputState>,
    pub quick_add: Entity<InputState>,
    /// The search page's words, and the choices made among what it found.
    pub query: Entity<InputState>,
    pub chosen: SearchChosen,
    /// The words the address asks the search page for, until it has them.
    pub asked: Option<String>,
    /// The palette that opens a note by its name shows.
    pub switching: bool,
    /// On a narrow window the panel beside a note is a sheet, opened for a moment.
    pub sheet: bool,
    pub panel_tab: SharedString,
    /// The graph shows the notes around the open one alone.
    pub around: bool,
    /// The graph shows the notes linked to and not made yet.
    pub missing: bool,
    pub template: Entity<CodeEditorState>,
    saving: Option<Task<()>>,
    keeping: Option<Task<()>>,
}

impl Demo for Notes {
    const NAME: &'static str = "notes";
    const THEMES: &'static [&'static str] = &["tidevann", "paper", "contrast", "ocean"];
    type Kept = Kept;

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let backend = Backend::seeded(now(cx), today(cx));
        let query = Frame::input(window, cx);
        cx.subscribe(&query, |app, query, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                app.searched(&query.read(cx).value());
            }
        })
        .detach();
        Self {
            template: Self::template_editor(&backend.prefs.template, window, cx),
            frame: Frame::new("editor", window, cx),
            backend,
            editors: HashMap::new(),
            heading: None,
            question: None,
            filter: Frame::input(window, cx),
            quick_add: Frame::input(window, cx),
            query,
            chosen: SearchChosen::default(),
            asked: None,
            switching: false,
            sheet: false,
            panel_tab: "links".into(),
            around: false,
            missing: true,
            saving: None,
            keeping: None,
        }
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn kept(&self) -> Kept {
        let vault = self.vault();
        Kept {
            prefs: self.backend.prefs.clone(),
            vault: self
                .backend
                .changed()
                .then(|| (vault.folders.clone(), vault.notes.clone())),
        }
    }

    fn restore(&mut self, kept: Kept, window: &mut Window, cx: &mut Context<Self>) {
        self.template = Self::template_editor(&kept.prefs.template, window, cx);
        self.backend.restore(kept.vault, kept.prefs);
    }

    fn go(&mut self, path: &str) {
        self.frame.go(path);
        if self.frame.settings.is_some() {
            return;
        }
        (self.sheet, self.heading) = (false, None);
        match self.frame.page() {
            "note" => {
                if let Some(id) = self.note().map(|note| note.id.clone()) {
                    self.backend.show(&id);
                }
            }
            "search" => self.asked = Some(self.rest()),
            _ => {}
        }
    }

    fn reset_section(&mut self, section: &str, cx: &mut Context<Self>) {
        let fresh = Prefs::default();
        self.set_prefs(cx, |prefs| match section {
            "editor" => {
                (prefs.font_size, prefs.wrap, prefs.line_numbers) = (fresh.font_size, fresh.wrap, fresh.line_numbers);
                (prefs.default_view, prefs.properties) = (fresh.default_view, fresh.properties);
            }
            "daily" => (prefs.daily_folder, prefs.template) = (fresh.daily_folder, fresh.template),
            "vault" => prefs.order = fresh.order,
            _ => {}
        });
        self.keeping = None;
    }
}

impl Notes {
    pub fn vault(&self) -> &Rc<Vault> {
        self.backend.vault()
    }

    /// What follows the page in the address: a note's id, a tag, the words searched for.
    pub fn rest(&self) -> String {
        self.frame.path.get(1..).unwrap_or_default().join("/")
    }

    /// The note the address names, while its page is shown.
    pub fn note(&self) -> Option<&Note> {
        let shown = self.frame.page() == "note";
        shown.then(|| self.vault().note(&self.rest())).flatten()
    }

    /// The folder a new note goes into beside the one shown.
    pub fn beside(&self) -> Option<String> {
        self.note().and_then(|note| note.folder.clone())
    }

    pub fn set_prefs(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Prefs)) {
        change(&mut self.backend.prefs);
        cx.notify();
    }

    /// Goes to a note, at a heading if given.
    pub fn open(&mut self, id: &str, heading: Option<SharedString>) {
        self.go(&format!("note/{id}"));
        self.heading = heading;
    }

    /// The editor of a note, holding what the note now says.
    pub fn editor(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> Entity<CodeEditorState> {
        let body = self.backend.body_of(id);
        if let Some(editor) = self.editors.get(id).cloned() {
            // a rename or a link made from another note writes in it too
            if editor.read(cx).text(cx) != body {
                editor.update(cx, |editor, cx| editor.set_text(body, window, cx));
            }
            return editor;
        }
        let editor = cx.new(|cx| CodeEditorState::new(body, window, cx));
        let note = id.to_owned();
        cx.subscribe_in(&editor, window, move |app, editor, event, window, cx| match event {
            CodeEditorEvent::Change => {
                let text = editor.read(cx).text(cx);
                app.edit(&note, &text, cx);
            }
            CodeEditorEvent::Follow(link) => app.follow(link, Some(&note), window, cx),
            _ => {}
        })
        .detach();
        self.editors.insert(id.to_owned(), editor.clone());
        editor
    }

    /// Takes what was typed, saved a moment after typing stops.
    fn edit(&mut self, id: &str, text: &str, cx: &mut Context<Self>) {
        if self.backend.body_of(id) == text {
            return;
        }
        self.backend.edit(id, text);
        self.saving = Some(cx.spawn(async move |app, cx| {
            let wait = Duration::from_millis(SAVE_AFTER);
            cx.background_executor().timer(wait).await;
            app.update(cx, |app, cx| app.save(cx)).ok();
        }));
        cx.notify();
    }

    /// Saves what is typed now.
    pub fn save(&mut self, cx: &mut Context<Self>) {
        self.backend.flush(None, now(cx));
        self.saving = None;
        cx.notify();
    }

    fn template_editor(template: &str, window: &mut Window, cx: &mut Context<Self>) -> Entity<CodeEditorState> {
        let editor = cx.new(|cx| CodeEditorState::new(template.to_owned(), window, cx));
        cx.subscribe_in(&editor, window, |app, editor, event, _, cx| {
            let text = editor.read(cx).text(cx);
            if !matches!(event, CodeEditorEvent::Change) || app.backend.prefs.template == text.as_ref() {
                return;
            }
            // kept a moment after typing stops
            app.keeping = Some(cx.spawn(async move |app, cx| {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                app.update(cx, |app, cx| {
                    app.keeping = None;
                    app.set_prefs(cx, |prefs| prefs.template = text.to_string());
                })
                .ok();
            }));
        })
        .detach();
        editor
    }

    /// The template's editor, following what the settings are put back to.
    pub fn template(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<CodeEditorState> {
        let kept = self.backend.prefs.template.clone();
        if self.keeping.is_none() && self.template.read(cx).text(cx) != kept {
            self.template.update(cx, |editor, cx| editor.set_text(kept, window, cx));
        }
        self.template.clone()
    }

    /// The search page's address follows its words.
    fn searched(&mut self, words: &str) {
        if self.frame.page() == "search" {
            let words = words.trim();
            self.frame.path = [Some("search"), Some(words).filter(|words| !words.is_empty())]
                .into_iter()
                .flatten()
                .map(str::to_owned)
                .collect();
        }
    }

    /// Follows a link from the note `from`: to its note, or to asking to make it.
    pub fn follow(&mut self, link: &MarkdownNote, from: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        match self.backend.follow(&link.note, from) {
            Follow::Open { id } => self.open(&id, link.heading.clone()),
            Follow::Create { title, folder } => self.ask(Asking::Create { title, folder }, window, cx),
        }
        cx.notify();
    }

    pub fn ask(&mut self, asking: Asking, window: &mut Window, cx: &mut Context<Self>) {
        let vault = self.vault();
        let start = match &asking {
            Asking::NewFolder { .. } => "New folder".to_owned(),
            Asking::RenameNote { id } => vault.note(id).map(|note| note.title.clone()).unwrap_or_default(),
            Asking::RenameFolder { id } => vault.folder(id).map(|folder| folder.name.clone()).unwrap_or_default(),
            _ => String::new(),
        };
        let now = match &asking {
            Asking::MoveNote { id } => vault.note(id).and_then(|note| note.folder.clone()),
            Asking::MoveFolder { id } => vault.folder(id).and_then(|folder| folder.parent.clone()),
            _ => None,
        };
        let name = Frame::input(window, cx);
        name.update(cx, |name, cx| name.set_value(start, window, cx));
        cx.subscribe_in(&name, window, |app, _, event, window, cx| match event {
            InputEvent::Change => {
                if let Some(question) = &mut app.question {
                    question.refused = None;
                }
                cx.notify();
            }
            InputEvent::PressEnter { .. } => app.answer(window, cx),
            _ => {}
        })
        .detach();
        self.question = Some(Question {
            asking,
            name,
            refused: None,
            into: now.map_or(ROOT.into(), Into::into),
        });
        cx.notify();
    }

    pub fn tell(&self, notice: Notice, window: &mut Window, cx: &mut Context<Self>) {
        let toast = Toast::new(notice.title);
        let toast = if notice.success {
            toast.kind(ToastKind::Success)
        } else {
            toast
        };
        match notice.description {
            Some(words) => toast.description(words),
            None => toast,
        }
        .show(window, cx);
    }

    pub fn refuse(&self, title: &str, why: String, window: &mut Window, cx: &mut Context<Self>) {
        Toast::new(title.to_owned())
            .kind(ToastKind::Error)
            .description(why)
            .show(window, cx);
    }

    /// Makes a note named `title` and goes to it.
    pub fn make(&mut self, title: &str, folder: Option<String>, cx: &mut Context<Self>) {
        let fields = NewNote {
            title: Some(title.to_owned()),
            folder,
            ..NewNote::default()
        };
        let note = self.backend.create_note(fields, now(cx));
        self.open(&note.id, None);
    }

    /// A note without a name yet, opened and asked for one.
    pub fn new_note(&mut self, folder: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let fields = NewNote {
            folder,
            ..NewNote::default()
        };
        let id = self.backend.create_note(fields, now(cx)).id;
        self.open(&id, None);
        self.ask(Asking::RenameNote { id }, window, cx);
    }

    pub fn open_day(&mut self, day: Day, window: &mut Window, cx: &mut Context<Self>) {
        let (id, made) = self.backend.open_day(day, now(cx));
        if let Some(notice) = made {
            self.tell(notice, window, cx);
        }
        self.open(&id, None);
    }

    /// Renames a note and every link to it, or says why not.
    pub fn rename_note(
        &mut self,
        id: &str,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), SharedString> {
        let count = self.backend.rename_note(id, name, now(cx))?;
        if count > 0 {
            let linking = if count == 1 {
                "note linking to it now says"
            } else {
                "notes linking to it now say"
            };
            let words = format!("{count} {linking} {}.", name.trim());
            self.tell(Notice::success("Renamed", Some(words)), window, cx);
        }
        cx.notify();
        Ok(())
    }

    /// Moves a note or a folder into a folder, at a place among those there or after them.
    pub fn place(
        &mut self,
        what: Placing,
        id: &str,
        into: Option<&str>,
        at: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let moved = match (at, what) {
            (Some(at), _) => self.backend.place(what, id, into, at),
            (None, Placing::Note) => self.backend.move_note(id, into).map(Some),
            (None, Placing::Folder) => self.backend.move_folder(id, into).map(Some),
        };
        match moved {
            Ok(Some(notice)) => self.tell(notice, window, cx),
            Ok(None) => {}
            Err(why) => self.refuse("Not moved", why, window, cx),
        }
        cx.notify();
    }

    pub fn close_tab(&mut self, id: &str, cx: &mut Context<Self>) {
        let closed = self.backend.close_tab(id, now(cx));
        self.closed(id, closed);
    }

    /// Shows the next tab where the note shown went.
    fn closed(&mut self, id: &str, closed: TabClosed) {
        self.editors.remove(id);
        if let TabClosed::Active { next } = closed
            && self.frame.page() == "note"
        {
            match next {
                Some(next) => self.open(&next, None),
                None => self.go("notes"),
            }
        }
    }

    pub fn close_every_tab(&mut self, cx: &mut Context<Self>) {
        self.save(cx);
        self.editors.clear();
        self.set_prefs(cx, |prefs| (prefs.tabs, prefs.active) = (Vec::new(), None));
    }

    pub fn delete_note(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (notice, closed) = self.backend.delete_note(id, now(cx));
        self.closed(id, closed);
        self.tell(notice, window, cx);
    }

    pub fn delete_folder(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (notice, closed) = self.backend.delete_folder(id, now(cx));
        let vault = self.vault().clone();
        self.editors.retain(|id, _| vault.note(id).is_some());
        self.closed("", closed);
        self.tell(notice, window, cx);
    }
}
