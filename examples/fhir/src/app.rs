//! The app's state: the server it makes believe it has, what is being edited, and what each page
//! holds while it is open.

use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

use gpui::{App, Context, Entity, SharedString, Window};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sokkel_gpui::plugins::register_plugins;
use sokkel_gpui::{InputState, Toast, ToastKind, now, set_statuses};
use sokkel_gpui_fhir::fhir;
use tidevann_shared::backend::LATENCY;
use tidevann_shared::{Demo, Frame};

use crate::data::server::{Backend, SavedSearches, Stored, Version};
use crate::data::types::TYPE_NAMES;
use crate::editing::{Draft, Editing};
use crate::pages::cql::Library;
use crate::pages::fhirpath::Playground;
use crate::pages::resource::Editor;
use crate::pages::resources::Listing;
use crate::pages::search::Finder;
use crate::ui::{Prefs, statuses};

pub type Hand = tidevann_shared::Hand<Fhir>;

pub struct Fhir {
    pub frame: Frame,
    pub backend: Backend,
    pub prefs: Prefs,
    pub editing: Editing,
    /// What keeps the rows of a type's listing.
    pub listing: Entity<InputState>,
    pub listed: Listing,
    pub resource: Option<Editor>,
    pub library: Option<Library>,
    pub playground: Playground,
    pub finder: Finder,
    /// A new library is on its way.
    pub making: bool,
    held: Option<(usize, Held)>,
    /// Goes with the app when the demo is reset, and with it what the old server still answers.
    alive: Rc<()>,
}

/// What the server holds at one moment, to be read beside the main thread.
#[derive(Clone)]
pub struct Held {
    pub rows: Arc<Vec<Stored>>,
    /// The whole server as one Bundle.
    pub bundle: Arc<Value>,
}

/// What is kept for the next start.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    prefs: Prefs,
    resources: Option<Vec<Stored>>,
    history: Option<Vec<Version>>,
    searches: Option<Vec<SavedSearches>>,
    drafts: Vec<(String, Draft)>,
    expression: Option<String>,
    subject: Option<String>,
    query: Option<String>,
    ran: Option<String>,
    parameters: bool,
}

impl Demo for Fhir {
    const NAME: &'static str = "fhir";
    const THEMES: &'static [&'static str] = &["tidevann", "paper", "steel", "contrast"];
    type Kept = Kept;

    fn title() -> String {
        crate::shell::NAME.to_owned()
    }

    fn init(cx: &mut App) {
        register_plugins(cx, [fhir()]);
        set_statuses(cx, statuses());
    }

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            frame: Frame::new("appearance", window, cx),
            backend: Backend::default(),
            prefs: Prefs::default(),
            editing: Editing::default(),
            listing: Frame::input(window, cx),
            listed: None,
            resource: None,
            library: None,
            playground: Playground::new(window, cx),
            finder: Finder::new(window, cx),
            making: false,
            held: None,
            alive: Rc::new(()),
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
            resources: self.backend.resources.kept(),
            history: self.backend.history.kept(),
            searches: self.backend.saved.kept(),
            drafts: self.editing.drafts.clone(),
            expression: Some(self.playground.expression.to_string()),
            subject: Some(self.playground.chosen.clone()),
            query: Some(self.finder.query.to_string()),
            ran: Some(self.finder.ran.clone()),
            parameters: self.finder.parameters,
        }
    }

    fn restore(&mut self, kept: Kept, window: &mut Window, cx: &mut Context<Self>) {
        self.prefs = kept.prefs;
        self.backend.resources.restore(kept.resources);
        self.backend.history.restore(kept.history);
        self.backend.saved.restore(kept.searches);
        self.editing.drafts = kept.drafts;
        if let Some(expression) = kept.expression {
            self.playground.write(expression, window, cx);
        }
        if let Some(subject) = kept.subject {
            self.playground.chosen = subject;
        }
        if let Some(query) = kept.query {
            self.finder.write(query, window, cx);
        }
        if let Some(ran) = kept.ran {
            self.finder.ran = ran;
        }
        self.finder.parameters = kept.parameters;
    }

    fn reset_section(&mut self, section: &str, cx: &mut Context<Self>) {
        let start = Prefs::default();
        let prefs = &mut self.prefs;
        match section {
            "editors" => (prefs.line_numbers, prefs.wrap, prefs.size) = (start.line_numbers, start.wrap, start.size),
            "tools" => (prefs.live, prefs.page_size) = (start.live, start.page_size),
            _ => {}
        }
        cx.notify();
    }
}

