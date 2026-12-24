//! The backend an app makes believe it has, after sokkel-ui's `examples/shared/backend`: rows by
//! their ids, changed at once, and whether the changes are saved, which takes a moment as a
//! server's answer would. [`crate::Frame::follow`] ties the two together. A reset is the app
//! started anew, so nothing here has one.

use gpui::SharedString;

/// How long a change takes to be saved, in milliseconds.
pub const LATENCY: u64 = 150;

pub trait Row: Clone {
    fn id(&self) -> &str;
}

/// What the backend answers a change with: the row, or why it was refused.
pub type Answer<T> = Result<T, SharedString>;

/// Rows of one kind, the newest first.
#[derive(Clone, Debug)]
pub struct Collection<T> {
    name: &'static str,
    rows: Vec<T>,
    changed: bool,
    made: usize,
}

impl<T: Row> Collection<T> {
    /// The rows the demo starts with; `name` is what a refusal calls them.
    pub fn new(name: &'static str, seed: Vec<T>) -> Self {
        Self {
            name,
            rows: seed,
            changed: false,
            made: 0,
        }
    }

    pub fn rows(&self) -> &[T] {
        &self.rows
    }

    pub fn get(&self, id: &str) -> Option<&T> {
        self.rows.iter().find(|row| row.id() == id)
    }

    /// Adds the row `make` makes under an id no other row has.
    pub fn create(&mut self, make: impl FnOnce(String) -> T) -> Answer<T> {
        let id = loop {
            self.made += 1;
            let id = format!("{}-new-{}", self.name, self.made);
            if self.get(&id).is_none() {
                break id;
            }
        };
        let row = make(id);
        self.insert([row.clone()])?;
        Ok(row)
    }

    /// Adds rows under ids of their own, as one change.
    pub fn insert(&mut self, rows: impl IntoIterator<Item = T>) -> Answer<()> {
        self.rows.splice(0..0, rows);
        self.changed = true;
        Ok(())
    }

    pub fn update(&mut self, id: &str, change: impl FnOnce(&mut T)) -> Answer<T> {
        let Some(row) = self.rows.iter_mut().find(|row| row.id() == id) else {
            return Err(format!("No {} with the id {id}.", self.name).into());
        };
        change(row);
        self.changed = true;
        Ok(row.clone())
    }

    /// Puts `row` in the place of the one with its id, or adds it where there is none.
    pub fn upsert(&mut self, row: T) -> Answer<T> {
        match self.get(row.id()) {
            Some(_) => self.update(row.id(), |one| *one = row.clone()),
            None => self.insert([row.clone()]).map(|()| row),
        }
    }

    pub fn remove(&mut self, id: &str) -> Answer<()> {
        self.rows.retain(|row| row.id() != id);
        self.changed = true;
        Ok(())
    }

    /// The rows to keep for the next start; none while they are the demo's own, which are made anew
    /// for the day it starts on.
    pub fn kept(&self) -> Option<Vec<T>> {
        self.changed.then(|| self.rows.clone())
    }

    /// Puts back what [`Collection::kept`] gave.
    pub fn restore(&mut self, kept: Option<Vec<T>>) {
        if let Some(rows) = kept {
            (self.rows, self.changed) = (rows, true);
        }
    }
}

/// Where the app's changes stand.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Saving {
    #[default]
    Saved,
    Saving,
    /// The last one was refused, and why.
    Failed(SharedString),
}

/// Follows the changes until each is answered.
#[derive(Clone, Debug, Default)]
pub(crate) struct Changes {
    pending: usize,
    pub saving: Saving,
}

impl Changes {
    pub fn sent(&mut self) {
        self.pending += 1;
        self.saving = Saving::Saving;
    }

    pub fn answered(&mut self, refusal: Option<SharedString>) {
        // a reset forgets what was on its way
        self.pending = self.pending.saturating_sub(1);
        match refusal {
            Some(why) => self.saving = Saving::Failed(why),
            None if self.pending == 0 && self.saving == Saving::Saving => self.saving = Saving::Saved,
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    struct Item(String, u32);

    impl Row for Item {
        fn id(&self) -> &str {
            &self.0
        }
    }

    fn item(id: &str, count: u32) -> Item {
        Item(id.to_owned(), count)
    }

    #[test]
    fn rows_change_by_their_ids() {
        let mut items = Collection::new("items", vec![item("a", 1)]);
        assert_eq!(items.kept(), None);
        assert_eq!(items.update("a", |row| row.1 = 2), Ok(item("a", 2)));
        assert_eq!(items.update("z", |_| {}), Err("No items with the id z.".into()));
        assert_eq!(items.upsert(item("b", 5)), Ok(item("b", 5)));
        assert_eq!(items.upsert(item("b", 6)), Ok(item("b", 6)));
        assert_eq!(items.create(|id| Item(id, 7)), Ok(item("items-new-1", 7)));
        assert_eq!(items.rows(), [item("items-new-1", 7), item("b", 6), item("a", 2)]);
        items.remove("b").unwrap();
        assert_eq!(items.kept().map(|rows| rows.len()), Some(2));
    }

    #[test]
    fn a_new_id_is_none_that_was_kept() {
        let mut items = Collection::new("items", Vec::new());
        items.restore(Some(vec![item("items-new-1", 1)]));
        assert_eq!(items.create(|id| Item(id, 2)).unwrap().0, "items-new-2");
    }

    #[test]
    fn saving_follows_the_changes() {
        let mut changes = Changes::default();
        changes.sent();
        changes.sent();
        changes.answered(None);
        assert_eq!(changes.saving, Saving::Saving);
        changes.answered(None);
        assert_eq!(changes.saving, Saving::Saved);
        changes.sent();
        changes.answered(Some("No room.".into()));
        assert_eq!(changes.saving, Saving::Failed("No room.".into()));
        changes.sent();
        changes.answered(None);
        assert_eq!(changes.saving, Saving::Saved);
    }
}
