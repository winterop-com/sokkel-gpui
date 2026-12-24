//! The person's settings, in a dialog over the list they were opened from.

use gpui::{App, IntoElement, SharedString};
use sokkel_gpui::{Select, SelectOption, Setting, SettingsGroup, SettingsSection, Switch, icons};
use tidevann_shared::{appearance_section, demo_section, settings_dialog};

use crate::app::{Hand, Tasks};
use crate::data::{Order, PEOPLE, PROJECTS, Prefs, View};
use crate::lists::LISTS;

/// A choice from a short list: each value and its label, and what it sets.
fn choose<T: PartialEq + Clone + 'static, L: Into<SharedString>>(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    options: impl IntoIterator<Item = (T, L)>,
    now: &T,
    put: fn(&mut Prefs, T),
    hand: &Hand,
) -> Setting {
    let (values, labels): (Vec<T>, Vec<SharedString>) =
        options.into_iter().map(|(value, label)| (value, label.into())).unzip();
    let chosen = values.iter().position(|value| value == now);
    // the select knows an option by its place
    let place = |at: usize| SharedString::from(at.to_string());
    let options = labels.into_iter().enumerate();
    let select = Select::new(
        id,
        title,
        options.map(|(at, label)| SelectOption::new(place(at), label)),
    )
    .value(chosen.map(place))
    .on_change(hand.hear(move |app, at: &SharedString, _, cx| {
        let value = at.parse().ok().and_then(|at: usize| values.get(at)).cloned();
        if let Some(value) = value {
            app.set_prefs(cx, |prefs| put(prefs, value));
        }
    }));
    Setting::new(title, select).description(description)
}

pub fn draw(app: &Tasks, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let prefs = &app.prefs;
    let names = |names: &[&'static str]| -> Vec<(String, &'static str)> {
        names.iter().map(|name| ((*name).to_owned(), *name)).collect()
    };
    let show_done = Switch::new("show-done", "Show done tasks")
        .checked(prefs.show_done)
        .on_change(hand.hear(|app, on: &bool, _, cx| app.set_prefs(cx, |prefs| prefs.show_done = *on)));
    let lists = [
        choose(
            "start-list",
            "Open on",
            "The list shown when the app opens, and when the mark is pressed.",
            LISTS.map(|list| (list.id.to_owned(), list.label)),
            &prefs.start_list,
            |prefs, list| prefs.start_list = list,
            hand,
        )
        .keywords(["start", "default", "home"]),
        choose(
            "view",
            "Show lists as",
            "Rows, or a board with a column for each state whose cards are dragged between them.",
            [(View::List, "List"), (View::Board, "Board")],
            &prefs.view,
            |prefs, view| prefs.view = view,
            hand,
        )
        .keywords(["board", "columns", "kanban", "layout"]),
        choose(
            "order",
            "Order",
            "Your order is set by dragging a row by its grip; due date puts the soonest first.",
            [(Order::Mine, "Your order"), (Order::Due, "Due date")],
            &prefs.order,
            |prefs, order| prefs.order = order,
            hand,
        )
        .keywords(["sort", "drag", "rank", "priority"]),
        choose(
            "week-start",
            "Weeks start on",
            "The first day of each week in the calendar a due date is picked from.",
            [(false, "Monday"), (true, "Sunday")],
            &prefs.sunday_first,
            |prefs, sunday| prefs.sunday_first = sunday,
            hand,
        )
        .keywords(["monday", "sunday", "calendar", "due"]),
        Setting::new("Show done tasks", show_done)
            .description(
                "Lists keep the tasks already done, struck through; ordered by due date, they come after the open ones.",
            )
            .keywords(["completed", "finished", "hide"]),
    ];
    let adding = [
        choose(
            "assignee",
            "Assign to",
            "Who a task added from the quick add is given to.",
            names(&PEOPLE),
            &prefs.assignee,
            |prefs, person| prefs.assignee = person,
            hand,
        )
        .keywords(["assignee", "person", "owner"]),
        choose(
            "project",
            "Project",
            "The project a task added in Inbox, Today or Upcoming goes into; a project's own list adds to it.",
            names(&PROJECTS),
            &prefs.project,
            |prefs, project| prefs.project = project,
            hand,
        ),
    ];
    let groups = [
        SettingsGroup::new(
            Some("Preferences".into()),
            [
                SettingsSection::new("lists", "Lists", lists).icon(icons::LIST_TODO),
                SettingsSection::new("adding", "New tasks", adding).icon(icons::PLUS),
                appearance_section::<Tasks>(cx),
            ],
        ),
        SettingsGroup::new(
            Some("This demo".into()),
            [demo_section(
                "Puts back the tasks and these settings, as the demo started.",
                hand,
            )],
        ),
    ];
    settings_dialog(&app.frame, section, groups, hand)
}
