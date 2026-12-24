//! The app's state: the workspace, the documents open on it, and what stands open over the page.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{Context, Entity, SharedString, Task, Window, prelude::*};
use sokkel_gpui::{InputEvent, InputState, LogLevel, SharedDocument, Toast, ToastKind, desktop, now};
use tidevann_shared::backend::LATENCY;
use tidevann_shared::{Demo, Frame};

use crate::backend::{Backend, Kept, tab_path};
use crate::desk::Desk;
use crate::model::{FileKind, Prefs, Project, Run, WorkFile, bad_name, kind_of, stem};
use crate::sql::Table;
use crate::tables::tables_with;

pub type Hand = tidevann_shared::Hand<Studio>;

/// What a dialog asks.
#[derive(Clone, Debug, PartialEq)]
pub enum Asking {
    New {
        project: Project,
        kind: FileKind,
    },
    Delete {
        id: String,
    },
    /// Tabs with changes not saved, about to close.
    Close {
        ids: Vec<String>,
    },
}

pub struct Question {
    pub asking: Asking,
    pub name: Entity<InputState>,
}

pub struct Studio {
    pub frame: Frame,
    pub backend: Backend,
    /// The document each open file is edited in, by the file's id, kept until its tab closes.
    docs: Vec<(String, Entity<SharedDocument>)>,
    /// The editors of the file shown, and what is chosen beside them.
    pub desk: Option<Desk>,
    pub question: Option<Question>,
    /// The window was asked to close over changes not saved.
    pub leaving: bool,
    /// The palette that opens a file by its name shows.
    pub switching: bool,
    /// What keeps the rail's rows.
    pub filter: Entity<InputState>,
    pub run_search: Entity<InputState>,
    pub table_search: Entity<InputState>,
    pub log_search: Entity<InputState>,
    /// The levels of a run's log that are hidden.
    pub log_hidden: Vec<LogLevel>,
    /// The step chosen on a run's page.
    pub chosen: Option<SharedString>,
    pub saved_at: Option<i64>,
    /// The tables a query reads, the studio's own runs among them; none until they are asked for
    /// again.
    tables: RefCell<Option<Rc<Vec<Table>>>>,
    /// The moment the runs have come to.
    reached: i64,
    stepping: Option<Task<()>>,
}

impl Demo for Studio {
    const NAME: &'static str = "studio";
    const THEMES: &'static [&'static str] = &["tidevann", "steel", "terminal", "paper"];
    type Kept = Kept;

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let app = cx.weak_entity();
        desktop::before_closing(window, cx, move |_, cx| {
            let asks = app.update(cx, |app, cx| {
                app.leaving = !app.dirty(cx).is_empty();
                cx.notify();
                app.leaving
            });
            !asks.unwrap_or(false)
        });
        Self {
            frame: Frame::new("editor", window, cx),
            backend: Backend::seeded(),
            docs: Vec::new(),
            desk: None,
            question: None,
            leaving: false,
            switching: false,
            filter: Frame::input(window, cx),
            run_search: Frame::input(window, cx),
            table_search: Frame::input(window, cx),
            log_search: Frame::input(window, cx),
            log_hidden: Vec::new(),
            chosen: None,
            saved_at: None,
            tables: RefCell::default(),
            reached: 0,
            stepping: None,
        }
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn kept(&self) -> Kept {
        self.backend.kept()
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, _: &mut Context<Self>) {
        self.backend.restore(kept);
    }

    fn go(&mut self, path: &str) {
        let before = self.frame.path.clone();
        self.frame.go(path);
        if self.frame.path == before {
            return;
        }
        self.chosen = None;
    }

    fn reset_section(&mut self, section: &str, cx: &mut Context<Self>) {
        if section == "editor" {
            let prefs = &mut self.backend.prefs;
            *prefs = Prefs {
                tabs: std::mem::take(&mut prefs.tabs),
                active: prefs.active.take(),
                pipeline_view: prefs.pipeline_view,
                ..Prefs::default()
            };
            cx.notify();
        }
    }
}

