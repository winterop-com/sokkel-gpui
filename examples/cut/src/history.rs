//! Undo and redo: each change keeps the edit before it, and changes made in quick turn under one
//! key, such as the letters typed in a field, are one step.

use std::sync::Arc;

use crate::model::Edit;

/// How many steps back undo reaches.
const DEPTH: usize = 200;

/// How long after a change another under its key joins it, in milliseconds.
const JOIN: i64 = 1200;

#[derive(Clone, Debug)]
pub struct History {
    past: Vec<Arc<Edit>>,
    present: Arc<Edit>,
    /// What was undone, the last first to come back at the end.
    future: Vec<Arc<Edit>>,
    last: Option<(String, i64)>,
}

impl History {
    pub fn new(edit: Arc<Edit>) -> Self {
        Self {
            past: Vec::new(),
            present: edit,
            future: Vec::new(),
            last: None,
        }
    }

    pub fn edit(&self) -> &Arc<Edit> {
        &self.present
    }

    /// Makes `next` the edit at `now`; none is no change, though it ends or carries on a key's turn.
    pub fn apply(&mut self, next: Option<Edit>, key: Option<String>, now: i64) {
        let joins = key.is_some()
            && self
                .last
                .as_ref()
                .is_some_and(|(last, at)| Some(last) == key.as_ref() && now - at < JOIN);
        self.last = key.map(|key| (key, now));
        let Some(next) = next else { return };
        let before = std::mem::replace(&mut self.present, Arc::new(next));
        if !joins {
            self.past.push(before);
            let over = self.past.len().saturating_sub(DEPTH);
            self.past.drain(..over);
        }
        self.future.clear();
    }

    pub fn undo(&mut self) {
        self.last = None;
        if let Some(before) = self.past.pop() {
            self.future.push(std::mem::replace(&mut self.present, before));
        }
    }

    pub fn redo(&mut self) {
        self.last = None;
        if let Some(after) = self.future.pop() {
            self.past.push(std::mem::replace(&mut self.present, after));
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
}
