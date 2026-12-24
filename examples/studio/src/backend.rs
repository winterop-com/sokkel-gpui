//! The workspace on the simulated backend, as the web's `backend.ts` keeps it: the files as saved,
//! the runs started here, the values tried against schemas, where the boxes of each pipeline's graph
//! were moved to, and the reader's settings with their tabs.
//!
//! Every call takes the moment it is made at. A run moves on as `tick` comes to the moments its
//! timers would fire: its first step `LATENCY` after it is made, as the web's waits for the store's
//! answer.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use tidevann_shared::backend::LATENCY;

use crate::js::base36;
use crate::model::{FileKind, Prefs, Project, Run, RunState, WorkFile, file_order, kind_of};
use crate::seed::{SAMPLES, seed_files, template};
use crate::simulate::{Due, Going, cancelled, start_run};

/// Where a tab leads: a file's page, or a table's rows.
pub fn tab_path(id: &str) -> String {
    match id.strip_prefix("table:") {
        Some(table) => format!("table/{table}"),
        None => format!("file/{id}"),
    }
}

/// Where the boxes of a pipeline's graph were moved to, by step.
pub type Positions = BTreeMap<String, (f32, f32)>;

/// What is kept for the next start; no files while they are as the demo started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    files: Option<Vec<WorkFile>>,
    runs: Vec<Run>,
    samples: Option<BTreeMap<String, String>>,
    layouts: BTreeMap<String, Positions>,
    prefs: Prefs,
}

/// What `tick` has yet to do: a run's first step after the store answers, or a step's timer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wait {
    Begin,
    Step(Due),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Timer {
    at: i64,
    /// The order timers were set in, which settles two due at once.
    seq: u64,
    run: String,
    wait: Wait,
}

/// The studio's data.
#[derive(Debug, Default)]
pub struct Backend {
    /// The files as saved.
    pub files: Vec<WorkFile>,
    /// The runs, the newest made first.
    pub runs: Vec<Run>,
    /// The value tried against each schema, by the schema file's id.
    pub samples: BTreeMap<String, String>,
    /// By the pipeline file's id.
    pub layouts: BTreeMap<String, Positions>,
    pub prefs: Prefs,
    changed: bool,
    /// How many rows were made, for the next one's id.
    made: u64,
    seq: u64,
    timers: Vec<Timer>,
    going: HashMap<String, Going>,
    /// The runs started since the backend was made; any other run still going was left so.
    begun: HashSet<String>,
}

impl Backend {
    pub fn seeded() -> Self {
        Self {
            files: seed_files(),
            samples: seeded_samples(),
            ..Self::default()
        }
    }

    pub fn kept(&self) -> Kept {
        Kept {
            files: self.changed.then(|| self.files.clone()),
            runs: self.runs.clone(),
            samples: Some(self.samples.clone()).filter(|samples| *samples != seeded_samples()),
            layouts: self.layouts.clone(),
            prefs: self.prefs.clone(),
        }
    }

    pub fn restore(&mut self, kept: Kept) {
        self.changed = kept.files.is_some();
        if let Some(files) = kept.files {
            self.files = files;
        }
        if let Some(samples) = kept.samples {
            self.samples = samples;
        }
        (self.runs, self.layouts, self.prefs) = (kept.runs, kept.layouts, kept.prefs);
    }

    /// A new row's id in a collection.
    fn new_id(&mut self, collection: &str, now: i64) -> String {
        self.made += 1;
        format!("{collection}-{}-{}", base36(now), self.made)
    }

    fn set_timer(&mut self, at: i64, run: &str, wait: Wait) {
        self.seq += 1;
        self.timers.push(Timer {
            at,
            seq: self.seq,
            run: run.to_owned(),
            wait,
        });
    }

    /// A saved file.
    pub fn file(&self, id: &str) -> Option<&WorkFile> {
        self.files.iter().find(|file| file.id == id)
    }

    /// The runs, the latest first by number, as the studio lists them.
    pub fn runs_newest(&self) -> Vec<&Run> {
        let mut runs: Vec<&Run> = self.runs.iter().collect();
        runs.sort_by_key(|run| std::cmp::Reverse(run.number));
        runs
    }

    /// The run a file was started in last.
    pub fn latest_of(&self, file: &str) -> Option<&Run> {
        let runs = self.runs.iter().filter(|run| run.file == file);
        runs.max_by_key(|run| run.number)
    }

    /// Saves a file's text.
    pub fn save(&mut self, id: &str, text: &str, now: i64) -> Result<(), String> {
        let Some(file) = self.files.iter_mut().find(|file| file.id == id) else {
            return Err(format!("No files with the id {id}."));
        };
        (file.text, file.updated, self.changed) = (text.to_owned(), now, true);
        Ok(())
    }

    /// Makes a tab the shown one, adding it to the strip, as its page opens.
    pub fn show(&mut self, id: &str) {
        if self.prefs.active.as_deref() == Some(id) && self.prefs.tabs.iter().any(|tab| tab == id) {
            return;
        }
        self.prefs.active = Some(id.to_owned());
        if !self.prefs.tabs.iter().any(|tab| tab == id) {
            self.prefs.tabs.push(id.to_owned());
        }
    }

