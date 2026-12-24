//! The app's state and its frame: the rail of its lists, the trail, the list the address names and
//! the status line.

use gpui::{App, Context, Entity, Focusable as _, Render, Window, prelude::*, px};
use serde::{Deserialize, Serialize};
use sokkel_gpui::{
    Crumb, Day, InputState, NotFound, PaletteCommand, PaletteGroup, Rail, RailEntry, RailGroup, Shell, ShellPage,
    TopBar, icons, place_commands, today,
};
use tidevann_shared::backend::Collection;
use tidevann_shared::{Demo, Frame, MARK, account_menu, demo_commands, reset_question, saving_line};

use crate::data::{Prefs, Task, TaskState, seed};
use crate::lists::{LISTS, List, by_due, by_rank, rank_between};
use crate::{data, page, settings};

pub type Hand = tidevann_shared::Hand<Tasks>;

/// What is kept for the next start; no tasks while they are as the demo started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    prefs: Prefs,
    tasks: Option<Vec<Task>>,
}

pub struct Tasks {
    pub frame: Frame,
    pub prefs: Prefs,
    tasks: Collection<Task>,
    pub quick_add: Entity<InputState>,
}

impl Demo for Tasks {
    const NAME: &'static str = "tasks";
    const THEMES: &'static [&'static str] = &["tidevann", "paper", "contrast", "ocean"];
    type Kept = Kept;

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            frame: Frame::new("lists", window, cx),
            prefs: Prefs::default(),
            tasks: Collection::new("tasks", seed(today(cx))),
            quick_add: Frame::input(window, cx),
        }
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn kept(&self) -> Kept {
        Kept {
            prefs: self.prefs.clone(),
            tasks: self.tasks.kept(),
        }
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, _: &mut Context<Self>) {
        self.prefs = kept.prefs;
        self.tasks.restore(kept.tasks);
    }

    fn reset_section(&mut self, section: &str, cx: &mut Context<Self>) {
        let fresh = Prefs::default();
        self.set_prefs(cx, |prefs| match section {
            "lists" => {
                *prefs = Prefs {
                    assignee: prefs.assignee.clone(),
                    project: prefs.project.clone(),
                    ..fresh
                }
            }
            "adding" => (prefs.assignee, prefs.project) = (fresh.assignee, fresh.project),
            _ => {}
        });
    }
}

impl Tasks {
    pub fn tasks(&self) -> &[Task] {
        self.tasks.rows()
    }

    /// The list shown: the one the address names, or the one the app opens on; none at an address
    /// that leads nowhere.
    pub fn list(&self) -> Option<List> {
        match self.frame.page() {
            "" => List::of(&self.prefs.start_list).or(Some(LISTS[0])),
            id => List::of(id),
        }
    }

    /// The tasks of a list, those done included, in the person's order.
    pub fn held(&self, list: List, today: Day) -> Vec<Task> {
        let mut held: Vec<Task> = self
            .tasks()
            .iter()
            .filter(|task| list.holds(task, today))
            .cloned()
            .collect();
        held.sort_by(by_rank);
        held
    }

    /// The rows of a list, as the person wants to see them.
    pub fn shown(&self, list: List, today: Day) -> Vec<Task> {
        let mut shown = self.held(list, today);
        shown.retain(|task| self.prefs.show_done || !task.done());
        if self.prefs.order == data::Order::Due {
            shown.sort_by(by_due);
        }
        shown
    }

