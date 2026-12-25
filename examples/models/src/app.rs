//! The app's state: the engine behind it, what each page has open, and the clock that wakes the
//! engine when something in it is due.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use gpui::{App, AppContext as _, Context, Entity, Image, SharedString, Task, Window};
use serde::{Deserialize, Serialize};
use sokkel_gpui::{
    ComposerState, Filter, FilterOperator, InputEvent, InputState, Sort, StatusColor, StatusLook, TableLayout,
    TextareaState, Toast, ToastKind, now, set_statuses,
};
use tidevann_shared::{Demo, Frame};

use crate::attach::File;
use crate::data::catalog::{CatalogQuery, model_id};
use crate::data::format::{bytes, counted};
use crate::data::model::{
    Attachment, Comparison, Conversation, Download, Format, Loaded, LogEvent, LogSource, Model, Prefs, Runner, Source,
    default_prefs,
};
use crate::engine::{Engine, Notice};
use crate::js::trim;

pub type Hand = tidevann_shared::Hand<Models>;

/// How the library is listed: its filters, and its table's sort and columns.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Listing {
    pub filters: Vec<Filter>,
    pub layout: TableLayout,
}

/// A way to list the library, kept under a name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LibraryView {
    pub id: String,
    pub name: String,
    pub state: Listing,
    pub locked: bool,
}

/// The view that shows everything, which nobody can delete.
pub const ALL: &str = "all";

fn first_views() -> Vec<LibraryView> {
    let view = |id: &str, name: &str, state, locked| LibraryView {
        id: id.to_owned(),
        name: name.to_owned(),
        state,
        locked,
    };
    let laptop = Listing {
        filters: vec![Filter::new("size", FilterOperator::AtMost, ["6"])],
        layout: TableLayout {
            sort: Some(Sort::up("size")),
            ..Default::default()
        },
    };
    let code = Listing {
        filters: vec![Filter::new("capabilities", FilterOperator::OneOf, ["code"])],
        layout: TableLayout {
            hidden: vec!["context".into()],
            ..Default::default()
        },
    };
    vec![
        view(ALL, "All models", Listing::default(), true),
        view("laptop", "Fits a laptop", laptop, false),
        view("code", "For code", code, false),
    ]
}

/// The library page as it stands.
pub struct Library {
    pub search: Entity<InputState>,
    pub view: Option<String>,
    pub listing: Listing,
    pub selected: Vec<SharedString>,
}

/// The Discover page as it stands: the search is the engine's.
pub struct Discover {
    pub search: Entity<InputState>,
    /// The entry whose sheet is open.
    pub open: Option<SharedString>,
}

/// The chat page as it stands.
pub struct Chat {
    pub composer: Entity<ComposerState>,
    /// The conversation the composer writes to.
    pub writes_to: String,
    pub files: Vec<File>,
    /// The pasted pictures sent, which no file holds.
    pub pasted: HashMap<String, Arc<Image>>,
    /// A phone's sheet of conversations.
    pub sheet: bool,
}

/// What the next comparison asks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Draft {
    pub models: Vec<String>,
    pub prompt: String,
    pub temperature: f64,
    pub max_tokens: f64,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            models: ["kelp-3b-q4_k_m", "tide-7b-instruct-q4_k_m", "reef-8b-q4_k_m"]
                .map(str::to_owned)
                .to_vec(),
            prompt: String::new(),
            temperature: 0.7,
            max_tokens: 512.0,
        }
    }
}

/// The runner page as it stands.
pub struct RunnerPage {
    /// The model to load by hand.
    pub pick: String,
    pub source: Option<LogSource>,
    pub search: Entity<InputState>,
}

/// What the person set that is no preference of the runner's: which panes stand open, and what is
/// written but not sent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Desk {
    pub history: bool,
    pub history_share: f32,
    pub panel: bool,
    /// What is written in each conversation's composer.
    pub drafts: BTreeMap<String, String>,
    pub compare: Draft,
    pub source: Option<Source>,
    pub format: Option<Format>,
    pub discover: String,
}

