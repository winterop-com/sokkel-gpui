//! The tasks and the preferences as the demo starts, after the web's `data.ts`.

use serde::{Deserialize, Serialize};
use sokkel_gpui::{Day, WeekStart};
use tidevann_shared::backend::Row;

pub const PEOPLE: [&str; 4] = ["ada", "grace", "linus", "margaret"];
pub const PROJECTS: [&str; 3] = ["harbor", "juniper", "larkspur"];

/// Where a task stands: the board's columns, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskState {
    Todo,
    Doing,
    Done,
}

pub const STATES: [TaskState; 3] = [TaskState::Todo, TaskState::Doing, TaskState::Done];

impl TaskState {
    pub fn id(self) -> &'static str {
        match self {
            TaskState::Todo => "todo",
            TaskState::Doing => "doing",
            TaskState::Done => "done",
        }
    }

    pub fn of(id: &str) -> Option<Self> {
        STATES.into_iter().find(|state| state.id() == id)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub title: String,
    #[serde(with = "written")]
    pub due: Option<Day>,
    pub assignee: String,
    pub project: String,
    pub state: TaskState,
    /// Its place in the person's own order, lowest first; a list in that order and each board
    /// column follow it.
    pub rank: f64,
}

/// A day as `YYYY-MM-DD`.
mod written {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use sokkel_gpui::Day;

    pub fn serialize<S: Serializer>(day: &Option<Day>, to: S) -> Result<S::Ok, S::Error> {
        day.map(|day| day.to_string()).serialize(to)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Day>, D::Error> {
        Ok(Option::<String>::deserialize(from)?.and_then(|text| Day::parse(&text)))
    }
}

impl Row for Task {
    fn id(&self) -> &str {
        &self.id
    }
}

impl Task {
    pub fn done(&self) -> bool {
        self.state == TaskState::Done
    }
}

type Seed = (&'static str, Option<i32>, &'static str, &'static str, TaskState);

/// A title, how many days from today it is due, an assignee, a project and a state.
#[rustfmt::skip]
const SEED: [Seed; 14] = [
    ("Rerun nightly-export for last week", Some(-1), "ada", "harbor", TaskState::Todo),
    ("Review the failed sync-inventory runs", Some(0), "grace", "harbor", TaskState::Doing),
    ("Add a validate step to import-orders", Some(0), "linus", "juniper", TaskState::Todo),
    ("Draft the wording of send-digest", Some(0), "margaret", "larkspur", TaskState::Todo),
    ("Speed up rebuild-index on the worker", Some(2), "linus", "juniper", TaskState::Doing),
    ("Move notify to the new scheduler", Some(3), "ada", "larkspur", TaskState::Todo),
    ("Write the runbook for the api service", Some(5), "grace", "harbor", TaskState::Todo),
    ("Retry import-orders from the upload step", Some(1), "margaret", "juniper", TaskState::Todo),
    ("Archive the cancelled runs from last month", Some(9), "ada", "harbor", TaskState::Todo),
    ("Pick a time for the weekly send-digest", None, "margaret", "larkspur", TaskState::Todo),
    ("Split transform into two steps", None, "linus", "juniper", TaskState::Todo),
    ("Clean up skipped runs in larkspur", Some(-3), "grace", "larkspur", TaskState::Done),
    ("Set up alerts for failed uploads", Some(-2), "ada", "harbor", TaskState::Done),
    ("Rename the fetch step in sync-inventory", Some(-1), "linus", "juniper", TaskState::Done),
];

pub fn seed(today: Day) -> Vec<Task> {
    let rows = SEED.into_iter().zip(1..);
    rows.map(|((title, days, assignee, project, state), nth)| Task {
        id: format!("task-{nth}"),
        title: title.to_owned(),
        due: days.map(|days| today.plus(days)),
        assignee: assignee.to_owned(),
        project: project.to_owned(),
        state,
        rank: f64::from(nth),
    })
    .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum View {
    List,
    Board,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Order {
    Due,
    Mine,
}

/// What the person chose in the settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Prefs {
    /// The list the app opens on.
    pub start_list: String,
    /// Whether lists show the tasks already done.
    pub show_done: bool,
    pub view: View,
    pub order: Order,
    /// Whether the due date's calendar starts its weeks on a Sunday rather than a Monday.
    pub sunday_first: bool,
    /// Who a task from the quick add is given to.
    pub assignee: String,
    /// The project a task added outside a project's list goes into.
    pub project: String,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            start_list: "inbox".to_owned(),
            show_done: false,
            view: View::List,
            order: Order::Mine,
            sunday_first: false,
            assignee: "ada".to_owned(),
            project: "harbor".to_owned(),
        }
    }
}

impl Prefs {
    pub fn week_start(&self) -> WeekStart {
        if self.sunday_first {
            WeekStart::Sunday
        } else {
            WeekStart::Monday
        }
    }
}
