//! A list's page: the quick add, how the list is shown, and its tasks as rows or on a board.

use gpui::{Context, Hsla, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    AvatarSize, Board, BoardCard, BoardColumn, BoardMove, Button, Cell, CellEditor, Checkbox, Column, ControlSize, Day,
    DueText, Empty, Icon, Lead, MenuItem, Moved, PageHeader, PersonAvatar, QuickAdd, RowAction, SavedCell, Segment,
    Segmented, ShellPage, StackPlace, SwitchField, Table, Tokens, Toolbar, icons, row, tokens,
};

use crate::app::{Hand, Tasks};
use crate::data::{Order, PEOPLE, PROJECTS, Prefs, STATES, Task, TaskState, View};
use crate::lists::{List, rank_moved};

pub fn draw(app: &Tasks, list: List, today: Day, hand: &Hand, window: &Window, cx: &mut Context<Tasks>) -> ShellPage {
    let t = tokens(window, cx);
    let held = app.held(list, today);
    let open = held.iter().filter(|task| !task.done()).count();
    let prefs = &app.prefs;
    let show_done = SwitchField::new("show-done", "Show done")
        .checked(prefs.show_done)
        .on_change(hand.hear(|app, on: &bool, _, cx| app.set_prefs(cx, |prefs| prefs.show_done = *on)));
    let view = Segmented::new(
        "view",
        "View",
        [Segment::new("list", "List"), Segment::new("board", "Board")],
    )
    .value(SharedString::from(match prefs.view {
        View::List => "list",
        View::Board => "board",
    }))
    .on_change(hand.hear(|app, view: &SharedString, _, cx| {
        let view = if view == "board" { View::Board } else { View::List };
        app.set_prefs(cx, |prefs| prefs.view = view);
    }));
    let rows = prefs.view == View::List;
    let tools = Toolbar::new("tools", [])
        .search(
            QuickAdd::new(&app.quick_add)
                .placeholder("Add a task")
                .on_add(hand.hear(|app, title: &SharedString, _, cx| app.add(title, cx))),
        )
        .end(
            row()
                .gap(px(12.0))
                .children(rows.then(|| div().flex_none().child(show_done)))
                .child(view),
        );
    let page = ShellPage::new()
        .fill()
        .child(PageHeader::new("header", list.label).count(format!("{open} open")))
        .child(tools);
    if rows {
        page.child(table(app, list, held.len() - open, today, hand))
    } else {
        page.child(board(held, today, hand, &t))
    }
}

fn columns(prefs: &Prefs, today: Day, hand: &Hand) -> [Column<Task>; 5] {
    let ticks = hand.clone();
    let named = |names: &[&'static str]| {
        let options = names.iter().map(|name| ((*name).into(), (*name).into()));
        CellEditor::Choice(options.collect())
    };
    let save = |put: fn(&mut Task, &SharedString)| {
        hand.hear(move |app, cell: &SavedCell, _, cx| app.change(&cell.row, |task| put(task, &cell.value), cx))
    };
    [
        Column::drawn("done", "Done", move |task: &Task, _, _| {
            let name = match task.done() {
                true => format!("Reopen {}", task.title),
                false => format!("Mark {} done", task.title),
            };
            let id = task.id.clone();
            let tick = ticks.hear(move |app, done: &bool, _, cx| {
                let state = if *done { TaskState::Done } else { TaskState::Todo };
                app.change(&id, |task| task.state = state, cx);
            });
            Cell::element(Checkbox::new("done", name).checked(task.done()).on_change(tick))
        })
        .width(px(48.0))
        .fixed()
        .stack(StackPlace::Lead),
        Column::drawn("title", "Title", |task: &Task, window, cx| {
            let title = div().min_w_0().truncate().child(task.title.clone());
            if !task.done() {
                return Cell::element(title);
            }
            let ink = tokens(window, cx).color("muted-foreground");
            Cell::element(title.line_through().text_color(ink))
        })
        .share(px(224.0), 1.0)
        .sort(|task| task.title.clone())
        .edit(CellEditor::Text, |task| task.title.clone().into())
        .check(|_, title| title.trim().is_empty().then(|| "A task needs a title.".into()))
        .on_save(save(|task, title| task.title = title.trim().to_owned())),
        Column::drawn("due", "Due", move |task: &Task, _, _| {
            Cell::element(DueText::new("due", task.due).today(today).done(task.done()))
        })
        .width(px(152.0))
        .sort(|task| task.due)
        .edit(CellEditor::Date(prefs.week_start()), |task| {
            task.due.map(|due| due.to_string()).unwrap_or_default().into()
        })
        .on_save(save(|task, day| task.due = Day::parse(day))),
        Column::drawn("assignee", "Assignee", |task: &Task, _, _| {
            let face = PersonAvatar::new(task.assignee.clone()).size(AvatarSize::Xxs);
            Cell::element(row().gap(px(4.0)).child(face).child(task.assignee.clone()))
        })
        .width(px(136.0))
        .sort(|task| task.assignee.clone())
        .edit(named(&PEOPLE), |task| task.assignee.clone().into())
        .on_save(save(|task, person| task.assignee = person.to_string())),
        Column::new("project", "Project", |task: &Task| task.project.clone())
            .width(px(112.0))
            .sort(|task| task.project.clone())
            .edit(named(&PROJECTS), |task| task.project.clone().into())
            .on_save(save(|task, project| task.project = project.to_string())),
    ]
}

