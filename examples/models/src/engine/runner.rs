//! The local runner, as the web's `engine/runner.ts` runs it: it starts and stops, loads models
//! into memory (making room by letting go the one used longest ago when the memory it may fill
//! runs out), unloads them by hand or after the keep-alive, and logs what it does.

use sokkel_gpui::numbers::to_fixed;

use super::{Engine, Notice, PROBE, Task};
use crate::data::format::{GB, bytes};
use crate::data::model::{Level, LoadState, Loaded, LogSource, Model, RunnerStatus};
use crate::data::seed::model_memory;
use crate::js::number_to_string;

/// The memory this machine has, of which the runner may fill what the preferences allow.
pub const MACHINE_MEMORY: f64 = 36.0 * GB;

/// How often the models idle too long are looked for.
pub(super) const KEEP_ALIVE: i64 = 5000;
const STARTING: i64 = 1200;
const STOPPING: i64 = 700;
const LOAD_STEP: i64 = 250;

/// Who hears how a load ends.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Waits {
    /// The answer under this key.
    Answer(String),
    /// Whoever pressed Load for the model of this name, told in a toast when it fails.
    Hand(String),
}

/// A model on its way into memory.
pub(super) struct Load {
    model: Model,
    started: i64,
    /// Milliseconds it has loaded.
    at: i64,
    waits: Vec<Waits>,
}

impl Engine {
    pub(super) fn mark_busy(&mut self, model: &str, on: bool) {
        match self.busy.iter_mut().find(|(one, _)| one == model) {
            Some((_, count)) if on => *count += 1,
            Some((_, count)) => *count = count.saturating_sub(1),
            None => self.busy.push((model.to_owned(), usize::from(on))),
        }
    }

    fn is_busy(&self, model: &str) -> bool {
        self.busy.iter().any(|(one, count)| one == model && *count > 0)
    }

    pub fn runner_up(&self) -> bool {
        self.runner.status == RunnerStatus::Up
    }

    fn runner_is(&mut self, status: RunnerStatus) {
        self.runner.status = status;
        self.runner.since = self.now;
    }

    pub fn start_runner(&mut self) {
        if matches!(self.runner.status, RunnerStatus::Up | RunnerStatus::Starting) {
            return;
        }
        self.runner_is(RunnerStatus::Starting);
        self.log(Level::Info, LogSource::Runner, "starting the runner");
        self.after(STARTING, Task::RunnerUp);
    }

    pub(super) fn runner_came_up(&mut self) {
        self.runner_is(RunnerStatus::Up);
        let said = format!("runner {} listening on runner.example.org:8400", self.runner.version);
        self.log(Level::Info, LogSource::Runner, said);
    }

    pub fn stop_runner(&mut self) {
        if matches!(self.runner.status, RunnerStatus::Down | RunnerStatus::Stopping) {
            return;
        }
        self.runner_is(RunnerStatus::Stopping);
        self.stop_every_answer();
        self.log(Level::Info, LogSource::Runner, "stopping: unloading every model");
        let held: Vec<String> = self.loaded.rows().iter().map(|one| one.id.clone()).collect();
        for id in held {
            self.loaded.remove(&id).ok();
        }
        self.after(STOPPING, Task::RunnerDown);
    }

    pub(super) fn runner_went_down(&mut self) {
        self.runner_is(RunnerStatus::Down);
        self.log(Level::Warn, LogSource::Runner, "runner stopped");
    }

    pub(super) fn settle_runner(&mut self) {
        if matches!(self.runner.status, RunnerStatus::Starting | RunnerStatus::Stopping) {
            self.runner_is(RunnerStatus::Down);
        }
        if self.prefs.start_runner && self.runner.status == RunnerStatus::Down {
            self.start_runner();
        }
        let cut_off = self.loaded.rows().iter().filter(|one| one.state == LoadState::Loading);
        for id in cut_off.map(|one| one.id.clone()).collect::<Vec<_>>() {
            self.loaded.remove(&id).ok();
        }
    }

