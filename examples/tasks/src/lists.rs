//! The lists tasks are read in, and the orders they stand in.

use std::cmp::Ordering;

use sokkel_gpui::{Day, Icon, Moved, icons};

use crate::data::Task;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holds {
    All,
    DueNow,
    DueLater,
    Project,
}

/// A list in the rail. A project's has the project's name for its id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct List {
    pub id: &'static str,
    pub label: &'static str,
    pub icon: Icon,
    holds: Holds,
}

const fn list(id: &'static str, label: &'static str, icon: Icon, holds: Holds) -> List {
    List { id, label, icon, holds }
}

pub const LISTS: [List; 6] = [
    list("inbox", "Inbox", icons::INBOX, Holds::All),
    list("today", "Today", icons::SUN, Holds::DueNow),
    list("upcoming", "Upcoming", icons::CALENDAR_DAYS, Holds::DueLater),
    list("harbor", "harbor", icons::FOLDER, Holds::Project),
    list("juniper", "juniper", icons::FOLDER, Holds::Project),
    list("larkspur", "larkspur", icons::FOLDER, Holds::Project),
];

impl List {
    pub fn of(id: &str) -> Option<Self> {
        LISTS.into_iter().find(|list| list.id == id)
    }

    pub fn is_project(self) -> bool {
        self.holds == Holds::Project
    }

    pub fn holds(self, task: &Task, today: Day) -> bool {
        match self.holds {
            Holds::All => true,
            Holds::DueNow => task.due.is_some_and(|due| due <= today),
            Holds::DueLater => task.due.is_some_and(|due| due > today),
            Holds::Project => task.project == self.id,
        }
    }

    /// When a task added here is due.
    pub fn due(self, today: Day) -> Option<Day> {
        match self.holds {
            Holds::DueNow => Some(today),
            Holds::DueLater => Some(today.plus(1)),
            Holds::All | Holds::Project => None,
        }
    }
}

/// Open tasks first, by the day they are due, those with none after.
pub fn by_due(left: &Task, right: &Task) -> Ordering {
    let key = |task: &Task| (task.done(), task.due.is_none(), task.due, task.title.to_lowercase());
    key(left).cmp(&key(right))
}

/// The person's own order.
pub fn by_rank(left: &Task, right: &Task) -> Ordering {
    left.rank.total_cmp(&right.rank)
}

/// The rank that puts a task between the two it lands between.
pub fn rank_between(before: Option<&Task>, after: Option<&Task>) -> f64 {
    match (before, after) {
        (Some(before), Some(after)) => (before.rank + after.rank) / 2.0,
        (Some(before), None) => before.rank + 1.0,
        (None, Some(after)) => after.rank - 1.0,
        (None, None) => 0.0,
    }
}

/// The rank of a row moved among `shown`, between the rows it lands beside.
pub fn rank_moved(shown: &[Task], moved: &Moved) -> f64 {
    let others: Vec<&Task> = shown.iter().filter(|task| *task.id != *moved.id).collect();
    let before = moved.to.checked_sub(1).and_then(|at| others.get(at).copied());
    rank_between(before, others.get(moved.to).copied())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::seed;

    const TODAY: Day = Day(20_775);

    fn ids(mut tasks: Vec<Task>, order: fn(&Task, &Task) -> Ordering) -> Vec<String> {
        tasks.sort_by(order);
        tasks.into_iter().map(|task| task.id).collect()
    }

    #[test]
    fn lists_hold_what_is_theirs() {
        let tasks = seed(TODAY);
        let open = |id: &str| {
            let list = List::of(id).unwrap();
            let held = tasks.iter().filter(|task| !task.done() && list.holds(task, TODAY));
            held.count()
        };
        let counts = LISTS.map(|list| open(list.id));
        assert_eq!(counts, [11, 4, 5, 4, 4, 3]);
    }

    #[test]
    fn the_soonest_due_stand_first_and_the_done_last() {
        assert_eq!(
            ids(seed(TODAY), by_due),
            [1, 3, 4, 2, 8, 5, 6, 7, 9, 10, 11, 12, 13, 14].map(|nth| format!("task-{nth}"))
        );
    }

    #[test]
    fn a_moved_row_ranks_between_those_it_lands_beside() {
        let tasks = seed(TODAY);
        let moved = |from: usize, to: usize| {
            let id = tasks[from].id.clone().into();
            rank_moved(&tasks, &Moved { id, from, to })
        };
        assert_eq!(moved(0, 2), 3.5);
        assert_eq!(moved(4, 1), 1.5);
        assert_eq!(moved(4, 0), 0.0);
        assert_eq!(moved(0, 13), 15.0);
    }
}