    /// Changes the person's preferences, saved as everything else is.
    pub fn set_prefs(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Prefs)) {
        change(&mut self.prefs);
        self.frame.follow(Ok(()), cx);
    }

    pub fn change(&mut self, id: &str, change: impl FnOnce(&mut Task), cx: &mut Context<Self>) {
        self.frame.follow(self.tasks.update(id, change), cx);
    }

    pub fn remove(&mut self, id: &str, cx: &mut Context<Self>) {
        self.frame.follow(self.tasks.remove(id), cx);
    }

    /// Adds a task to the list shown, first in the person's order.
    pub fn add(&mut self, title: &str, cx: &mut Context<Self>) {
        let Some(list) = self.list() else { return };
        let first = self.tasks().iter().map(|task| task.rank).fold(0.0, f64::min);
        let project = if list.is_project() {
            list.id
        } else {
            &self.prefs.project
        };
        let task = Task {
            id: String::new(),
            title: title.to_owned(),
            due: list.due(today(cx)),
            assignee: self.prefs.assignee.clone(),
            project: project.to_owned(),
            state: TaskState::Todo,
            rank: first - 1.0,
        };
        self.frame.follow(self.tasks.create(|id| Task { id, ..task }), cx);
    }

    /// Moves a card into a column of the list shown, where it lands among the others there: at
    /// the end without a place.
    pub fn move_card(&mut self, id: &str, to: TaskState, at: Option<usize>, cx: &mut Context<Self>) {
        let Some(list) = self.list() else { return };
        let mut others = self.held(list, today(cx));
        others.retain(|task| task.state == to && task.id != id);
        let at = at.unwrap_or(others.len());
        let before = at.checked_sub(1).and_then(|at| others.get(at));
        let rank = rank_between(before, others.get(at));
        self.change(id, |task| (task.state, task.rank) = (to, rank), cx);
    }

    fn places(&self, today: Day, hand: &Hand) -> [RailGroup; 3] {
        let shown = self.list();
        let entry = |list: List| {
            let open = |task: &&Task| !task.done() && list.holds(task, today);
            let go = hand.go(list.id);
            RailEntry::new(list.id, list.label)
                .icon(list.icon)
                .active(shown == Some(list))
                .count(self.tasks().iter().filter(open).count())
                .on_go(move |_, window, cx| go(window, cx))
        };
        let (projects, lists): (Vec<List>, Vec<List>) = LISTS.into_iter().partition(|list| list.is_project());
        let go = hand.go("settings");
        let settings = RailEntry::new("settings", "Settings")
            .icon(icons::SETTINGS)
            .on_go(move |_, window, cx| go(window, cx));
        [
            RailGroup::new("lists", lists.into_iter().map(entry)),
            RailGroup::new("projects", projects.into_iter().map(entry)).title("Projects"),
            RailGroup::new("system", [settings]).title("System"),
        ]
    }

    fn commands(&self, places: &[RailGroup], hand: &Hand, cx: &App) -> Vec<PaletteGroup> {
        let new = hand.act(|app, window, cx| {
            let field = app.quick_add.focus_handle(cx);
            // once the palette has given the focus back
            window.defer(cx, move |window, cx| window.focus(&field, cx));
        });
        let new = PaletteCommand::new("task-new", "New task", new).icon(icons::PLUS);
        let lists = place_commands(&places[..2], cx).into_iter();
        [PaletteGroup::new("Tasks", [new])]
            .into_iter()
            .chain(lists.map(|group| group.title("Lists")))
            .chain(place_commands(&places[2..], cx))
            .chain(demo_commands(hand, cx))
            .collect()
    }
}

impl Render for Tasks {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hand = Hand::new(cx);
        let today = today(cx);
        let places = self.places(today, &hand);
        let commands = self.commands(&places, &hand, cx);
        let list = self.list();
        let label = list.map_or("Not found", |list| list.label);

        let (home, account) = (hand.go(""), hand.clone());
        let rail = Rail::new("rail", "Tasks", places)
            .mark(MARK.size(px(16.0)))
            .on_home(move |_, window, cx| home(window, cx))
            .collapsed(self.frame.rail_collapsed)
            .on_collapsed_change(hand.hear(|app, to: &bool, _, _| app.frame.rail_collapsed = *to))
            .foot(move |room, _, _| account_menu(room, "ada", &account));
        let inbox = hand.go("inbox");
        let trail = [
            Crumb::new("Tasks").on_click(move |_, window, cx| inbox(window, cx)),
            Crumb::new(label),
        ];
        let content = match list {
            Some(list) => page::draw(self, list, today, &hand, window, cx),
            None => {
                let home = hand.press(|app, _, _| app.go(""));
                let address = format!("#/{}", self.frame.path.join("/"));
                ShellPage::new().child(NotFound::new("missing", address).on_home(home))
            }
        };
        gpui::div()
            .size_full()
            .child(
                Shell::new("tasks")
                    .rail(rail)
                    .top(TopBar::new("top").trail(trail))
                    .foot(saving_line(&self.frame))
                    .route(label)
                    .commands(commands)
                    .child(content),
            )
            .children(
                self.frame
                    .settings
                    .clone()
                    .map(|section| settings::draw(self, section, &hand, cx)),
            )
            .children(reset_question(&self.frame, &hand))
    }
}
