//! The editor's state: the projects, the one that is open, and the questions asked over them.

use std::sync::Arc;

use gpui::{App, Context, Entity, SharedString, Window};
use serde::{Deserialize, Serialize};
use sokkel_gpui::{InputEvent, InputState, Toast, ToastKind, now};
use sokkel_gpui_dock::DockLayoutInput;
use sokkel_gpui_sound::play_aloud;
use tidevann_shared::backend::Collection;
use tidevann_shared::{Demo, Frame};

use crate::editor::{self, Editor};
use crate::model::{ClipIds, Edit, Prefs, Project, default_tracks};
use crate::seed;
use crate::stills::Stills;

pub type Hand = tidevann_shared::Hand<Cut>;

/// Who made what is made here.
pub const ME: &str = "ada";

/// What is kept for the next start; the projects once one has changed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    prefs: Prefs,
    projects: Option<Vec<Project>>,
    layout: Option<DockLayoutInput>,
}

/// What a dialog over the page asks.
#[derive(Clone, Debug, PartialEq)]
pub enum Asking {
    New,
    /// A project's id.
    Rename(String),
    Delete(String),
}

pub struct Cut {
    pub frame: Frame,
    pub projects: Collection<Project>,
    pub prefs: Prefs,
    pub asking: Option<Asking>,
    /// The name asked for.
    pub name: Entity<InputState>,
    /// The project that is open; none on another page.
    pub editor: Option<Editor>,
    /// The panes around the preview.
    pub layout: DockLayoutInput,
    pub stills: Stills,
    pub ids: ClipIds,
}

impl Demo for Cut {
    const NAME: &'static str = "cut";
    const THEMES: &'static [&'static str] = &["tidevann", "paper", "contrast", "ocean"];
    type Kept = Kept;

    fn opened(cx: &mut App) {
        play_aloud(cx);
    }

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = Frame::input(window, cx);
        cx.subscribe_in(&name, window, |app, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                app.name_it(window, cx);
            }
        })
        .detach();
        Self {
            frame: Frame::new("playback", window, cx),
            projects: Collection::new("projects", seed::projects(now(cx))),
            prefs: Prefs::default(),
            asking: None,
            name,
            editor: None,
            layout: editor::layout(),
            stills: Stills::default(),
            ids: ClipIds::default(),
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
            projects: self.projects.kept(),
            layout: (self.layout != editor::layout()).then(|| self.layout.clone()),
        }
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, _: &mut Context<Self>) {
        self.prefs = kept.prefs;
        self.projects.restore(kept.projects);
        self.layout = kept.layout.unwrap_or_else(editor::layout);
        self.editor = None;
    }

    fn reset_section(&mut self, section: &str, cx: &mut Context<Self>) {
        let (fresh, prefs) = (Prefs::default(), self.prefs.clone());
        self.prefs = match section {
            "playback" => Prefs {
                looping: fresh.looping,
                light_preview: fresh.light_preview,
                ..prefs
            },
            "editing" => Prefs {
                snap: fresh.snap,
                ripple_by_default: fresh.ripple_by_default,
                title_length: fresh.title_length,
                ..prefs
            },
            "export" => Prefs {
                export_size: fresh.export_size,
                ..prefs
            },
            _ => prefs,
        };
        self.prefs_changed(cx);
    }
}

impl Cut {
    /// The projects, the one edited last first.
    pub fn by_updated(&self) -> Vec<&Project> {
        let mut all: Vec<&Project> = self.projects.rows().iter().collect();
        all.sort_by_key(|project| std::cmp::Reverse(project.updated));
        all
    }

    /// The project the address names.
    pub fn open_project(&self) -> Option<&Project> {
        match self.frame.path.as_slice() {
            [page, id, ..] if page == "p" => self.projects.get(id),
            _ => None,
        }
    }

    /// The preferences are saved as each is changed.
    pub fn prefs_changed(&mut self, cx: &mut Context<Self>) {
        self.frame.follow(Ok(()), cx);
        cx.notify();
    }

    pub fn ask(&mut self, asking: Asking, window: &mut Window, cx: &mut Context<Self>) {
        let named = match &asking {
            Asking::Rename(id) => self.projects.get(id).map(|project| project.name.clone()),
            _ => None,
        };
        let name = named.unwrap_or_default();
        self.name.update(cx, |input, cx| input.set_value(name, window, cx));
        self.asking = Some(asking);
        cx.notify();
    }

    /// Whether another project has the name typed.
    pub fn clash(&self, typed: &str) -> bool {
        let own = match &self.asking {
            Some(Asking::Rename(id)) => self.projects.get(id).map(|project| &project.name),
            _ => None,
        };
        let typed = typed.trim().to_lowercase();
        let mut names = self.projects.rows().iter().map(|project| &project.name);
        names.any(|name| name.to_lowercase() == typed && Some(name) != own)
    }

    /// Why the name typed will not do.
    pub fn bad_name(&self, typed: &str) -> Option<&'static str> {
        match () {
            () if typed.trim().is_empty() => Some("A project needs a name."),
            () if self.clash(typed) => Some("Another project has this name."),
            () => None,
        }
    }

    /// Makes or renames the project asked about; a name refused keeps the question open.
    pub fn name_it(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.name.read(cx).value();
        if self.bad_name(&typed).is_some() {
            return;
        }
        let name: SharedString = typed.trim().to_owned().into();
        match self.asking.take() {
            Some(Asking::New) => {
                let edit = Edit {
                    tracks: default_tracks(),
                    clips: Vec::new(),
                };
                if let Some(made) = self.make(name, edit, cx) {
                    let note = Toast::new(format!("{} made", made.name));
                    note.kind(ToastKind::Success).show(window, cx);
                    self.go(&format!("p/{}", made.id));
                }
            }
            Some(Asking::Rename(id)) => {
                let now = now(cx);
                let renamed = self.projects.update(&id, |project| {
                    (project.name, project.updated) = (name, now);
                });
                self.frame.follow(renamed, cx);
            }
            other => self.asking = other,
        }
        cx.notify();
    }

    fn make(&mut self, name: SharedString, edit: Edit, cx: &mut Context<Self>) -> Option<Project> {
        let now = now(cx);
        let made = self.projects.create(|id| Project {
            id,
            name,
            owner: ME.into(),
            created: now,
            updated: now,
            edit: Arc::new(edit),
        });
        self.frame.follow(made, cx)
    }

    /// Makes a copy of a project with every clip, listed first as the one edited last.
    pub fn duplicate(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.save_edit(cx);
        let Some(project) = self.projects.get(id) else { return };
        self.ids.now = now(cx);
        let (name, edit) = (format!("{} copy", project.name), project.edit.copy(&mut self.ids));
        if let Some(made) = self.make(name.into(), edit, cx) {
            let open = Hand::new(cx).press(move |app, _, _| app.go(&format!("p/{}", made.id)));
            let note = Toast::new(format!("{} made", made.name));
            note.kind(ToastKind::Success).action("Open", open).show(window, cx);
        }
        cx.notify();
    }

    /// Deletes a project, and leaves it where it is open.
    pub fn delete(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.asking = None;
        let Some(gone) = self.projects.get(id).cloned() else {
            return;
        };
        if self.open_project().is_some_and(|open| open.id == id) {
            // what was not saved of it goes too
            self.editor = None;
            self.go("projects");
        }
        let removed = self.projects.remove(id);
        self.frame.follow(removed, cx);
        Toast::new(format!("{} deleted", gone.name)).show(window, cx);
        cx.notify();
    }
}