impl Default for Desk {
    fn default() -> Self {
        Self {
            history: true,
            history_share: 0.26,
            panel: false,
            drafts: BTreeMap::new(),
            compare: Draft::default(),
            source: None,
            format: None,
            discover: String::new(),
        }
    }
}

/// Whose system prompt is on the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptOf {
    /// What new chats with a model start from.
    Model(String),
    /// A conversation's own.
    Talk(String),
}

pub struct Models {
    pub frame: Frame,
    pub engine: Engine,
    pub views: Vec<LibraryView>,
    pub desk: Desk,
    pub library: Library,
    pub discover: Discover,
    pub chat: Chat,
    pub compare: Entity<ComposerState>,
    pub runner: RunnerPage,
    /// The library's root as it is typed in the settings.
    pub root: Entity<InputState>,
    /// The system prompt on the page or in the panel, and whose it is.
    pub prompt: Entity<TextareaState>,
    pub prompt_of: Option<PromptOf>,
    /// The models asked to be deleted, while the question stands.
    pub doomed: Vec<String>,
    /// When the engine is woken next, and the timer that does.
    waking: Option<(i64, Task<()>)>,
}

/// What is kept between starts; a kind of row that never changed is seeded anew.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    models: Option<Vec<Model>>,
    conversations: Option<Vec<Conversation>>,
    downloads: Option<Vec<Download>>,
    loaded: Option<Vec<Loaded>>,
    events: Option<Vec<LogEvent>>,
    comparisons: Option<Vec<Comparison>>,
    runner: Option<Runner>,
    prefs: Option<Prefs>,
    views: Option<Vec<LibraryView>>,
    desk: Desk,
}

