//! Every task, the open ones first and the newest first among them, with a search and the dialog
//! that sets and edits them.

use std::cmp::Reverse;

use gpui::{Context, Window, div, prelude::*, px};
use sokkel_gpui::{Button, Columns, Empty, InputState, PageHeader, SearchField, ShellPage, Toolbar, icons};

use super::{choose, counted};
use crate::app::{Hand, Harbor, TasksShown};
use crate::data::Task;
use crate::dialogs::Asked;
use crate::tasks;

/// What a search among the tasks reads.
fn text(task: &Task) -> String {
    let parts = [
        task.kind.label(),
        &task.code,
        &task.from.name,
        &task.to.name,
        &task.by,
        &task.note,
        task.priority.label(),
    ];
    parts.join(" ").to_lowercase()
}

pub fn draw(app: &Harbor, hand: &Hand, window: &mut Window, cx: &mut Context<Harbor>) -> ShellPage {
    let search = window.use_keyed_state("task-search", cx, InputState::new);
    let query = search.read(cx).value().to_lowercase();
    let words: Vec<_> = query.split_whitespace().collect();
    let (shown, all) = (app.desk.tasks, app.tasks.rows());
    let open = app.open_tasks().count();
    let listed = all.iter().filter(|task| {
        let kind = match shown {
            TasksShown::Open => task.is_open(),
            TasksShown::Closed => !task.is_open(),
            TasksShown::All => true,
        };
        let text = text(task);
        kind && words.iter().all(|word| text.contains(word))
    });
    let mut listed: Vec<_> = listed.collect();
    listed.sort_by_key(|task| (Reverse(task.is_open()), Reverse(task.created_at)));

    let new = hand.press(|app, window, cx| app.asked = Some(Asked::task(None, None, window, cx)));
    let header = PageHeader::new("header", "Tasks")
        .count(format!("{open} open"))
        .action(Button::new("new", "New").icon(icons::PLUS).on_click(new));
    let kinds = choose(
        "shown",
        "Tasks shown",
        counted([
            (TasksShown::Open, "Open", open),
            (TasksShown::Closed, "Closed", all.len() - open),
            (TasksShown::All, "All", all.len()),
        ]),
        shown,
        |app, shown, _| app.desk.tasks = shown,
        hand,
    );
    let tools = Toolbar::new("tools", [])
        .child(div().flex_none().child(kinds))
        .search(SearchField::new(&search).placeholder("Search"));

    let page = ShellPage::new().child(header).child(tools);
    if listed.is_empty() {
        let (title, says) = match (words.is_empty(), shown) {
            (false, _) => ("Nothing matches", "Try fewer words, or look among all tasks."),
            (true, TasksShown::Open) => ("No open tasks", "Set one with New, or from a track on the watch."),
            (true, _) => ("No tasks", "Set one with New, or from a track on the watch."),
        };
        return page.child(Empty::new("none", title).icon(icons::LIST_CHECKS).description(says));
    }
    let tracks = &app.live().tracks;
    // each as tall as itself, not as the tallest beside it
    let cards = listed
        .into_iter()
        .map(|task| div().child(tasks::card(app, task, tracks, None, hand)));
    let cards = Columns::fitting("tasks", 3, px(224.0))
        .gap(px(16.0))
        .children(cards.collect::<Vec<_>>());
    page.child(cards)
}