    /// Asks the runner whether it is well; its answer comes a moment later, in the log too.
    pub fn probe(&mut self) {
        if !self.probing {
            self.probing = true;
            self.after(PROBE, Task::Probed(self.runner_up()));
        }
    }

    pub(super) fn probed(&mut self, up: bool) {
        self.probing = false;
        let (level, said) = if up {
            (Level::Info, "probe: the runner answered in 3 ms")
        } else {
            (Level::Warn, "probe: no answer from runner.example.org:8400")
        };
        self.log(level, LogSource::Runner, said);
    }

    /// Loads a model by hand.
    pub fn load(&mut self, model: &Model) {
        if let Err(problem) = self.ensure_loaded(model, Waits::Hand(model.name.clone())) {
            let model = model.name.clone();
            self.notices.push(Notice::NotLoaded { model, problem });
        }
    }

    /// Makes sure a model is in memory: true when it is there now, false when `waits` hears once it
    /// is. For an answer it is loaded only while loading on demand is on.
    pub(super) fn ensure_loaded(&mut self, model: &Model, waits: Waits) -> Result<bool, String> {
        if !self.runner_up() {
            return Err("The runner is not running. Start it from the top bar or the Runner page.".to_owned());
        }
        let for_answer = matches!(waits, Waits::Answer(_));
        if for_answer && model.tags.iter().any(|tag| tag == "embedding") {
            return Err(format!(
                "{} turns text into vectors for search; it does not chat. Pick another model.",
                model.name
            ));
        }
        let there = self.loaded.get(&model.id).map(|one| one.state);
        if there == Some(LoadState::Ready) {
            let now = self.now;
            self.loaded.update(&model.id, |one| one.used_at = now).ok();
            return Ok(true);
        }
        if for_answer && there.is_none() && !self.prefs.auto_load {
            return Err(format!(
                "{} is not loaded, and loading on demand is off. Load it on the Runner page, or turn loading on demand on in Settings.",
                model.name
            ));
        }
        if let Some(going) = self.loads.iter_mut().find(|load| load.model.id == model.id) {
            going.waits.push(waits);
            return Ok(false);
        }
        self.make_room(model)?;
        self.loads.push(Load {
            model: model.clone(),
            started: self.now,
            at: 0,
            waits: vec![waits],
        });
        self.after(LOAD_STEP, Task::Load(model.id.clone()));
        Ok(false)
    }

    /// Takes the memory a model needs, letting go the idle ones used longest ago; refuses when even
    /// that leaves too little.
    fn make_room(&mut self, model: &Model) -> Result<(), String> {
        let need = model_memory(model);
        let limit = self.prefs.memory * GB;
        let name = &model.name;
        if need > limit {
            let said = format!(
                "{name} needs {}, more than the {} the runner may use",
                bytes(need),
                bytes(limit)
            );
            self.log(Level::Error, LogSource::Loader, said);
            return Err(format!(
                "{name} needs {} of memory and the runner may use {}. Raise the limit in Settings, or pick a smaller model.",
                bytes(need),
                bytes(limit)
            ));
        }
        let mut used: f64 = self.loaded.rows().iter().map(|one| one.memory).sum();
        let mut idle: Vec<Loaded> = self.loaded.rows().to_vec();
        idle.retain(|one| one.state == LoadState::Ready && !self.is_busy(&one.id));
        idle.sort_by_key(|one| one.used_at);
        for one in idle {
            if used + need <= limit {
                break;
            }
            self.loaded.remove(&one.id).ok();
            used -= one.memory;
            let said = format!("unloaded {} to make room for {name}", one.model);
            self.log(Level::Info, LogSource::Loader, said);
        }
        if used + need > limit {
            let said = format!("no room for {name}: {} in use by models still answering", bytes(used));
            self.log(Level::Error, LogSource::Loader, said);
            return Err(format!(
                "There is no room for {name}: the models still answering hold {} of {}.",
                bytes(used),
                bytes(limit)
            ));
        }
        let row = Loaded {
            id: model.id.clone(),
            model: model.name.clone(),
            state: LoadState::Loading,
            progress: 0.0,
            memory: need,
            context: model.context.min(8192.0),
            loaded_at: self.now,
            used_at: self.now,
            answers: 0,
        };
        self.loaded.insert([row]).ok();
        let said = format!("loading {name} {} ({})", model.quant, bytes(need));
        self.log(Level::Info, LogSource::Loader, said);
        Ok(())
    }

