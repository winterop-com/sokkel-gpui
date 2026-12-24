//! Undo and redo for what an editor works on.

use gpui::Keystroke;

/// What a key press asks of a history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryKey {
    Undo,
    Redo,
}

/// What a key press asks of a history: Command or Control with Z undoes, with Shift and Z, or
/// Control with Y, redoes; `None` for anything else.
pub fn history_key(press: &Keystroke) -> Option<HistoryKey> {
    let held = press.modifiers;
    if !(held.platform || held.control) || held.alt {
        return None;
    }
    match press.key.as_str() {
        "z" if held.shift => Some(HistoryKey::Redo),
        "z" => Some(HistoryKey::Undo),
        "y" if held.control && !held.shift => Some(HistoryKey::Redo),
        _ => None,
    }
}

/// A value with what it was before and what an undo took back.
#[derive(Clone, Debug)]
pub struct GraphHistory<T> {
    past: Vec<T>,
    present: T,
    future: Vec<T>,
    /// The group the last change belongs to; a change in the same group joins it rather than
    /// adding a step.
    group: Option<String>,
    revision: u64,
    limit: usize,
}

impl<T: Clone + PartialEq> GraphHistory<T> {
    /// A history of `value`, keeping at most 100 steps to undo.
    pub fn new(value: T) -> Self {
        Self {
            past: Vec::new(),
            present: value,
            future: Vec::new(),
            group: None,
            revision: 0,
            limit: 100,
        }
    }

    /// Earlier values to start with, oldest first, as when a document is reopened with its history.
    pub fn with_past(mut self, past: Vec<T>) -> Self {
        self.past = past;
        self
    }

    /// The most steps kept to undo.
    pub fn limit(mut self, limit: usize) -> Self {
        self.limit = limit.max(1);
        self
    }

    pub fn value(&self) -> &T {
        &self.present
    }

    /// Changes the value as one step to undo. A change that leaves the value as it was adds
    /// nothing. Every change given the same `merge` key in a row, such as the keystrokes typed into
    /// one field, is one step.
    pub fn set(&mut self, value: T, merge: Option<&str>) {
        if value == self.present {
            return;
        }
        let group = merge.map(str::to_owned);
        if group.is_some() && group == self.group {
            self.present = value;
            self.future.clear();
            return;
        }
        self.past.push(std::mem::replace(&mut self.present, value));
        if self.past.len() > self.limit {
            let over = self.past.len() - self.limit;
            self.past.drain(..over);
        }
        self.future.clear();
        self.group = group;
    }

    /// Changes the value in place as one step to undo, as `set` does.
    pub fn update(&mut self, merge: Option<&str>, change: impl FnOnce(&mut T)) {
        let mut next = self.present.clone();
        change(&mut next);
        self.set(next, merge);
    }

    /// Takes back the last step; false when there was none.
    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.past.pop() else {
            return false;
        };
        self.future.insert(0, std::mem::replace(&mut self.present, previous));
        self.group = None;
        self.revision += 1;
        true
    }

    /// Brings back the step an undo took; false when there was none.
    pub fn redo(&mut self) -> bool {
        if self.future.is_empty() {
            return false;
        }
        let next = self.future.remove(0);
        self.past.push(std::mem::replace(&mut self.present, next));
        self.group = None;
        self.revision += 1;
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// Starts over from `value`, with nothing to undo.
    pub fn reset(&mut self, value: T) {
        self.past.clear();
        self.future.clear();
        self.present = value;
        self.group = None;
        self.revision += 1;
    }

    /// Changes on every undo, redo and reset: a form keyed on it shows the value they brought back.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Answers an undo or a redo key; false for any other press. Hear it with `on_key_down` on what
    /// holds the editor, so a text field in it keeps its own undo.
    pub fn answer(&mut self, press: &Keystroke) -> bool {
        match history_key(press) {
            Some(HistoryKey::Undo) => self.undo(),
            Some(HistoryKey::Redo) => self.redo(),
            None => return false,
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_undoes_and_redoes() {
        let mut history = GraphHistory::new(1);
        history.set(2, None);
        history.set(3, None);
        assert!(history.undo());
        assert_eq!(*history.value(), 2);
        assert!(history.redo());
        assert_eq!(*history.value(), 3);
        assert!(!history.redo());
        assert_eq!(history.revision(), 2);
    }

    #[test]
    fn changes_merged_under_one_key_are_one_step() {
        let mut history = GraphHistory::new(String::new());
        for typed in ["n", "ni", "nig"] {
            history.set(typed.to_owned(), Some("name"));
        }
        history.undo();
        assert_eq!(history.value(), "");
    }

    #[test]
    fn a_change_to_the_same_value_adds_nothing() {
        let mut history = GraphHistory::new(1);
        history.set(1, None);
        assert!(!history.can_undo());
    }

    #[test]
    fn the_keys_read_as_the_web_reads_them() {
        let asks = |keys: &'static str| history_key(&Keystroke::parse(keys).unwrap());
        assert_eq!(asks("cmd-z"), Some(HistoryKey::Undo));
        assert_eq!(asks("ctrl-z"), Some(HistoryKey::Undo));
        assert_eq!(asks("cmd-shift-z"), Some(HistoryKey::Redo));
        assert_eq!(asks("ctrl-y"), Some(HistoryKey::Redo));
        assert_eq!(asks("cmd-y"), None);
        assert_eq!(asks("z"), None);
        assert_eq!(asks("cmd-alt-z"), None);
    }
}