impl Demo for Models {
    const NAME: &'static str = "models";
    const THEMES: &'static [&'static str] = &["tidevann", "paper", "contrast", "ocean"];
    type Kept = Kept;

    fn init(cx: &mut App) {
        let state = |id, label, color| (id, StatusLook::new(label, color));
        set_statuses(
            cx,
            [
                state("paused", "paused", StatusColor::Warning),
                state("done", "done", StatusColor::Succeeded),
                state("loading", "loading", StatusColor::Running),
                state("ready", "ready", StatusColor::Good),
                state("up", "up", StatusColor::Good),
                state("down", "down", StatusColor::Critical),
                state("starting", "starting", StatusColor::Running),
                state("stopping", "stopping", StatusColor::Warning),
            ],
        );
    }

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut engine = Engine::new(now(cx));
        engine.search(CatalogQuery::default());
        let discover = Frame::input(window, cx);
        cx.observe_in(&discover, window, |app, _, window, cx| app.look_up(window, cx))
            .detach();
        let prompt = cx.new(|cx| TextareaState::new(window, cx));
        cx.subscribe(&prompt, |app, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                app.keep_prompt(cx);
            }
        })
        .detach();
        let mut app = Self {
            frame: Frame::new("library", window, cx),
            engine,
            views: first_views(),
            desk: Desk::default(),
            library: Library {
                search: Frame::input(window, cx),
                view: Some(ALL.to_owned()),
                listing: Listing::default(),
                selected: Vec::new(),
            },
            discover: Discover {
                search: discover,
                open: None,
            },
            chat: Chat {
                composer: cx.new(|cx| ComposerState::new(window, cx)),
                writes_to: String::new(),
                files: Vec::new(),
                pasted: HashMap::new(),
                sheet: false,
            },
            compare: cx.new(|cx| ComposerState::new(window, cx)),
            runner: RunnerPage {
                pick: default_prefs().default_model,
                source: None,
                search: Frame::input(window, cx),
            },
            root: Frame::input(window, cx),
            prompt,
            prompt_of: None,
            doomed: Vec::new(),
            waking: None,
        };
        app.write_root(window, cx);
        app.wake(window, cx);
        app
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn kept(&self) -> Kept {
        let engine = &self.engine;
        Kept {
            models: engine.models.kept(),
            conversations: engine.conversations.kept(),
            downloads: engine.downloads.kept(),
            loaded: engine.loaded.kept(),
            events: engine.events.kept(),
            comparisons: engine.comparisons.kept(),
            runner: Some(engine.runner.clone()),
            prefs: Some(engine.prefs.clone()),
            views: Some(self.views.clone()),
            desk: self.desk.clone(),
        }
    }

    fn restore(&mut self, kept: Kept, window: &mut Window, cx: &mut Context<Self>) {
        let engine = &mut self.engine;
        engine.models.restore(kept.models);
        engine.conversations.restore(kept.conversations);
        engine.downloads.restore(kept.downloads);
        engine.loaded.restore(kept.loaded);
        engine.events.restore(kept.events);
        engine.comparisons.restore(kept.comparisons);
        if let Some(runner) = kept.runner {
            engine.runner = runner;
        }
        if let Some(prefs) = kept.prefs {
            engine.prefs = prefs;
        }
        engine.resume();
        if let Some(views) = kept.views {
            self.views = views;
        }
        self.desk = kept.desk;
        self.runner.pick.clone_from(&self.engine.prefs.default_model);
        let (prompt, query) = (self.desk.compare.prompt.clone(), self.desk.discover.clone());
        self.compare
            .update(cx, |composer, cx| composer.set_text(prompt, window, cx));
        self.discover
            .search
            .update(cx, |input, cx| input.set_value(query, window, cx));
        self.write_root(window, cx);
        self.wake(window, cx);
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.engine.advance(now(cx));
        self.wake(window, cx);
        // the runner's page counts its times by the second
        if self.frame.page() == "runner" {
            cx.notify();
        }
    }

    fn go(&mut self, path: &str) {
        self.chat.sheet = false;
        self.frame.go(path);
    }

    fn reset_section(&mut self, section: &str, _: &mut Context<Self>) {
        let (fresh, now) = (default_prefs(), &mut self.engine.prefs);
        match section {
            "library" => (now.root, now.confirm_delete) = (fresh.root, fresh.confirm_delete),
            "models" => now.default_model = fresh.default_model,
            "downloads" => (now.parallel, now.bandwidth) = (fresh.parallel, fresh.bandwidth),
            "runner" => {
                (now.memory, now.keep_alive) = (fresh.memory, fresh.keep_alive);
                (now.start_runner, now.auto_load) = (fresh.start_runner, fresh.auto_load);
            }
            _ => {}
        }
    }
}

impl Models {
    /// Has the engine do something at the present moment, then sees to what comes of it.
    pub fn run<T>(&mut self, window: &mut Window, cx: &mut Context<Self>, act: impl FnOnce(&mut Engine) -> T) -> T {
        self.engine.advance(now(cx));
        let done = act(&mut self.engine);
        self.wake(window, cx);
        done
    }

    /// Says what the engine has to say, and sets the timer for what is due next in it.
    fn wake(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for notice in self.engine.take_notices() {
            Self::tell(notice, window, cx);
        }
        let Some(at) = self.engine.next() else {
            self.waking = None;
            return;
        };
        if self.waking.as_ref().is_some_and(|(due, _)| *due == at) {
            return;
        }
        let wait = Duration::from_millis((at - now(cx)).max(1) as u64);
        let timer = cx.spawn_in(window, async move |app, cx| {
            cx.background_executor().timer(wait).await;
            let woken = app.update_in(cx, |app, window, cx| {
                app.waking = None;
                app.engine.advance(now(cx));
                app.wake(window, cx);
                cx.notify();
            });
            woken.ok();
        });
        self.waking = Some((at, timer));
    }