    pub(super) fn load_on(&mut self, id: &str) {
        let Some(at) = self.loads.iter().position(|load| load.model.id == id) else {
            return;
        };
        if self.loaded.get(id).is_none() {
            let load = self.loads.remove(at);
            let problem = format!("{} was unloaded while it loaded.", load.model.name);
            return self.load_ended(load.waits, Err(problem));
        }
        let now = self.now;
        let load = &mut self.loads[at];
        load.at += LOAD_STEP;
        let takes = 500.0 + (load.model.size / (2.4 * GB)) * 1000.0;
        let progress = (load.at as f64 / takes).min(0.97);
        if ((load.at + LOAD_STEP) as f64) < takes {
            self.after(LOAD_STEP, Task::Load(id.to_owned()));
            self.loaded.update(id, |one| one.progress = progress).ok();
            return;
        }
        let load = self.loads.remove(at);
        let ready = self.loaded.update(id, |one| {
            one.state = LoadState::Ready;
            one.progress = 1.0;
            one.loaded_at = now;
            one.used_at = now;
        });
        if let Ok(ready) = ready {
            let said = format!(
                "loaded {} {} in {} s ({})",
                load.model.name,
                load.model.quant,
                to_fixed((now - load.started) as f64 / 1000.0, 1),
                bytes(ready.memory)
            );
            self.log(Level::Info, LogSource::Loader, said);
        }
        self.load_ended(load.waits, Ok(()));
    }

    fn load_ended(&mut self, waits: Vec<Waits>, outcome: Result<(), String>) {
        for one in waits {
            match (one, &outcome) {
                (Waits::Answer(key), outcome) => self.answer_loaded(&key, outcome.clone()),
                (Waits::Hand(model), Err(problem)) => {
                    let problem = problem.clone();
                    self.notices.push(Notice::NotLoaded { model, problem });
                }
                (Waits::Hand(_), Ok(())) => {}
            }
        }
    }

    /// Takes a model out of memory, saying why in the log.
    pub fn unload(&mut self, id: &str, why: &str) {
        let Some(one) = self.loaded.get(id).cloned() else {
            return;
        };
        self.loaded.remove(id).ok();
        let said = format!("unloaded {} {why}", one.model);
        self.log(Level::Info, LogSource::Loader, said.trim_end());
    }

    /// Notes an answer written by a loaded model, so its keep-alive starts again and the library
    /// says when it last answered.
    pub(super) fn answered_with(&mut self, id: &str) {
        let now = self.now;
        self.loaded
            .update(id, |one| {
                one.used_at = now;
                one.answers += 1;
            })
            .ok();
        self.models.update(id, |model| model.used = Some(now as f64)).ok();
    }

    pub(super) fn keep_alive(&mut self) {
        self.after(KEEP_ALIVE, Task::KeepAlive);
        let keep = self.prefs.keep_alive;
        if keep <= 0.0 {
            return;
        }
        for one in self.loaded.rows().to_vec() {
            let idle = (self.now - one.used_at) as f64 > keep * 60_000.0;
            if one.state == LoadState::Ready && idle && !self.is_busy(&one.id) {
                self.unload(&one.id, &format!("after {} min idle", number_to_string(keep)));
            }
        }
    }
}
