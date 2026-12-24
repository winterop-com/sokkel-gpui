//! The app's state: the desk, the page shown and what stands open on it, and the collectors, which
//! take the source longest waiting on each run.

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Context, Entity, SharedString, Window};
use serde::{Deserialize, Serialize};
use sokkel_gpui::files::save_file;
use sokkel_gpui::{InputEvent, InputState, SearchChosen, StatusLook, Toast, ToastKind, now, set_statuses, zone};
use tidevann_shared::backend::Answer;
use tidevann_shared::{Demo, Frame};

use crate::desk::{self, CaseView, Desk, Rows};
use crate::dialogs::Asked;
use crate::model::{Case, CaseStatus, Event, Prefs};
use crate::pages::notes::Writing;
use crate::pages::{Beside, Open};

pub type Hand = tidevann_shared::Hand<Casework>;

/// How long after the workbench opens, or the collectors start again, the first of them runs.
const FIRST_RUN: i64 = 5_000;

/// The sections of a case that open one of their rows by its id.
const WITH_ITEMS: [&str; 5] = ["entities", "evidence", "map", "notes", "report"];

/// What is kept for the next start.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    prefs: Prefs,
    desk: desk::Kept,
}

/// The page an address names.
pub enum Place {
    Cases,
    Search,
    /// A section of a case, the case's own overview without a name.
    Case(Rc<CaseView>, &'static str),
    Nowhere,
}

pub struct Casework {
    pub frame: Frame,
    pub desk: Desk,
    pub prefs: Prefs,
    /// The state of the page shown and of the panel beside it, each new as another one opens.
    pub open: Open,
    pub beside: Beside,
    /// The pages `open` and `beside` are the state of.
    mounted: (String, String),
    /// The note being written.
    pub writing: Option<Writing>,
    /// The dialog that stands open.
    pub asked: Option<Asked>,
    /// The search page's words, and the choices made among what it found.
    pub query: Entity<InputState>,
    pub chosen: SearchChosen,
    /// The words the address asks the search page for, until it has them.
    pub searched: Option<String>,
    /// When a collector runs next.
    next_run: Option<i64>,
}

impl Demo for Casework {
    const NAME: &'static str = "casework";
    const THEMES: &'static [&'static str] = &["tidevann", "paper", "steel", "contrast"];
    type Kept = Kept;

    fn init(cx: &mut App) {
        let looks = CaseStatus::ALL.map(|status| (status.key(), StatusLook::new(status.word(), status.color())));
        set_statuses(cx, looks);
    }

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = Frame::input(window, cx);
        cx.subscribe(&query, |app, query, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                app.follow_search(&query.read(cx).value());
            }
        })
        .detach();
        Self {
            frame: Frame::new("collectors", window, cx),
            desk: Desk::new(now(cx), &zone(cx)),
            prefs: Prefs::default(),
            open: Open::default(),
            beside: Beside::default(),
            mounted: Default::default(),
            writing: None,
            asked: None,
            query,
            chosen: SearchChosen::default(),
            searched: None,
            next_run: None,
        }
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn kept(&self) -> Kept {
        Kept {
            prefs: self.prefs.clone(),
            desk: self.desk.kept(),
        }
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, _: &mut Context<Self>) {
        self.prefs = kept.prefs;
        self.desk.restore(kept.desk);
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = now(cx);
        // times are said to the minute
        if (at / 1000) % 10 == 0 {
            cx.notify();
        }
        if !self.prefs.collecting {
            self.next_run = None;
            return;
        }
        let next = *self.next_run.get_or_insert(at + FIRST_RUN);
        if at < next {
            return;
        }
        self.next_run = Some(at + i64::from(self.prefs.every) * 1000);
        if let Some(source) = self.desk.due() {
            self.run(&source, window, cx);
        }
    }

    fn go(&mut self, path: &str) {
        self.keep_note();
        self.frame.go(path);
        if self.frame.settings.is_none() && self.frame.page() == "search" {
            self.searched = Some(self.frame.path[1..].join("/"));
        }
    }

    fn reset_section(&mut self, section: &str, cx: &mut Context<Self>) {
        let (fresh, prefs) = (Prefs::default(), &mut self.prefs);
        match section {
            "collectors" => {
                (prefs.collecting, prefs.every, prefs.notify) = (fresh.collecting, fresh.every, fresh.notify);
                self.next_run = None;
            }
            "report" => (prefs.hashes, prefs.entities) = (fresh.hashes, fresh.entities),
            "notes" => prefs.wrap = fresh.wrap,
            _ => {}
        }
        cx.notify();
    }
}

