//! Undo and redo over the scene's objects and its scripts' sources, in one history, after the web's
//! `history.ts`: each change keeps what was there before it, and changes made in quick turn under
//! one `merge` key (a field typed into, a value scrubbed, a script typed in) are one step.

use crate::model::Thing;

/// How many steps back undo reaches.
pub const DEPTH: usize = 200;

/// How long after a change another under the same key joins it, in milliseconds.
pub const JOIN: i64 = 1200;

/// The scripts a step has changed and the source it gives each, in the order first changed.
pub type Sources = Vec<(String, String)>;

/// One step: the objects, and the source of each script changed so far by id. A script missing
/// from a step was not changed up to it, so it still had the source the first change found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub things: Vec<Thing>,
    pub sources: Sources,
}

impl Snapshot {
    pub fn source(&self, id: &str) -> Option<&str> {
        self.sources
            .iter()
            .find(|(one, _)| one == id)
            .map(|(_, source)| source.as_str())
    }

    fn with_script(&self, id: &str, source: &str) -> Snapshot {
        let mut sources = self.sources.clone();
        match sources.iter_mut().find(|(one, _)| one == id) {
            Some(found) => found.1 = source.to_owned(),
            None => sources.push((id.to_owned(), source.to_owned())),
        }
        Snapshot {
            things: self.things.clone(),
            sources,
        }
    }
}

/// The scripts whose source differs between two steps, with the source `to` gives them.
pub fn changed_sources(from: &Snapshot, to: &Snapshot) -> Sources {
    to.sources
        .iter()
        .filter(|(id, source)| from.source(id) != Some(source.as_str()))
        .cloned()
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    pub past: Vec<Snapshot>,
    pub present: Snapshot,
    pub future: Vec<Snapshot>,
}

impl History {
    /// The history with `next` as its present, joined to the step before when `joins`.
    fn move_to(mut self, next: Snapshot, joins: bool) -> History {
        if !joins {
            self.past.push(self.present);
            if self.past.len() > DEPTH {
                self.past.drain(..self.past.len() - DEPTH);
            }
        }
        History {
            past: self.past,
            present: next,
            future: Vec::new(),
        }
    }
}

/// The history with a script's source changed from `before` to `after`, `before` kept for undo;
/// none when nothing changes.
pub fn with_source(current: &History, id: &str, before: &str, after: &str, joins: bool) -> Option<History> {
    if current.present.source(id).unwrap_or(before) == after {
        return None;
    }
    // The step before the first change to a script learns the source it had, so undo can put it back.
    let known = if current.present.source(id).is_some() {
        current.clone()
    } else {
        History {
            present: current.present.with_script(id, before),
            ..current.clone()
        }
    };
    let next = known.present.with_script(id, after);
    Some(known.move_to(next, joins))
}

/// The editor's history, as the web's `useSceneHistory`. Each step returns the scripts it changed,
/// from a change, an undo or a redo, so the app saves them where the scripts are kept.
#[derive(Clone, Debug)]
pub struct SceneHistory {
    pub state: History,
    last: Option<(String, i64)>,
}

impl SceneHistory {
    pub fn new(initial: Vec<Thing>) -> Self {
        Self {
            state: History {
                past: Vec::new(),
                present: Snapshot {
                    things: initial,
                    sources: Vec::new(),
                },
                future: Vec::new(),
            },
            last: None,
        }
    }

    pub fn things(&self) -> &[Thing] {
        &self.state.present.things
    }

    /// The source of each script a step has changed, newer than the kept script until it is saved.
    pub fn sources(&self) -> &Sources {
        &self.state.present.sources
    }

    pub fn can_undo(&self) -> bool {
        !self.state.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.state.future.is_empty()
    }

    fn commit(&mut self, next: History) -> Sources {
        let changed = changed_sources(&self.state.present, &next.present);
        self.state = next;
        changed
    }

    fn joining(&mut self, merge: Option<&str>, now: i64) -> bool {
        let joins = match (merge, &self.last) {
            (Some(key), Some((last, at))) => last == key && now - at < JOIN,
            _ => false,
        };
        self.last = merge.map(|key| (key.to_owned(), now));
        joins
    }

    /// Makes a change at `now`: the next objects, or none for no change.
    pub fn apply(&mut self, next: Option<Vec<Thing>>, merge: Option<&str>, now: i64) -> Sources {
        let joins = self.joining(merge, now);
        let Some(next) = next else {
            return Vec::new();
        };
        let snapshot = Snapshot {
            things: next,
            sources: self.state.present.sources.clone(),
        };
        let before = self.state.present.clone();
        self.state = std::mem::take(&mut self.state).move_to(snapshot, joins);
        changed_sources(&before, &self.state.present)
    }

    /// Changes a script's source from `before` (what it holds now) to `after`, as one step of undo.
    pub fn apply_source(&mut self, id: &str, before: &str, after: &str, merge: Option<&str>, now: i64) -> Sources {
        let joins = self.joining(merge, now);
        match with_source(&self.state, id, before, after, joins) {
            Some(next) => self.commit(next),
            None => Vec::new(),
        }
    }

    pub fn undo(&mut self) -> Sources {
        self.last = None;
        let Some(previous) = self.state.past.last().cloned() else {
            return Vec::new();
        };
        let mut future = vec![self.state.present.clone()];
        future.extend(self.state.future.iter().cloned());
        let next = History {
            past: self.state.past[..self.state.past.len() - 1].to_vec(),
            present: previous,
            future,
        };
        self.commit(next)
    }

    pub fn redo(&mut self) -> Sources {
        self.last = None;
        let Some(next) = self.state.future.first().cloned() else {
            return Vec::new();
        };
        let mut past = self.state.past.clone();
        past.push(self.state.present.clone());
        let moved = History {
            past,
            present: next,
            future: self.state.future[1..].to_vec(),
        };
        self.commit(moved)
    }
}

/// The objects with the one under `id` changed by `patch`.
pub fn patch_thing(things: &[Thing], id: &str, patch: impl Fn(&mut Thing)) -> Vec<Thing> {
    things
        .iter()
        .map(|thing| {
            let mut thing = thing.clone();
            if thing.id == id {
                patch(&mut thing);
            }
            thing
        })
        .collect()
}