    /// Closes tabs as they are, and answers with where to go when the shown tab closed: the tab in its
    /// place, or the first page when none is left.
    pub fn close(&mut self, ids: &[String]) -> Option<String> {
        let tabs: Vec<String> = self
            .prefs
            .tabs
            .iter()
            .filter(|tab| !ids.contains(tab))
            .cloned()
            .collect();
        match self.prefs.active.clone().filter(|active| ids.contains(active)) {
            Some(active) => {
                let at = self.prefs.tabs.iter().position(|tab| *tab == active);
                let next = match at {
                    Some(at) if !tabs.is_empty() => tabs.get(at.min(tabs.len() - 1)).cloned(),
                    _ => None,
                };
                self.prefs.tabs = tabs;
                self.prefs.active = next.clone();
                Some(next.map_or_else(String::new, |next| tab_path(&next)))
            }
            None => {
                self.prefs.tabs = tabs;
                None
            }
        }
    }

    /// Makes a file of a kind in a project from its kind's template, named `name` and its
    /// extension.
    pub fn create_file(&mut self, project: Project, kind: FileKind, name: &str, now: i64) -> WorkFile {
        let file = WorkFile {
            id: self.new_id("files", now),
            project,
            kind,
            name: format!("{name}{}", kind_of(kind).extension),
            text: template(kind, name, project),
            updated: now,
            rank: None,
        };
        self.changed = true;
        self.files.insert(0, file.clone());
        file
    }

    /// Renames a file, its extension kept.
    pub fn rename_file(&mut self, id: &str, name: &str) {
        if let Some(file) = self.files.iter_mut().find(|file| file.id == id) {
            self.changed = true;
            file.name = format!("{name}{}", kind_of(file.kind).extension);
        }
    }

    /// Moves a file into a project, at `index` among the files of its kind there (counted without
    /// it), or at the end; every file there is ranked in the order that makes.
    pub fn move_file(&mut self, id: &str, project: Project, index: Option<usize>) {
        let Some(file) = self.file(id).cloned() else {
            return;
        };
        self.changed = true;
        let mut group: Vec<WorkFile> = self
            .files
            .iter()
            .filter(|one| one.project == project && one.kind == file.kind && one.id != id)
            .cloned()
            .collect();
        group.sort_by(file_order);
        let at = index.unwrap_or(group.len()).min(group.len());
        group.insert(at, WorkFile { project, ..file });
        for (rank, one) in group.iter().enumerate() {
            let rank = rank as i64;
            if let Some(kept) = self.files.iter_mut().find(|kept| kept.id == one.id) {
                if one.id == id {
                    kept.project = project;
                    kept.rank = Some(rank);
                } else if one.rank != Some(rank) {
                    kept.rank = Some(rank);
                }
            }
        }
    }

    /// Deletes a file and closes its tab; answers with where to go when it was the shown one.
    pub fn delete_file(&mut self, id: &str) -> Option<String> {
        self.changed = true;
        self.files.retain(|file| file.id != id);
        self.close(&[id.to_owned()])
    }

    /// Runs a pipeline from its text as it stands, and answers with the run as first stored, or with
    /// why it did not start.
    pub fn run(&mut self, id: &str, text: &str, now: i64) -> Result<Run, String> {
        let Some(file) = self.file(id).cloned() else {
            return Err(format!("No files with the id {id}."));
        };
        let number = self.runs.iter().map(|run| run.number).max().unwrap_or(0) + 1;
        let (mut run, mut going) = start_run(&file, text, number, text != file.text, now)?;
        run.id = self.new_id("runs", now);
        going.stored_as(&run.id);
        self.runs.insert(0, run.clone());
        self.going.insert(run.id.clone(), going);
        self.set_timer(now + LATENCY as i64, &run.id, Wait::Begin);
        Ok(run)
    }

    /// Stops a run that is going at `now`: the step running and those ahead are cancelled. A run
    /// left going by a reload, whose steps nothing moves any more, is cancelled the same way.
    pub fn cancel(&mut self, id: &str, now: i64) {
        let Some(run) = self.runs.iter().find(|run| run.id == id) else {
            return;
        };
        let timer = self.going.get(id).is_some_and(|going| going.timer);
        // A run of this backend with no timer has just finished.
        if run.state != RunState::Running || (!timer && self.begun.contains(id)) {
            return;
        }
        self.timers
            .retain(|one| !(one.run == id && matches!(one.wait, Wait::Step(_))));
        if let Some(going) = self.going.get_mut(id) {
            going.timer = false;
        }
        let patch = cancelled(run, now);
        if let Some(run) = self.runs.iter_mut().find(|run| run.id == id) {
            patch.apply(run);
        }
    }

    /// When the next timer fires, if one is set.
    pub fn next_due(&self) -> Option<i64> {
        self.timers.iter().map(|timer| timer.at).min()
    }