    fn tell(notice: Notice, window: &mut Window, cx: &mut Context<Self>) {
        match notice {
            Notice::Pulled(pull) => {
                let open = Hand::new(cx).go(format!("library/{}", model_id(&pull.name, &pull.quant)));
                Toast::new(format!("{} is in the library", pull.name))
                    .kind(ToastKind::Success)
                    .description(format!("{}, {}", pull.quant, bytes(pull.size)))
                    .action("Open", move |_, window, cx| open(window, cx))
                    .show(window, cx);
            }
            Notice::NotLoaded { model, problem } => {
                Toast::new(format!("Could not load {model}"))
                    .kind(ToastKind::Error)
                    .description(problem)
                    .show(window, cx);
            }
        }
    }

    /// Asks the sources for what Discover's search and choices say.
    pub fn look_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.discover.search.read(cx).value().to_string();
        let query = CatalogQuery {
            text: text.clone(),
            source: self.desk.source,
            format: self.desk.format,
        };
        if *self.engine.query() != query {
            self.desk.discover = text;
            self.run(window, cx, |engine| engine.search(query));
            cx.notify();
        }
    }

    /// Puts the root the library is kept under in the settings' field.
    pub fn write_root(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.engine.prefs.root.clone();
        self.root.update(cx, |input, cx| input.set_value(root, window, cx));
    }

    /// Moves the library to the root typed.
    pub fn move_root(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = trim(&self.root.read(cx).value()).to_owned();
        self.run(window, cx, |engine| engine.move_root(&root));
        self.write_root(window, cx);
        let models = self.engine.models.rows().len();
        Toast::new("Library moved")
            .kind(ToastKind::Success)
            .description(format!("{models} models are now under {root}"))
            .show(window, cx);
    }

    /// Opens a new conversation with a model and goes to it.
    pub fn chat_with(&mut self, model: &str, window: &mut Window, cx: &mut Context<Self>) {
        let made = self.run(window, cx, |engine| {
            let model = engine.model(model)?.clone();
            Some(engine.start_conversation(&model))
        });
        if let Some(id) = made {
            self.go(&format!("chat/{id}"));
        }
    }

    /// The model a new chat starts with.
    pub fn default_model(&self) -> Option<&Model> {
        let engine = &self.engine;
        engine
            .model(&engine.prefs.default_model)
            .or_else(|| engine.models.rows().first())
    }

    pub fn new_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(model) = self.default_model().map(|model| model.id.clone()) {
            self.chat_with(&model, window, cx);
        }
    }

    pub fn load(&mut self, model: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.run(window, cx, |engine| {
            if let Some(model) = engine.model(model).cloned() {
                engine.load(&model);
            }
        });
    }

    pub fn unload(&mut self, model: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.run(window, cx, |engine| engine.unload(model, "by hand"));
    }

    /// What the runner holds of a model.
    pub fn held(&self, model: &str) -> Option<&Loaded> {
        self.engine.loaded.get(model)
    }

    /// Asks before models are deleted, unless the preferences say not to.
    pub fn ask_delete(&mut self, models: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.doomed = models;
        if !self.engine.prefs.confirm_delete {
            self.delete_doomed(window, cx);
        }
    }

    pub fn doomed(&self) -> Vec<&Model> {
        self.doomed.iter().filter_map(|id| self.engine.model(id)).collect()
    }

    /// Deletes the models asked about.
    pub fn delete_doomed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let gone: Vec<Model> = self.doomed().into_iter().cloned().collect();
        self.doomed.clear();
        if gone.is_empty() {
            return;
        }
        self.run(window, cx, |engine| engine.delete_models(&gone));
        self.library.selected.clear();
        let said = match gone.as_slice() {
            [one] => format!("Deleted {}", one.name),
            _ => format!("Deleted {}", counted(gone.len() as f64, "model")),
        };
        let freed = gone.iter().map(|model| model.size).sum();
        Toast::new(said)
            .kind(ToastKind::Success)
            .description(format!("{} freed on the disk", bytes(freed)))
            .show(window, cx);
        // a page of a model that is gone leads back to the rest
        if self.frame.page() == "library" && self.frame.path.len() > 1 {
            self.go("library");
        }
    }

    /// Sends the prompt drafted to the models chosen that are still there, and shows their answers.
    pub fn compare_drafted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.desk.compare.clone();
        let mut models = draft.models;
        models.retain(|id| self.engine.model(id).is_some());
        let prompt = trim(&draft.prompt).to_owned();
        if prompt.is_empty() || models.len() < 2 {
            return;
        }
        let id = self.run(window, cx, |engine| {
            engine.compare(&prompt, &models, draft.temperature, draft.max_tokens)
        });
        self.go(&format!("compare/{id}"));
    }

    /// Puts a system prompt in its field, once for each it belongs to.
    pub fn write_prompt(&mut self, of: PromptOf, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.prompt_of.as_ref() != Some(&of) {
            self.prompt_of = Some(of);
            self.set_prompt(text, window, cx);
        }
    }

    pub fn set_prompt(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt
            .update(cx, |area, cx| area.set_value(text.to_owned(), window, cx));
    }

    /// Keeps the system prompt as it is typed.
    fn keep_prompt(&mut self, cx: &mut Context<Self>) {
        let text = self.prompt.read(cx).value().to_string();
        match &self.prompt_of {
            Some(PromptOf::Model(id)) => {
                self.engine.models.update(id, |model| model.defaults.system = text).ok();
            }
            Some(PromptOf::Talk(id)) => self.engine.set_settings(id, |settings| settings.system = text),
            None => {}
        }
    }

    /// Goes to the latest conversation, or starts one where there is none.
    pub fn open_latest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let latest = self.engine.conversations.rows().iter().max_by_key(|talk| talk.time);
        match latest.map(|talk| format!("chat/{}", talk.id)) {
            Some(path) => self.go(&path),
            None => self.new_chat(window, cx),
        }
    }

    /// Starts a chat with the model of the one open, or the default where that one is gone.
    pub fn chat_like_this(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.engine.conversations.get(&self.chat.writes_to);
        match open
            .and_then(|talk| self.engine.model(&talk.model))
            .map(|model| model.id.clone())
        {
            Some(model) => self.chat_with(&model, window, cx),
            None => self.new_chat(window, cx),
        }
    }

    pub fn delete_conversation(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.run(window, cx, |engine| {
            engine.stop_conversation(id);
            engine.conversations.remove(id).ok();
        });
        self.desk.drafts.remove(id);
        if self.frame.path.get(1).is_some_and(|open| open == id) {
            self.go("chat");
        }
    }

    /// Has the composer write to a conversation: what was written there before, and no files.
    pub fn write_to(&mut self, conversation: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.chat.writes_to == conversation {
            return;
        }
        self.chat.writes_to = conversation.to_owned();
        self.chat.files.clear();
        let draft = self.desk.drafts.get(conversation).cloned().unwrap_or_default();
        self.chat
            .composer
            .update(cx, |composer, cx| composer.set_text(draft, window, cx));
    }

    /// Sends a text and the files read to the conversation open.
    pub fn send(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let talk = self.chat.writes_to.clone();
        if self.engine.writing(&format!("chat:{talk}:")) {
            return;
        }
        let files = std::mem::take(&mut self.chat.files);
        let mut read: Vec<Attachment> = Vec::new();
        for file in files.into_iter().filter_map(|file| file.read) {
            if let Some(picture) = file.pasted {
                self.chat.pasted.insert(file.attachment.id.clone(), picture);
            }
            read.push(file.attachment);
        }
        self.run(window, cx, |engine| engine.send(&talk, text, read));
        self.desk.drafts.remove(&talk);
        self.chat.composer.update(cx, |composer, cx| composer.clear(window, cx));
    }
}