/// Where the address leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Overview,
    Listing(&'static str),
    /// A resource by its type and id; the id is `new` for one not yet on the server.
    Resource(&'static str, String),
    /// The playground, against the resource named if one is.
    FhirPath(Option<String>),
    Libraries,
    Library(String),
    Search,
    Missing,
}

impl Fhir {
    pub fn place(&self) -> Place {
        let part = |at: usize| self.frame.path.get(at).cloned();
        match self.frame.page() {
            "" | "overview" => Place::Overview,
            "resources" => {
                let known = TYPE_NAMES.iter().find(|name| Some(**name) == part(1).as_deref());
                let kind = known.copied().unwrap_or("Patient");
                part(2).map_or(Place::Listing(kind), |id| Place::Resource(kind, id))
            }
            "fhirpath" => Place::FhirPath(part(1).zip(part(2)).map(|(kind, id)| format!("{kind}/{id}"))),
            "cql" => part(1).map_or(Place::Libraries, Place::Library),
            "search" => Place::Search,
            _ => Place::Missing,
        }
    }

    pub fn set_prefs(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Prefs)) {
        change(&mut self.prefs);
        cx.notify();
    }

    /// What the server holds now, the same until a change.
    pub fn held(&mut self) -> Held {
        let revision = self.backend.revision;
        if let Some((_, held)) = self.held.as_ref().filter(|(at, _)| *at == revision) {
            return held.clone();
        }
        let rows = self.backend.resources.rows().to_vec();
        let entry: Vec<Value> = rows.iter().map(|row| json!({ "resource": row.resource })).collect();
        let bundle = json!({
            "resourceType": "Bundle",
            "id": "server",
            "type": "collection",
            "total": rows.len(),
            "entry": entry,
        });
        let held = Held {
            rows: Arc::new(rows),
            bundle: Arc::new(bundle),
        };
        self.held = Some((revision, held.clone()));
        held
    }

    /// Asks the server for something, which it does when the request reaches it and answers `then`.
    pub fn ask<T: 'static>(
        &mut self,
        request: impl FnOnce(&mut Backend, i64) -> T + 'static,
        then: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let alive: Weak<()> = Rc::downgrade(&self.alive);
        cx.spawn_in(window, async move |app, cx| {
            cx.background_executor().timer(Duration::from_millis(LATENCY)).await;
            let answered = app.update_in(cx, |app, window, cx| {
                if alive.upgrade().is_none() {
                    return;
                }
                let answer = request(&mut app.backend, now(cx));
                then(app, answer, window, cx);
                cx.notify();
            });
            answered.ok();
        })
        .detach();
        cx.notify();
    }

    /// The pages' state, made when one opens and dropped when it is left.
    pub fn arrive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let place = self.place();
        if !matches!(place, Place::Listing(_)) && !self.listing.read(cx).value().is_empty() {
            self.listing.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.open_resource(&place, window, cx);
        self.open_library(&place, window, cx);
        match &place {
            Place::FhirPath(subject) => self.open_playground(subject.clone(), window, cx),
            Place::Search => self.open_finder(window, cx),
            _ => {}
        }
    }
}

pub fn told(title: impl Into<SharedString>, words: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    let toast = Toast::new(title).kind(ToastKind::Success).description(words);
    toast.show(window, cx);
}

pub fn refused(title: impl Into<SharedString>, why: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    let toast = Toast::new(title).kind(ToastKind::Error).description(why);
    toast.show(window, cx);
}