    /// Fires every timer due by `now`, each at its own moment, in the order they were set.
    pub fn tick(&mut self, now: i64) {
        while let Some(at) = self
            .timers
            .iter()
            .enumerate()
            .filter(|(_, timer)| timer.at <= now)
            .min_by_key(|(_, timer)| (timer.at, timer.seq))
            .map(|(at, _)| at)
        {
            let timer = self.timers.remove(at);
            let Some(mut going) = self.going.remove(&timer.run) else {
                continue;
            };
            let Some(stored) = self.runs.iter_mut().find(|run| run.id == timer.run) else {
                continue;
            };
            let due = match timer.wait {
                Wait::Begin => {
                    self.begun.insert(timer.run.clone());
                    going.next(0, timer.at, stored)
                }
                Wait::Step(due) => going.fire(due, timer.at, stored),
            };
            self.going.insert(timer.run.clone(), going);
            if let Some(due) = due {
                self.set_timer(due.at, &timer.run, Wait::Step(due));
            }
        }
    }
}

fn seeded_samples() -> BTreeMap<String, String> {
    SAMPLES
        .iter()
        .map(|(id, text)| ((*id).to_owned(), (*text).to_owned()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::StepState;

    const NOW: i64 = 1_794_992_400_000;

    #[test]
    fn files_are_made_named_moved_and_deleted_as_the_web_does() {
        let mut backend = Backend::seeded();
        let made = backend.create_file(Project::Juniper, FileKind::Query, "stock-alerts", NOW);
        assert_eq!(made.id, "files-mwlw4o00-1");
        assert_eq!(made.name, "stock-alerts.sql");
        assert_eq!(made.text, "-- stock-alerts\nSELECT *\nFROM runs\nLIMIT 20\n");
        assert_eq!(backend.files[0].id, made.id);
        backend.rename_file(&made.id, "low-stock");
        assert_eq!(
            backend.file(&made.id).map(|file| file.name.as_str()),
            Some("low-stock.sql")
        );

        backend.move_file("harbor-import-orders", Project::Juniper, Some(1));
        let ranked = |backend: &Backend, id: &str| backend.file(id).map(|file| (file.project, file.rank));
        assert_eq!(
            ranked(&backend, "juniper-rebuild-index"),
            Some((Project::Juniper, Some(0)))
        );
        assert_eq!(
            ranked(&backend, "harbor-import-orders"),
            Some((Project::Juniper, Some(1)))
        );
        assert_eq!(
            ranked(&backend, "juniper-sync-inventory"),
            Some((Project::Juniper, Some(2)))
        );
        backend.move_file("juniper-sync-inventory", Project::Juniper, None);
        assert_eq!(
            ranked(&backend, "juniper-sync-inventory"),
            Some((Project::Juniper, Some(2)))
        );

        backend.show("harbor-order-schema");
        assert_eq!(
            backend.delete_file("harbor-order-schema"),
            Some("file/juniper-slow-steps".to_owned())
        );
        assert_eq!(backend.prefs.tabs, ["harbor-nightly-export", "juniper-slow-steps"]);
    }

    #[test]
    fn tabs_open_and_close_as_the_web_does() {
        let mut backend = Backend::seeded();
        backend.show("table:runs");
        assert_eq!(backend.prefs.active.as_deref(), Some("table:runs"));
        assert_eq!(backend.prefs.tabs.len(), 4);
        assert_eq!(backend.close(&["juniper-slow-steps".to_owned()]), None);
        assert_eq!(
            backend.close(&["table:runs".to_owned()]),
            Some("file/harbor-order-schema".to_owned())
        );
        let all = backend.prefs.tabs.clone();
        assert_eq!(backend.close(&all), Some(String::new()));
        assert_eq!(backend.prefs.active, None);
    }

    #[test]
    fn only_what_changed_is_kept() {
        let mut backend = Backend::seeded();
        assert_eq!(backend.kept(), Kept::default());
        backend.save("larkspur-runs-by-owner", "SELECT 1", NOW).unwrap();
        assert!(backend.save("gone", "", NOW).is_err());
        let mut next = Backend::seeded();
        next.restore(backend.kept());
        assert_eq!(next.file("larkspur-runs-by-owner").unwrap().text, "SELECT 1");
        assert_eq!(next.kept(), backend.kept());
    }

    #[test]
    fn a_run_moves_as_its_timers_fire() {
        let mut backend = Backend::seeded();
        let text = backend.file("juniper-sync-inventory").unwrap().text.clone();
        let run = backend.run("juniper-sync-inventory", &text, NOW).unwrap();
        assert_eq!((run.id.as_str(), run.number, run.draft), ("runs-mwlw4o00-1", 1, false));
        assert_eq!(backend.next_due(), Some(NOW + LATENCY as i64));
        backend.tick(NOW + LATENCY as i64);
        assert_eq!(backend.runs[0].steps[0].state, StepState::Running);
        backend.tick(NOW + 60_000);
        assert_eq!(backend.runs[0].state, RunState::Succeeded);
        assert_eq!(backend.next_due(), None);
        assert!(backend.run("gone", &text, NOW).is_err());
    }
}