fn actions(task: &Task, hand: &Hand) -> Vec<RowAction> {
    let (label, icon, state) = match task.done() {
        true => ("Reopen", icons::UNDO_2, TaskState::Todo),
        false => ("Mark done", icons::CHECK, TaskState::Done),
    };
    let (turned, gone) = (task.id.clone(), task.id.clone());
    let turn = hand.act(move |app, _, cx| app.change(&turned, |task| task.state = state, cx));
    vec![
        RowAction::new(label, turn).icon(icon),
        RowAction::new("Delete", hand.act(move |app, _, cx| app.remove(&gone, cx)))
            .icon(icons::TRASH_2)
            .destructive()
            .apart(),
    ]
}

fn table(app: &Tasks, list: List, done: usize, today: Day, hand: &Hand) -> impl IntoElement + use<> {
    let prefs = &app.prefs;
    let shown = app.shown(list, today);
    let (rows, acts) = (shown.clone(), hand.clone());
    let table = Table::new(
        "tasks",
        list.label,
        shown,
        |task: &Task| task.id.clone().into(),
        columns(prefs, today, hand),
    )
    .named(|task| task.title.clone())
    .list()
    .compact()
    .fill()
    .actions(move |task| actions(task, &acts))
    .empty_element(nothing(list, if prefs.show_done { 0 } else { done }, hand));
    if prefs.order == Order::Due {
        return table;
    }
    table.on_move(hand.hear(move |app, moved: &Moved, _, cx| {
        let rank = rank_moved(&rows, moved);
        app.change(&moved.id, |task| task.rank = rank, cx);
    }))
}

/// A list without rows; `hidden` counts its tasks that are done and not shown.
fn nothing(list: List, hidden: usize, hand: &Hand) -> Empty {
    let empty = Empty::new("nothing", format!("Nothing in {}", list.label)).icon(list.icon);
    if hidden == 0 {
        return empty.description("Add one above, and it lands here.");
    }
    let are = if hidden == 1 { "task is" } else { "tasks are" };
    let show = Button::new("show-done", "Show done")
        .outline()
        .size(ControlSize::Sm)
        .on_click(hand.press(|app, _, cx| app.set_prefs(cx, |prefs| prefs.show_done = true)));
    empty
        .description(format!(
            "{hidden} done {are} hidden. Add one above, or show the done ones."
        ))
        .action(show)
}

fn look(state: TaskState, t: &Tokens) -> (&'static str, Icon, Hsla) {
    match state {
        TaskState::Todo => ("To do", icons::CIRCLE, t.color("muted-foreground")),
        TaskState::Doing => ("Doing", icons::CIRCLE_DOT, t.color("status-running")),
        TaskState::Done => ("Done", icons::CIRCLE_CHECK, t.color("status-succeeded")),
    }
}

/// The columns a card can move to, from a phone or the keyboard as well as by a drag, and delete.
fn card_menu(task: &Task, hand: &Hand, t: &Tokens) -> Vec<MenuItem> {
    let moves = STATES.map(|state| {
        let (title, icon, ink) = look(state, t);
        let id = task.id.clone();
        MenuItem::action(title, hand.press(move |app, _, cx| app.move_card(&id, state, None, cx)))
            .lead(Lead::picture(move || icon.size(px(16.0)).ink(ink)))
            .disabled(state == task.state)
            .into()
    });
    let id = task.id.clone();
    let delete = MenuItem::action("Delete", hand.press(move |app, _, cx| app.remove(&id, cx)))
        .icon(icons::TRASH_2)
        .destructive();
    let mut items = vec![MenuItem::label("Move to")];
    items.extend(moves);
    items.extend([MenuItem::Separator, delete.into()]);
    items
}

fn board(held: Vec<Task>, today: Day, hand: &Hand, t: &Tokens) -> impl IntoElement + use<> {
    let columns = STATES.map(|state| {
        let (title, icon, ink) = look(state, t);
        let cards = held.iter().filter(|task| task.state == state).map(|task| {
            let card = BoardCard::new(task.id.clone(), task.title.clone())
                .assignee(task.assignee.clone())
                .done(task.done())
                .menu(card_menu(task, hand, t));
            match task.due {
                Some(due) => card.due(due),
                None => card,
            }
        });
        BoardColumn::new(state.id(), title)
            .icon(icon)
            .icon_ink(ink)
            .empty("Nothing here")
            .cards(cards)
    });
    let moved = hand.hear(|app, moved: &BoardMove, _, cx| {
        if let Some(to) = TaskState::of(&moved.to.column) {
            app.move_card(&moved.id, to, Some(moved.to.index), cx);
        }
    });
    div()
        .flex_1()
        .min_h_0()
        .w_full()
        .child(Board::new("board", columns).today(today).on_move(moved))
}
