//! The machine behind the pages, simulated, as the web's `engine/` has it: the runner that holds
//! models in memory, the pulls, and the answers as they are written. Nothing here waits: what
//! comes later stands in a queue by its moment, and [`Engine::advance`] runs what is due.

mod chat;
mod downloads;
pub mod generate;
mod runner;
mod stream;

use tidevann_shared::backend::Collection;

use crate::data::catalog::{CatalogEntry, CatalogQuery, search_catalog, search_delay};
use crate::data::disk::disk_of;
use crate::data::model::{
    Comparison, Conversation, Download, Level, Loaded, LogEvent, LogSource, Model, Prefs, Runner, default_prefs,
};
use crate::data::seed::{
    Ids, seed_comparisons, seed_conversations, seed_events, seed_loaded, seed_models, seed_runner,
};

pub use chat::{chat_key, compare_key};
pub use downloads::speed_of;
pub use runner::MACHINE_MEMORY;
pub use stream::{Live, Phase, usage_of};

/// How long typing rests before a search is asked.
const TYPING: i64 = 220;
/// How long the runner takes to answer whether it is well.
const PROBE: i64 = 600;

/// Something that comes to pass later.
#[derive(Clone, Debug, PartialEq)]
enum Task {
    /// The pulls move along.
    Pull,
    /// Models idle past the keep-alive are let go.
    KeepAlive,
    /// A model on its way into memory comes a little further.
    Load(String),
    RunnerUp,
    RunnerDown,
    /// The runner answers a probe, whether it was up when asked.
    Probed(bool),
    Found,
    /// The answer under this key is written on.
    Write(String),
}

/// What a page says in a toast once it happens.
#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    /// A pull landed in the library.
    Pulled(Download),
    /// A model asked for by hand could not be loaded.
    NotLoaded { model: String, problem: String },
}

pub struct Engine {
    now: i64,
    ids: Ids,
    queue: Vec<(i64, u64, Task)>,
    queued: u64,
    started: i64,
    pub models: Collection<Model>,
    pub conversations: Collection<Conversation>,
    pub downloads: Collection<Download>,
    pub loaded: Collection<Loaded>,
    /// The runner's log, the newest first.
    pub events: Collection<LogEvent>,
    pub comparisons: Collection<Comparison>,
    pub runner: Runner,
    pub prefs: Prefs,
    /// Every answer being written, by the key its owner gave it.
    live: Vec<(String, Live)>,
    writers: Vec<stream::Writer>,
    loads: Vec<runner::Load>,
    /// Models answering now, which the keep-alive and room-making leave alone.
    busy: Vec<(String, usize)>,
    pub probing: bool,
    query: CatalogQuery,
    found: Option<Vec<&'static CatalogEntry>>,
    notices: Vec<Notice>,
}

impl Engine {
    /// The demo as it starts at `now`.
    pub fn new(now: i64) -> Self {
        let mut ids = Ids::default();
        let models = seed_models(now);
        let conversations = seed_conversations(&mut ids, &models, now);
        let comparisons = seed_comparisons(&mut ids, &models, now);
        let mut engine = Self {
            now,
            ids,
            queue: Vec::new(),
            queued: 0,
            started: now,
            loaded: Collection::new("loaded", seed_loaded(&models, now)),
            models: Collection::new("library", models),
            conversations: Collection::new("conversations", conversations),
            downloads: Collection::new("downloads", Vec::new()),
            events: Collection::new("events", seed_events(now)),
            comparisons: Collection::new("comparisons", comparisons),
            runner: seed_runner(now),
            prefs: default_prefs(),
            live: Vec::new(),
            writers: Vec::new(),
            loads: Vec::new(),
            busy: Vec::new(),
            probing: false,
            query: CatalogQuery::default(),
            found: None,
            notices: Vec::new(),
        };
        engine.after(runner::KEEP_ALIVE, Task::KeepAlive);
        engine
    }

    /// Puts right what the last start left half done: a runner on its way up or down is down, a
    /// load is dropped, an answer cut off is kept as stopped, and pulls carry on.
    pub fn resume(&mut self) {
        self.settle_runner();
        self.settle_answers();
        self.arm_pulls();
    }

    pub fn now(&self) -> i64 {
        self.now
    }

    pub fn model(&self, id: &str) -> Option<&Model> {
        self.models.get(id)
    }

    /// Keeps the library under another root.
    pub fn move_root(&mut self, root: &str) {
        root.clone_into(&mut self.prefs.root);
        let said = format!("library moved to {root} on {}", disk_of(root).name);
        self.log(Level::Info, LogSource::Library, said);
    }

    /// An id no other thing the engine or the app made has.
    pub fn new_id(&mut self, prefix: &str) -> String {
        self.ids.next(prefix, self.now)
    }

    /// A model's name, or its id once it is gone.
    pub fn name_of<'a>(&'a self, id: &'a str) -> &'a str {
        self.model(id).map_or(id, |model| &model.name)
    }

    fn after(&mut self, wait: i64, task: Task) {
        self.queued += 1;
        self.queue.push((self.now + wait, self.queued, task));
    }

    /// When something next moves. The keep-alive is left out: it may come up to a second late.
    pub fn next(&self) -> Option<i64> {
        self.queue
            .iter()
            .filter(|(_, _, task)| *task != Task::KeepAlive)
            .map(|(at, _, _)| *at)
            .min()
    }

    /// Runs all that is due by `now`, each at its own moment.
    pub fn advance(&mut self, now: i64) {
        while let Some(first) = (0..self.queue.len())
            .filter(|at| self.queue[*at].0 <= now)
            .min_by_key(|at| (self.queue[*at].0, self.queue[*at].1))
        {
            let (at, _, task) = self.queue.remove(first);
            self.now = self.now.max(at);
            match task {
                Task::Pull => self.move_pulls(),
                Task::KeepAlive => self.keep_alive(),
                Task::Load(model) => self.load_on(&model),
                Task::RunnerUp => self.runner_came_up(),
                Task::RunnerDown => self.runner_went_down(),
                Task::Probed(up) => self.probed(up),
                Task::Found => self.found = Some(search_catalog(&self.query)),
                Task::Write(key) => self.write_on(&key),
            }
        }
        self.now = self.now.max(now);
    }

    /// Writes a line to the runner's log.
    fn log(&mut self, level: Level, source: LogSource, text: impl Into<String>) {
        let event = LogEvent {
            id: self.ids.next("e", self.now),
            time: self.now,
            level,
            source,
            text: text.into(),
        };
        self.events.insert([event]).ok();
    }

    /// What to say in toasts since this was last asked.
    pub fn take_notices(&mut self) -> Vec<Notice> {
        std::mem::take(&mut self.notices)
    }

    /// Asks the sources for what `query` finds: the answer comes once the typing rests and they have
    /// looked.
    pub fn search(&mut self, query: CatalogQuery) {
        self.found = None;
        self.queue.retain(|(_, _, task)| *task != Task::Found);
        self.after(TYPING + search_delay(&query), Task::Found);
        self.query = query;
    }

    pub fn query(&self) -> &CatalogQuery {
        &self.query
    }

    /// What the sources found, or none while they look.
    pub fn found(&self) -> Option<&[&'static CatalogEntry]> {
        self.found.as_deref()
    }
}