impl Studio {
    pub fn set_prefs(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Prefs)) {
        change(&mut self.backend.prefs);
        cx.notify();
    }

    /// Settles where the address leads before it is drawn: the first page to the tab last shown, and
    /// a file or a table to a tab of its own.
    pub fn arrive(&mut self) {
        if self.frame.page().is_empty()
            && let Some(active) = self.backend.prefs.active.clone()
        {
            self.frame.path = tab_path(&active).split('/').map(str::to_owned).collect();
        }
        if let Some(tab) = self.tab().filter(|tab| self.has_tab(tab)) {
            self.backend.show(&tab);
        }
    }

    /// The tab the address names: a file's id, or `table:<name>`.
    pub fn tab(&self) -> Option<String> {
        let named = self.frame.path.get(1)?;
        match self.frame.page() {
            "file" => Some(named.clone()),
            "table" => Some(format!("table:{named}")),
            _ => None,
        }
    }

    pub fn has_tab(&self, tab: &str) -> bool {
        match tab.strip_prefix("table:") {
            Some(name) => self.tables().iter().any(|table| table.name == name),
            None => self.backend.file(tab).is_some(),
        }
    }

    /// The file shown.
    pub fn file(&self) -> Option<&WorkFile> {
        self.backend.file(&self.tab()?)
    }

    /// Where a new file goes beside the one shown.
    pub fn beside(&self) -> Asking {
        match self.file() {
            Some(file) => Asking::New {
                project: file.project,
                kind: file.kind,
            },
            None => Asking::New {
                project: Project::Harbor,
                kind: FileKind::Pipeline,
            },
        }
    }

    pub fn open(&mut self, tab: &str) {
        self.go(&tab_path(tab));
    }

    pub fn tables(&self) -> Rc<Vec<Table>> {
        let mut tables = self.tables.borrow_mut();
        tables
            .get_or_insert_with(|| Rc::new(tables_with(&self.backend.runs)))
            .clone()
    }

    /// The document a file is edited in, made from its saved text the first time.
    pub fn doc(&mut self, id: &str, cx: &mut Context<Self>) -> Option<Entity<SharedDocument>> {
        if let Some((_, doc)) = self.docs.iter().find(|(one, _)| one == id) {
            return Some(doc.clone());
        }
        let text = self.backend.file(id)?.text.clone();
        let doc = cx.new(|_| SharedDocument::new(text));
        cx.observe(&doc, |_, _, cx| cx.notify()).detach();
        self.docs.push((id.to_owned(), doc.clone()));
        Some(doc)
    }

    /// The files whose document holds changes not saved.
    pub fn dirty(&self, cx: &gpui::App) -> Vec<String> {
        let changed = |id: &str, doc: &Entity<SharedDocument>| {
            let file = self.backend.file(id);
            file.is_some_and(|file| file.text != doc.read(cx).text().as_ref())
        };
        let dirty = self.docs.iter().filter(|(id, doc)| changed(id, doc));
        dirty.map(|(id, _)| id.clone()).collect()
    }

    pub fn save(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some((_, doc)) = self.docs.iter().find(|(one, _)| one == id) else {
            return;
        };
        let (text, at) = (doc.read(cx).text(), now(cx));
        let saved = self.backend.save(id, &text, at).map_err(Into::into);
        if self.frame.follow(saved, cx).is_some() {
            self.saved_at = Some(at + LATENCY as i64);
        }
        cx.notify();
    }

    pub fn save_all(&mut self, cx: &mut Context<Self>) {
        for id in self.dirty(cx) {
            self.save(&id, cx);
        }
    }

    /// Puts a file's document back to what was saved.
    pub fn revert(&mut self, id: &str, cx: &mut Context<Self>) {
        let doc = self.docs.iter().find(|(one, _)| one == id);
        if let Some(((_, doc), file)) = doc.zip(self.backend.file(id)) {
            let text = file.text.clone();
            doc.update(cx, |doc, cx| doc.set_text(text, cx));
        }
    }

    /// Closes tabs, asking first about those with changes not saved.
    pub fn close(&mut self, ids: &[String], window: &mut Window, cx: &mut Context<Self>) {
        let dirty = self.dirty(cx);
        if ids.iter().any(|id| dirty.contains(id)) {
            self.ask(Asking::Close { ids: ids.to_vec() }, window, cx);
        } else {
            self.close_now(ids);
        }
        cx.notify();
    }

    /// Closes tabs as they are, dropping their changes, and shows the tab in the shown one's place.
    pub fn close_now(&mut self, ids: &[String]) {
        self.docs.retain(|(id, _)| !ids.contains(id));
        if self.desk.as_ref().is_some_and(|desk| ids.contains(&desk.id)) {
            self.desk = None;
        }
        if let Some(next) = self.backend.close(ids) {
            self.go(&next);
        }
    }

    pub fn ask(&mut self, asking: Asking, window: &mut Window, cx: &mut Context<Self>) {
        let name = Frame::input(window, cx);
        cx.subscribe_in(&name, window, |app, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                app.answer(window, cx);
            }
        })
        .detach();
        self.question = Some(Question { asking, name });
        cx.notify();
    }

    /// The names taken among a project's files of one kind.
    pub fn taken(&self, project: Project, kind: FileKind, but: Option<&str>) -> Vec<&str> {
        let files = self.backend.files.iter();
        files
            .filter(|file| file.project == project && file.kind == kind && Some(file.id.as_str()) != but)
            .map(|file| stem(&file.name, kind))
            .collect()
    }

    /// Renames a file as its row was given, its extension kept, or says why not.
    pub fn rename(&mut self, id: &str, typed: &str) -> Result<(), SharedString> {
        let Some(file) = self.backend.file(id) else {
            return Err("That file is gone.".into());
        };
        let name = typed.strip_suffix(kind_of(file.kind).extension).unwrap_or(typed);
        if name == stem(&file.name, file.kind) {
            return Ok(());
        }
        if let Some(why) = bad_name(name, &self.taken(file.project, file.kind, Some(id))) {
            return Err(why.into());
        }
        let name = name.trim().to_owned();
        self.backend.rename_file(id, &name);
        Ok(())
    }

    /// Now, or the moment the runs have come to where the clock is held.
    pub fn moment(&self, cx: &gpui::App) -> i64 {
        now(cx).max(self.reached)
    }

    /// Runs a pipeline from its document as it stands.
    pub fn run(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> Option<Run> {
        let text = self.doc(id, cx)?.read(cx).text();
        let started = self.backend.run(id, &text, self.moment(cx));
        self.step_on(cx);
        started
            .map_err(|why| {
                Toast::new("The run did not start")
                    .kind(ToastKind::Error)
                    .description(why)
                    .show(window, cx);
            })
            .ok()
    }

    pub fn cancel(&mut self, run: &str, cx: &mut Context<Self>) {
        self.backend.cancel(run, self.moment(cx));
        self.step_on(cx);
    }

    /// Waits for the next moment a run moves at, moves it, and waits again.
    fn step_on(&mut self, cx: &mut Context<Self>) {
        *self.tables.get_mut() = None;
        cx.notify();
        self.stepping = self.backend.next_due().map(|due| {
            let wait = Duration::from_millis(due.saturating_sub(self.moment(cx)).max(0) as u64);
            cx.spawn(async move |app, cx| {
                cx.background_executor().timer(wait).await;
                app.update(cx, |app, cx| {
                    app.reached = due;
                    app.backend.tick(due);
                    app.step_on(cx);
                })
                .ok();
            })
        });
    }
}