impl Casework {
    /// The page the address names.
    pub fn place(&self) -> Place {
        let mut path = self.frame.path.iter().map(String::as_str);
        let (page, case, section) = (path.next(), path.next(), path.next().unwrap_or(""));
        let item = path.next();
        match (page, case) {
            (None | Some("cases"), None) => Place::Cases,
            (Some("search"), _) => Place::Search,
            (Some("cases"), Some(case)) => {
                let known = crate::shell::SECTIONS.iter().find(|one| one.0 == section);
                match (self.desk.view(case), known) {
                    (Some(view), Some(known)) if item.is_none() || WITH_ITEMS.contains(&known.0) => {
                        Place::Case(view, known.0)
                    }
                    _ => Place::Nowhere,
                }
            }
            _ => Place::Nowhere,
        }
    }

    /// The row the address opens: an entity, a capture, a note.
    pub fn item(&self) -> Option<SharedString> {
        self.frame.path.get(3).map(|id| id.clone().into())
    }

    /// Starts the page and the panel the address names, once.
    pub fn mount(&mut self, cx: &mut Context<Self>) {
        let path = &self.frame.path;
        let page = path[..path.len().min(3)].join("/");
        let item = path.join("/");
        if self.mounted.0 != page {
            self.open = Open::at(&self.place(), cx);
            self.mounted.0 = page;
        }
        if self.mounted.1 != item {
            self.beside = Beside::default();
            self.mounted.1 = item;
        }
    }

    /// Changes the rows, and follows the change until it is saved.
    pub fn change<T>(&mut self, change: impl FnOnce(&mut Rows) -> Answer<T>, cx: &mut Context<Self>) -> Option<T> {
        let answer = change(self.desk.edit());
        self.frame.follow(answer, cx)
    }

    /// Changes a case, which so was updated now.
    pub fn change_case(&mut self, id: &str, change: impl FnOnce(&mut Case), cx: &mut Context<Self>) {
        let at = now(cx);
        let change = |row: &mut Case| {
            change(row);
            row.updated = at;
        };
        self.change(|rows| rows.cases.update(id, change), cx);
    }

    /// Marks a case as changed now.
    pub fn touch(&mut self, case: &str, cx: &mut Context<Self>) {
        self.change_case(case, |_| {}, cx);
    }

    /// Notes on a case's timeline that an analyst did something.
    pub fn noted(&mut self, case: &SharedString, done: desk::Done, cx: &mut Context<Self>) {
        let answer = self.desk.noted(case, now(cx), done);
        self.frame.follow(answer, cx);
    }

    /// Runs a source's collector now, and tells what it saw.
    pub fn run(&mut self, source: &str, window: &mut Window, cx: &mut Context<Self>) {
        let answer = self.desk.run(source, now(cx), &zone(cx));
        if let Some(Some(seen)) = self.frame.follow(answer, cx)
            && self.prefs.notify
        {
            self.tell(&seen, window, cx);
        }
        cx.notify();
    }

    fn tell(&self, seen: &Event, window: &mut Window, cx: &mut Context<Self>) {
        let case = self.desk.cases.get(&seen.case).map_or(&seen.case, |case| &case.name);
        let toast = Toast::new(seen.title.clone())
            .description(format!("{case}: {}", seen.detail))
            .timeout(Duration::from_secs(6));
        let toast = match &seen.capture {
            Some(capture) => {
                let open = Hand::new(cx).go(format!("cases/{}/evidence/{capture}", seen.case));
                toast.action("Open", move |_, window, cx| open(window, cx))
            }
            None => toast,
        };
        toast.show(window, cx);
    }

    /// Asks where to save a file, tells why where it cannot be, and does `then` once it is.
    pub fn save(
        &self,
        name: &str,
        bytes: Vec<u8>,
        then: impl FnOnce(&mut Self) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let saving = save_file(name, bytes, cx);
        cx.spawn_in(window, async move |app, cx| {
            let answer = saving.await;
            app.update_in(cx, |app, window, cx| {
                match answer {
                    Ok(Some(_)) => then(app),
                    Ok(None) => {}
                    Err(why) => {
                        Toast::new("The file could not be saved")
                            .description(why.to_string())
                            .kind(ToastKind::Error)
                            .show(window, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn set_prefs(&mut self, change: impl FnOnce(&mut Prefs)) {
        let every = self.prefs.every;
        change(&mut self.prefs);
        if self.prefs.every != every {
            self.next_run = None;
        }
    }

    /// The search page's address follows its words.
    fn follow_search(&mut self, words: &str) {
        if self.frame.page() == "search" {
            let words = Some(words.trim()).filter(|words| !words.is_empty());
            let path = [Some("search"), words].into_iter().flatten();
            self.frame.path = path.map(str::to_owned).collect();
        }
    }
}
