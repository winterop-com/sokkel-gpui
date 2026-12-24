//! What a person does to the dashboards themselves: makes one, renames, duplicates, deletes and
//! orders them; and to the to-dos on them.

use std::collections::HashSet;

use gpui::{App, Context, Window};
use sokkel_gpui::{Moved, Toast, ToastKind, now};
use tidevann_shared::Demo as _;
use tidevann_shared::backend::Answer;

use crate::app::Dashboards;
use crate::model::{Dashboard, Todo, Widget, copy_widgets, preset};

/// The answer, or a toast with `could_not` and why.
fn told<T>(answer: Answer<T>, could_not: &'static str, window: &mut Window, cx: &mut App) -> Option<T> {
    let why = match answer {
        Ok(answer) => return Some(answer),
        Err(why) => why,
    };
    Toast::new(could_not)
        .kind(ToastKind::Error)
        .description(why)
        .show(window, cx);
    None
}

fn made(name: &str, window: &mut Window, cx: &mut App) {
    Toast::new(format!("{name} made"))
        .kind(ToastKind::Success)
        .show(window, cx);
}

impl Dashboards {
    /// The ids widgets have, those with only their to-dos left too.
    pub fn taken_ids(&self) -> HashSet<String> {
        let boards = self.boards.rows().iter();
        let widgets = boards.flat_map(|board| board.widgets.iter().chain(&board.base));
        let draft = self.edit.layout(&[]).iter();
        let widgets = widgets.chain(draft).map(|widget| widget.id.clone());
        widgets
            .chain(self.todos.rows().iter().map(|todo| todo.widget.clone()))
            .collect()
    }

    /// Makes a dashboard, empty or from a starting one, listed last, and opens it.
    pub fn create(&mut self, name: &str, from: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (widgets, _) = copy_widgets(&preset(from), &mut self.taken_ids());
        let answer = self.boards.create(|id| Dashboard {
            id,
            name: name.to_owned(),
            base: widgets.clone(),
            widgets,
            created: now(cx),
        });
        let Some(board) = told(answer, "Could not make the dashboard", window, cx) else {
            return;
        };
        self.prefs.order.push(board.id.clone());
        made(name, window, cx);
        self.go(&format!("d/{}", board.id));
    }

    pub fn rename(&mut self, id: &str, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let answer = self.boards.update(id, |board| board.name = name.to_owned());
        told(answer, "Could not rename the dashboard", window, cx);
    }

    /// Copies a dashboard and its to-do lists, listed after it, and opens the copy.
    pub fn duplicate(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get(id).cloned() else {
            return;
        };
        let mut taken = self.taken_ids();
        let (widgets, ids) = copy_widgets(&board.widgets, &mut taken);
        let took = |old: &str| ids.iter().find(|(was, _)| was == old).map(|(_, id)| id.clone());
        let base = board.base.iter().map(|widget| match took(&widget.id) {
            Some(id) => Widget { id, ..widget.clone() },
            None => copy_widgets(std::slice::from_ref(widget), &mut taken).0.remove(0),
        });
        let base = base.collect();
        let answer = self.boards.create(|id| Dashboard {
            id,
            name: format!("{} copy", board.name),
            widgets,
            base,
            created: now(cx),
        });
        let Some(copy) = told(answer, "Could not duplicate the dashboard", window, cx) else {
            return;
        };
        let todos = self.todos.rows().iter().filter_map(|todo| {
            Some(Todo {
                id: format!("{}-{}", copy.id, todo.id),
                widget: took(&todo.widget)?,
                ..todo.clone()
            })
        });
        let todos: Vec<Todo> = todos.collect();
        if !todos.is_empty() {
            told(
                self.todos.insert(todos),
                "Could not duplicate the dashboard",
                window,
                cx,
            );
        }
        let mut order = self.order();
        let at = order.iter().position(|one| one == id).map_or(order.len(), |at| at + 1);
        order.insert(at, copy.id.clone());
        self.prefs.order = order;
        made(&copy.name, window, cx);
        self.go(&format!("d/{}", copy.id));
    }

    /// Deletes a dashboard with its to-dos, and opens the one listed first.
    pub fn delete(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get(id).cloned() else {
            return;
        };
        let answer = self.boards.remove(id);
        if told(answer, "Could not delete the dashboard", window, cx).is_none() {
            return;
        }
        self.drop_todos(&board.widgets);
        self.prefs.order.retain(|one| one != id);
        Toast::new(format!("{} deleted", board.name)).show(window, cx);
        self.go(if self.boards.rows().is_empty() {
            "dashboards"
        } else {
            ""
        });
    }

    /// Keeps a dashboard's widgets, without the to-dos of a list taken off it.
    pub fn save_widgets(&mut self, id: &str, widgets: &[Widget], window: &mut Window, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get(id).cloned() else {
            return;
        };
        let answer = self.boards.update(id, |board| board.widgets = widgets.to_vec());
        if told(answer, "Could not save the dashboard", window, cx).is_none() {
            return;
        }
        let mut gone = board.widgets;
        gone.retain(|widget| widgets.iter().all(|kept| kept.id != widget.id));
        self.drop_todos(&gone);
    }

    fn drop_todos(&mut self, widgets: &[Widget]) {
        self.remove_todos(|todo| widgets.iter().any(|widget| widget.id == todo.widget));
    }

    fn remove_todos(&mut self, gone: impl Fn(&Todo) -> bool) {
        let ids = self.todos.rows().iter().filter(|todo| gone(todo));
        let ids: Vec<String> = ids.map(|todo| todo.id.clone()).collect();
        for id in ids {
            // removing one that is gone already is no matter
            self.todos.remove(&id).ok();
        }
    }

    pub fn clear_done(&mut self, list: &str) {
        self.remove_todos(|todo| todo.widget == list && todo.done);
    }

    pub fn add_todo(&mut self, list: &str, text: &str, cx: &App) {
        let made = self.todos.create(|id| Todo {
            id,
            widget: list.to_owned(),
            text: text.to_owned(),
            done: false,
            created: now(cx),
        });
        made.ok();
    }

    pub fn tick_todo(&mut self, id: &str, done: bool) {
        self.todos.update(id, |todo| todo.done = done).ok();
    }

    /// Hears a dashboard dragged to another place, in the rail or on the list of them all.
    pub fn reorder(&mut self, moved: &Moved) {
        let mut order = self.order();
        let id = order.remove(moved.from);
        order.insert(moved.to, id);
        self.prefs.order = order;
    }
}
