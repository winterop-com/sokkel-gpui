use std::cell::Cell;
use std::rc::Rc;

use gpui::{IntoElement, SharedString, div, point, prelude::*, px};
use sokkel_gpui::{
    ActivityItem, ActivityList, Agenda, ApiLink, Appearance, Asset, AssetGrid, Board, BoardCard, BoardColumn,
    BoardMove, CalendarEvent, Cell as TableCell, CellEditor, Column, Day, DragData, FileKind, ItemCard, Motion, Moved,
    QrCode, QrLevel, Reference, ReferenceField, RepeatedGroup, RowAction, RunTimeline, SavedCell, SearchSource,
    SortableGrid, SortableItem, Table, TableGroup, TablePage, TableView, TaskAction, TaskCard, TaskState, TimelineLane,
    TimelineRun, TimelineShift, Tree, TreeNode, WeekStart, Zone, col, drop_place, probe, row as gpui_row, scroll_area,
};
use sokkel_gpui_testkit::Stage;

use crate::{Test, stage};

pub const TESTS: &[Test] = &[
    (
        "sorting: rows come while one is dragged",
        rows_come_while_one_is_dragged,
    ),
    ("sorting: the dragged row goes", the_dragged_row_goes),
    ("sorting: a drag at the edge scrolls", a_drag_at_the_edge_scrolls),
    (
        "sorting: cards change while one is dragged",
        cards_change_while_one_is_dragged,
    ),
    ("sorting: the others glide aside", the_others_glide_aside),
    ("table: no column is shown", no_column_is_shown),
    ("qr code: a scanner reads it", a_scanner_reads_the_code),
    ("cards: a title holds a line break", a_title_holds_a_line_break),
    (
        "activity: a list fits its items to its height",
        a_list_fits_its_items_to_its_height,
    ),
    ("table: two in one parent", two_tables_in_one_parent),
    ("table: the edited row goes", the_edited_row_goes),
    ("table: a refused number is kept", a_refused_number_is_kept),
    (
        "table: a number is typed as its locale writes it",
        a_number_in_its_locale,
    ),
    ("table: a choice shut ends its editor", a_choice_shut_ends_its_editor),
    ("table: a row moves on a later page", a_row_moves_on_a_later_page),
    (
        "table: a search starts at its first page",
        a_search_starts_at_its_first_page,
    ),
    (
        "table: more is asked for after another query",
        more_is_asked_for_after_another_query,
    ),
    (
        "table: a row in a folded place is shown",
        a_row_in_a_closed_branch_is_shown,
    ),
    (
        "table: its heads go while the keys are there",
        its_heads_go_while_the_keys_are_there,
    ),
    (
        "table: a row revealed opens and has the keys",
        a_row_revealed_opens_and_has_the_keys,
    ),
    (
        "table: a tall row revealed is all in view",
        a_tall_row_revealed_is_all_in_view,
    ),
    ("table: a menu without its button", a_menu_without_its_button),
    ("table: children that did not come", children_that_did_not_come),
    (
        "table: every page is selected by the app",
        every_page_is_selected_by_the_app,
    ),
    ("table: the app holds the view", the_app_holds_the_view),
    (
        "table: a group is headed by the app's words",
        a_group_is_headed_by_the_apps_words,
    ),
    (
        "table: a head breaks between its words alone",
        a_head_breaks_between_its_words_alone,
    ),
    ("table: Tab passes a cell that is shut", tab_passes_a_cell_that_is_shut),
    (
        "table: a day is typed as the reader writes it",
        a_day_is_typed_as_written,
    ),
    ("table: a time is picked from a list", a_time_is_picked_from_a_list),
    ("table: a compact row is edited", a_compact_row_is_edited),
    ("carry: an asset goes to a field by the keys", an_asset_goes_to_a_field),
    ("carry: Escape puts it back", escape_puts_what_is_carried_back),
    ("carry: a tree's row takes it", a_tree_takes_what_is_carried),
    ("tree: a choice not all here", a_choice_not_all_here),
    ("board: the dragged card goes", the_dragged_card_goes),
    ("board: the dragged column goes", the_dragged_column_goes),
    (
        "board: escape puts a dragged card back",
        escape_puts_a_dragged_card_back,
    ),
    ("board: the focused card goes", the_focused_card_goes),
    ("agenda: an event of two days", an_event_of_two_days),
    ("timeline: the choice changes in a drag", the_choice_changes_in_a_drag),
    (
        "task: its question goes with its action",
        a_question_goes_with_its_action,
    ),
    (
        "tree: a name refused later is kept open",
        a_name_refused_later_is_kept_open,
    ),
];

/// What an app keeps of a list: its keys, and the moves it was told of.
type Kept = (Vec<&'static str>, Vec<Moved>);

fn rows((keys, _): &Kept, cx: &mut gpui::Context<crate::Held<Kept>>) -> impl IntoElement + use<> {
    let moves = cx.listener(|held, moved: &Moved, _, _| held.state.1.push(moved.clone()));
    keys.iter().fold(
        RepeatedGroup::new("rows", "Rows").drags().on_move(moves),
        |group, key| group.row(*key, div().h(px(30.0))),
    )
}

/// Takes the row at `from` by its grip and holds it `by` lower.
fn hold(stage: &mut Stage, from: usize, by: f32) {
    let grip = stage.find(&format!("Move Item {from}")).center();
    stage.drag_and_hold(grip, grip + point(px(0.0), px(by)));
}

fn rows_come_while_one_is_dragged() {
    let (mut stage, view) = stage((vec!["a", "b", "c"], Vec::new()), |kept, _, cx| rows(kept, cx));
    hold(&mut stage, 1, 60.0);
    stage.update(|_, cx| {
        view.update(cx, |held, cx| {
            held.state.0 = vec!["new", "a", "b", "c", "d"];
            cx.notify();
        })
    });
    // over the last row's middle, wherever that is now
    let last = stage.find("Move Item 5").center();
    stage.carry_to(last + point(px(0.0), px(60.0)));
    stage.let_go();
    let moved = Moved {
        id: SharedString::from("a"),
        from: 1,
        to: 4,
    };
    assert_eq!(stage.update(|_, cx| view.read(cx).state.1.clone()), [moved]);
}

fn the_dragged_row_goes() {
    let (mut stage, view) = stage((vec!["a", "b", "c"], Vec::new()), |kept, _, cx| rows(kept, cx));
    hold(&mut stage, 3, -30.0);
    stage.update(|_, cx| {
        view.update(cx, |held, cx| {
            held.state.0 = vec!["a", "b"];
            cx.notify();
        })
    });
    stage.carry_to(point(px(40.0), px(60.0)));
    assert!(!stage.update(|_, cx| cx.has_active_drag()));
    stage.let_go();
    assert!(stage.update(|_, cx| view.read(cx).state.1.is_empty()));
}

fn a_drag_at_the_edge_scrolls() {
    let keys: Vec<_> = (0..20).map(|at| SharedString::from(format!("card {at}"))).collect();
    let (mut stage, view) = stage((keys, None::<Moved>), |(keys, _), window, cx| {
        let cards = keys
            .iter()
            .map(|key| SortableItem::new(key.clone(), key.clone(), |_, _, _| div().h(px(40.0))));
        let grid = SortableGrid::new("cards", "Cards", cards.collect::<Vec<_>>())
            .min_item_width(px(500.0))
            .on_move(cx.listener(|held, moved: &Moved, _, _| held.state.1 = Some(moved.clone())));
        scroll_area("area", window, cx, |area| area.child(grid)).h(px(200.0))
    });
    let from = stage.find("card 0").center();
    stage.drag_and_hold(from, point(from.x, px(190.0)));
    for _ in 0..600 {
        stage.advance(std::time::Duration::from_millis(16));
    }
    stage.let_go();
    let moved = stage.update(|_, cx| view.read(cx).state.1.clone()).expect("it moved");
    assert_eq!((moved.from, moved.to), (0, 19), "the last one came into view");
}

fn cards_change_while_one_is_dragged() {
    let (mut stage, view) = stage((vec!["a", "b", "c", "d"], Vec::new()), |(keys, _): &Kept, _, cx| {
        let cards = keys
            .iter()
            .map(|key| SortableItem::new(*key, *key, |_, _, _| div().h(px(40.0))));
        SortableGrid::new("cards", "Cards", cards.collect::<Vec<_>>())
            .on_move(cx.listener(|held, moved: &Moved, _, _| held.state.1.push(moved.clone())))
    });
    let from = stage.find("a").center();
    stage.drag_and_hold(from, from + point(px(20.0), px(5.0)));
    stage.update(|_, cx| {
        view.update(cx, |held, cx| {
            held.state.0 = vec!["b", "a"];
            cx.notify();
        })
    });
    let first = stage.find("b").center();
    stage.carry_to(first);
    stage.let_go();
    let moved = Moved {
        id: SharedString::from("a"),
        from: 1,
        to: 0,
    };
    assert_eq!(stage.update(|_, cx| view.read(cx).state.1.clone()), [moved]);
}

fn the_others_glide_aside() {
    let (mut stage, _) = stage((), |(), _, _| {
        let cards = ["a", "b", "c"].map(|key| SortableItem::new(key, key, |_, _, _| div().h(px(40.0))));
        SortableGrid::new("cards", "Cards", cards)
            .min_item_width(px(500.0))
            .on_move(|_, _, _| {})
    });
    let (first, second) = (stage.find("a"), stage.find("b"));
    stage.drag_and_hold(first.center(), second.center());
    assert_eq!(stage.find("b"), first, "at once with motion off");
    stage.keys("escape");
    stage.let_go();
    stage.update(|_, cx| {
        let moving = Appearance {
            motion: Motion::On,
            ..sokkel_gpui::appearance(cx).clone()
        };
        sokkel_gpui::set_appearance(moving, cx)
    });
    stage.drag_and_hold(first.center(), second.center());
    stage.advance(std::time::Duration::from_millis(50));
    let on_its_way = stage.find("b").top();
    assert!(first.top() < on_its_way && on_its_way < second.top());
    stage.advance(std::time::Duration::from_millis(300));
    assert_eq!(stage.find("b"), first);
    stage.let_go();
    assert_eq!(stage.find("b"), second, "the app kept its order");
}

/// A table of names and places by its rows' keys.
fn table(id: &'static str, keys: &[&'static str], columns: Vec<Column<&'static str>>) -> Table<&'static str> {
    Table::new(id, id, Rc::new(keys.to_vec()), |key| (*key).into(), columns)
}

fn named() -> Column<&'static str> {
    Column::new("name", "Name", |key: &&'static str| *key).sort(|key| *key)
}

fn no_column_is_shown() {
    let (mut stage, _) = stage((), |(), _, _| {
        let hidden = named().hidden();
        col()
            .child(table("none", &["a", "b"], Vec::new()))
            .child(table("hidden", &["a"], vec![hidden]))
    });
    stage.settle();
}

fn a_group_is_headed_by_the_apps_words() {
    let (mut stage, _) = stage((), |(), _, _| {
        table("hosts", &["b1", "a1", "b2", "c1"], vec![named()])
            .group_by(|key| key[..1].to_owned())
            .groups([TableGroup::new("c", "The third")])
            .group_label(|key| format!("Host {key}"))
    });
    let names = stage.names().into_iter().map(|(name, _)| name);
    let heads = names.filter(|name| name.starts_with("Host") || name.starts_with("The"));
    // the one named with its place comes first, the others as their rows do
    assert_eq!(heads.collect::<Vec<_>>(), ["The third", "Host b", "Host a"]);
    stage.click("Host b");
    assert!(!stage.has("b1") && stage.has("a1"), "folded by its key");
}

fn a_head_breaks_between_its_words_alone() {
    let (mut stage, _) = stage((), |(), _, _| {
        let narrow = |id, head: &'static str| {
            let column = Column::new(id, head, |key: &&'static str| *key).sort(|key| *key);
            column.width(px(80.0))
        };
        let columns = vec![
            narrow("short", "Id"),
            narrow("word", "Protocol"),
            narrow("words", "Last protocol"),
        ];
        table("flows", &["a"], columns)
    });
    let height = |stage: &mut Stage, head| stage.find(head).size.height;
    let line = height(&mut stage, "Id");
    assert_eq!(height(&mut stage, "Protocol"), line, "cut on its line");
    assert!(height(&mut stage, "Last protocol") > line, "on two lines");
}

fn two_tables_in_one_parent() {
    let (mut stage, _) = stage((), |(), _, _| {
        let narrow = |id| table(id, &["a", "b"], vec![named()]).stack_below(px(2000.0));
        col().child(narrow("first")).child(narrow("second"))
    });
    stage.click("Sort");
    let menus = stage.names().into_iter().filter(|(name, _)| name == "As given").count();
    assert_eq!(menus, 1);
}

/// Whether a key pressed now reaches what is drawn: the count of those the page heard goes up.
fn hears_a_key(stage: &mut Stage, heard: &Rc<Cell<usize>>) -> bool {
    let before = heard.get();
    stage.keys("f9");
    heard.get() > before
}

/// `el` on a page that counts the keys pressed in it.
fn heard_by<E: IntoElement>(heard: &Rc<Cell<usize>>, el: E) -> impl IntoElement + use<E> {
    let heard = heard.clone();
    div()
        .size_full()
        .on_key_down(move |_, _, _| heard.set(heard.get() + 1))
        .child(el)
}

fn the_edited_row_goes() {
    let heard = Rc::new(Cell::new(0));
    let hears = heard.clone();
    let (mut stage, view) = stage(vec!["a", "b"], move |keys: &Vec<&'static str>, _, _| {
        let edited = named()
            .edit(CellEditor::Text, |key| (*key).into())
            .on_save(|_, _, _| {});
        heard_by(&hears, table("edited", keys, vec![edited]))
    });
    stage.keys("tab down enter");
    assert!(hears_a_key(&mut stage, &heard));
    stage.update(|_, cx| {
        view.update(cx, |held, cx| {
            held.state = vec!["b"];
            cx.notify();
        })
    });
    assert!(hears_a_key(&mut stage, &heard));
}

/// Puts another state in the view.
fn put<S: 'static>(stage: &mut Stage, view: &gpui::Entity<crate::Held<S>>, state: S) {
    stage.update(|_, cx| {
        view.update(cx, |held, cx| {
            held.state = state;
            cx.notify();
        })
    });
}

fn a_refused_number_is_kept() {
    let (mut stage, view) = stage(Vec::new(), |_: &Vec<SavedCell>, _, cx| {
        let edited = Column::new("jobs", "Jobs", |_: &&'static str| "12")
            .edit(CellEditor::Number, |_| "12".into())
            .on_save(cx.listener(|held, cell: &SavedCell, _, _| held.state.push(cell.clone())));
        table("jobs", &["a", "b"], vec![edited])
    });
    stage.keys("tab enter end");
    stage.type_text("x");
    stage.keys("tab");
    assert!(stage.update(|_, cx| view.read(cx).state.is_empty()));
    // it opens with what was typed, so one key puts it right
    stage.keys("enter end backspace 7 enter");
    let saved = stage.update(|_, cx| view.read(cx).state.clone());
    assert_eq!(saved.last().map(|cell| cell.value.to_string()), Some("127".into()));
}

fn a_number_in_its_locale() {
    let (mut stage, view) = stage(Vec::new(), |_: &Vec<SavedCell>, _, cx| {
        let edited = Column::new("depth", "Depth", |_: &&'static str| "12.5")
            .edit(CellEditor::Number, |_| "12.5".into())
            .on_save(cx.listener(|held, cell: &SavedCell, _, _| held.state.push(cell.clone())));
        table("docks", &["a", "b"], vec![edited])
    });
    let words = [("dataTable.notNumber", "Ikke et tall.")];
    stage.update(|_, cx| sokkel_gpui::Catalog::new(words).locale("nb-NO").install(cx));
    // the editor starts at 12,5
    stage.keys("tab enter end");
    stage.type_text("7");
    stage.keys("enter");
    let saved = stage.update(|_, cx| view.read(cx).state.clone());
    assert_eq!(saved.last().map(|cell| cell.value.to_string()), Some("12.57".into()));
    stage.keys("enter");
    stage.type_text("1,5");
    stage.keys("enter");
    let saved = stage.update(|_, cx| view.read(cx).state.clone());
    assert_eq!(saved.last().map(|cell| cell.value.to_string()), Some("1.5".into()));
}

fn a_choice_shut_ends_its_editor() {
    let (mut stage, view) = stage(Vec::new(), |_: &Vec<SavedCell>, _, cx| {
        let choices = CellEditor::Choice(["queued", "running"].map(|way| (way.into(), way.into())).to_vec());
        let edited = Column::new("state", "State", |_: &&'static str| "queued")
            .edit(choices, |_| "queued".into())
            .on_save(cx.listener(|held, cell: &SavedCell, _, _| held.state.push(cell.clone())));
        table("jobs", &["a", "b"], vec![edited])
    });
    stage.keys("tab enter");
    assert!(stage.has("running"));
    stage.keys("escape");
    assert!(!stage.has("running"));
    stage.keys("enter");
    assert!(stage.has("running"), "Enter opens it again");
    stage.keys("down enter");
    let saved = stage.update(|_, cx| view.read(cx).state.clone());
    assert_eq!(saved.last().map(|cell| cell.value.to_string()), Some("running".into()));
}

fn a_row_moves_on_a_later_page() {
    let (mut stage, view) = stage(Vec::new(), |_: &Vec<Moved>, _, cx| {
        table("jobs", &["a", "b", "c", "d", "e"], vec![named()])
            .paging([2])
            .default_page(TablePage::new(1, 2))
            .on_move(cx.listener(|held, moved: &Moved, _, _| held.state.push(moved.clone())))
    });
    stage.keys("tab alt-down");
    let moved = Moved {
        id: "c".into(),
        from: 2,
        to: 3,
    };
    assert_eq!(stage.update(|_, cx| view.read(cx).state.clone()), [moved]);
}

fn a_search_starts_at_its_first_page() {
    let (mut stage, _) = stage((), |(), _, _| {
        table("jobs", &["job1", "job2", "job3", "job4", "job5"], vec![named()])
            .search_by(|key| (*key).into())
            .paging([2])
            .default_page(TablePage::new(2, 2))
    });
    assert!(stage.has("job5"));
    stage.click("Search");
    stage.type_text("j");
    assert!(stage.has("job1") && !stage.has("job5"));
}

fn more_is_asked_for_after_another_query() {
    let asked = Rc::new(Cell::new(0));
    let asks = asked.clone();
    let (mut stage, view) = stage(vec!["a", "b"], move |keys: &Vec<&'static str>, _, _| {
        let asks = asks.clone();
        div()
            .h(px(300.0))
            .child(table("jobs", keys, vec![named()]).on_more(move |_, _, _| asks.set(asks.get() + 1)))
    });
    assert_eq!(asked.get(), 1);
    put(&mut stage, &view, vec!["a", "b", "c"]);
    assert_eq!(asked.get(), 2);
    put(&mut stage, &view, vec!["x", "y"]);
    assert_eq!(asked.get(), 3);
}

fn a_row_in_a_closed_branch_is_shown() {
    let (mut stage, view) = stage(None, |reveal: &Option<SharedString>, _, _| {
        let keys = ["harbor", "crane", "juniper", "shed"];
        table("places", &keys, vec![named()])
            .parent(|key| match *key {
                "crane" => Some("harbor".into()),
                "shed" => Some("juniper".into()),
                _ => None,
            })
            .reveal(reveal.clone())
    });
    assert!(!stage.has("shed"));
    put(&mut stage, &view, Some("shed".into()));
    assert!(stage.has("shed") && !stage.has("crane"));
}

fn its_heads_go_while_the_keys_are_there() {
    let heard = Rc::new(Cell::new(0));
    let hears = heard.clone();
    let (mut stage, view) = stage(false, move |narrow: &bool, _, _| {
        let column = if *narrow {
            Column::new("name", "Name", |key: &&'static str| *key)
        } else {
            named()
        };
        let below = narrow.then(|| px(2000.0));
        heard_by(&hears, table("jobs", &["a", "b"], vec![column]).stack_below(below))
    });
    // to the head, and then the heads go
    stage.keys("tab up");
    put(&mut stage, &view, true);
    stage.keys("right");
    let before = heard.get();
    stage.keys("escape");
    assert!(heard.get() > before, "Escape is not the table's");
}

fn a_row_revealed_opens_and_has_the_keys() {
    let (mut stage, view) = stage(None, |reveal: &Option<SharedString>, _, _| {
        table("jobs", &["a", "b", "c"], vec![named()])
            .detail(|key, _, _| div().child(probe(format!("all of {key}"))))
            .reveal(reveal.clone())
            .reveal_opens()
            .reveal_focuses()
    });
    put(&mut stage, &view, Some("b".into()));
    assert!(stage.has("all of b") && !stage.has("all of a"));
    stage.keys("left down right");
    assert!(
        stage.has("all of c") && !stage.has("all of b"),
        "the keys go on from it"
    );
}

fn a_tall_row_revealed_is_all_in_view() {
    let (mut stage, view) = stage(None, |reveal: &Option<SharedString>, _, _| {
        let keys: Vec<&'static str> = "abcdefghijklmnopqrstuvwxyz"
            .split("")
            .filter(|key| !key.is_empty())
            .collect();
        let tall = Column::drawn("name", "Name", |key: &&'static str, _, _| {
            TableCell::element(div().relative().h(px(90.0)).child(probe(format!("all of {key}"))))
        });
        let table = table("jobs", &keys, vec![tall]).auto_rows().reveal(reveal.clone());
        div().relative().h(px(300.0)).child(probe("room")).child(table)
    });
    put(&mut stage, &view, Some("t".into()));
    let (room, row) = (stage.find("room"), stage.find("all of t"));
    assert!(
        row.top() >= room.top() && row.bottom() <= room.bottom(),
        "{row:?} in {room:?}"
    );
}

fn a_menu_without_its_button() {
    let (mut stage, _) = stage((), |(), _, _| {
        table("jobs", &["a", "b"], vec![named()])
            .actions(|_| vec![RowAction::new("Stop", |_, _| {})])
            .no_action_button()
    });
    assert!(!stage.has("Actions"));
    stage.keys("tab shift-f10");
    assert!(stage.has("Stop"));
    stage.keys("escape");
    assert!(!stage.has("Stop"));
    stage.click_right("b");
    assert!(stage.has("Stop"));
}

fn children_that_did_not_come() {
    let asked = Rc::new(Cell::new(0));
    let asks = asked.clone();
    let (mut stage, view) = stage(false, move |refused: &bool, _, _| {
        let (refused, asks) = (*refused, asks.clone());
        table("places", &["harbor", "juniper"], vec![named()])
            .parent(|_| None)
            .lazy(|key| *key == "harbor")
            .refused(move |_| refused)
            .on_expand(move |_, _, _| asks.set(asks.get() + 1))
            .expand_label(|key, open| format!("{} what is in {key}", if open { "Hide" } else { "Show" }))
    });
    stage.click("Show what is in harbor");
    assert_eq!(asked.get(), 1);
    assert!(!stage.has("Try again"));
    put(&mut stage, &view, true);
    assert!(stage.has("Hide what is in harbor"));
    stage.click("Try again");
    assert_eq!(asked.get(), 2);
}

fn every_page_is_selected_by_the_app() {
    let (mut stage, _) = stage(false, |every: &bool, _, cx| {
        table("jobs", &["a", "b"], vec![named()])
            .selectable()
            .paging([2])
            .page(TablePage::new(0, 2))
            .paged_by_app(40)
            .pages_selected(*every)
            .on_select_pages({
                let view = cx.weak_entity();
                move |_, cx| {
                    let _ = view.update(cx, |held, cx| {
                        held.state = true;
                        cx.notify();
                    });
                }
            })
    });
    stage.click("Select all rows");
    stage.click("Select all 40");
    assert!(!stage.has("Select all 40"), "nothing is left to offer");
}

fn the_app_holds_the_view() {
    let (mut stage, view) = stage((TableView::Table, 0), |(way, told), _, cx| {
        assert!(*told < 2, "it is told once");
        table("jobs", &["a", "b"], vec![named()])
            .card(px(120.0), px(40.0), |key, _, _| {
                div().child(probe(format!("card {key}")))
            })
            .view(*way)
            .on_view(cx.listener(|held, _: &TableView, _, _| held.state.1 += 1))
    });
    stage.click("Grid");
    assert!(!stage.has("card a"), "the app did not take it");
    put(&mut stage, &view, (TableView::Grid, 1));
    assert!(stage.has("card a"));
}

/// Jobs with a cell of each editor given, and what they save.
fn edited(
    editor: CellEditor,
    value: &'static str,
    change: impl Fn(Column<&'static str>) -> Column<&'static str> + 'static,
) -> (Stage, gpui::Entity<crate::Held<Vec<SavedCell>>>) {
    stage(Vec::new(), move |_: &Vec<SavedCell>, _, cx| {
        let column = Column::new("cell", "Cell", move |_: &&'static str| value)
            .edit(editor.clone(), move |_| value.into())
            .on_save(cx.listener(|held, cell: &SavedCell, _, _| held.state.push(cell.clone())));
        table("jobs", &["a", "b", "c"], vec![change(column)])
    })
}

fn saved(stage: &mut Stage, view: &gpui::Entity<crate::Held<Vec<SavedCell>>>) -> Vec<(String, String)> {
    let cells = stage.update(|_, cx| view.read(cx).state.clone());
    let cell = |cell: SavedCell| (cell.row.to_string(), cell.value.to_string());
    cells.into_iter().map(cell).collect()
}

fn tab_passes_a_cell_that_is_shut() {
    let (mut stage, view) = edited(CellEditor::Text, "one", |column| column.editable(|key| *key != "b"));
    stage.keys("tab enter");
    stage.type_text("two");
    stage.keys("tab enter");
    stage.type_text("three");
    stage.keys("enter");
    let told = saved(&mut stage, &view);
    assert_eq!(told, [("a".into(), "two".into()), ("c".into(), "three".into())]);
}

fn a_day_is_typed_as_written() {
    let day = CellEditor::Date(WeekStart::Monday);
    let (mut stage, view) = edited(day, "2026-12-03", |column| column.date_format("DD.MM.YYYY"));
    stage.keys("tab enter end backspace 7 enter");
    assert_eq!(saved(&mut stage, &view), [("a".into(), "2027-12-03".into())]);
    // from the calendar, a week on
    stage.keys("up enter down down enter enter");
    let last = saved(&mut stage, &view).pop();
    assert_eq!(last, Some(("a".into(), "2026-12-10".into())));
}

fn a_time_is_picked_from_a_list() {
    let (mut stage, view) = edited(CellEditor::Time, "14:30", Column::twelve_hour);
    stage.keys("tab enter down");
    assert!(stage.has("2:30 PM"));
    stage.keys("down enter enter");
    assert_eq!(saved(&mut stage, &view), [("a".into(), "15:00".into())]);
}

fn a_compact_row_is_edited() {
    let (mut stage, view) = stage(Vec::new(), |_: &Vec<SavedCell>, _, cx| {
        let edited = Column::new("project", "Project", |_: &&'static str| "harbor")
            .edit(CellEditor::Text, |_| "harbor".into())
            .on_save(cx.listener(|held, cell: &SavedCell, _, _| held.state.push(cell.clone())));
        div()
            .w(px(300.0))
            .child(table("jobs", &["a", "b"], vec![named(), edited]).list().compact())
    });
    stage.click("a Project");
    stage.type_text("juniper");
    stage.keys("enter");
    assert_eq!(saved(&mut stage, &view), [("a".into(), "juniper".into())]);
}

/// A script's field, a place of the app's own, a tree and an asset to carry to them.
fn carrying() -> (Stage, gpui::Entity<crate::Held<Vec<String>>>) {
    stage(Vec::new(), |_: &Vec<String>, _, cx| {
        let nothing = || SearchSource::held(Vec::<Reference>::new());
        let texture = ReferenceField::new("texture", "Texture", nothing()).accept(["image"]);
        let script = ReferenceField::new("script", "Script", nothing())
            .accept(["script"])
            .on_change(cx.listener(|held, value: &Option<Reference>, _, _| {
                let label = value.as_ref().map(|value| value.label.to_string());
                held.state.push(format!("script {}", label.unwrap_or_default()));
            }));
        let bin = div()
            .id("bin")
            .relative()
            .h(px(40.0))
            .child(drop_place("Bin", |_| true))
            .on_drop(cx.listener(|held, drag: &DragData, _, _| held.state.push(format!("bin {}", drag.id))));
        let folders = vec![
            TreeNode::new("harbor", "Harbor").children([TreeNode::new("pier", "Pier")]),
            TreeNode::new("shed", "Shed"),
        ];
        let folders = Tree::new("folders", "Folders", folders).on_drop(cx.listener(
            |held, drop: &sokkel_gpui::TreeDrop, _, _| {
                held.state.push(format!("folder {:?} {}", drop.to.parent, drop.drag.id));
            },
        ));
        let beam = vec![Asset::new("beam", "beam.lua", FileKind::Script)];
        gpui_row()
            .items_start()
            .w(px(560.0))
            .child(
                col()
                    .w(px(240.0))
                    .child(texture)
                    .child(script)
                    .child(bin)
                    .child(folders),
            )
            .child(
                div()
                    .w(px(200.0))
                    .h(px(200.0))
                    .child(AssetGrid::new("assets", "Assets", beam).draggable()),
            )
    })
}

fn told(stage: &mut Stage, view: &gpui::Entity<crate::Held<Vec<String>>>) -> Vec<String> {
    stage.update(|_, cx| view.read(cx).state.clone())
}

/// Puts the keys on the asset's grip and picks it up.
fn pick_up(stage: &mut Stage) {
    stage.click("beam.lua");
    stage.keys("tab space");
    assert!(stage.update(|_, cx| cx.has_active_drag()));
}

fn an_asset_goes_to_a_field() {
    let (mut stage, view) = carrying();
    pick_up(&mut stage);
    stage.keys("left space");
    assert_eq!(
        told(&mut stage, &view),
        ["script beam.lua"],
        "the texture's is passed by"
    );
    assert!(!stage.update(|_, cx| cx.has_active_drag()));
    // the keys are still on the grip; sideways it stands before a place, and down goes after it first
    stage.keys("space left down down space");
    assert_eq!(told(&mut stage, &view).last().map(String::as_str), Some("bin beam"));
}

fn escape_puts_what_is_carried_back() {
    let (mut stage, view) = carrying();
    pick_up(&mut stage);
    stage.keys("left escape");
    assert!(!stage.update(|_, cx| cx.has_active_drag()));
    pick_up(&mut stage);
    // let go where it was, and then left by Tab
    stage.keys("space space tab");
    assert!(!stage.update(|_, cx| cx.has_active_drag()));
    assert!(told(&mut stage, &view).is_empty());
}

fn a_tree_takes_what_is_carried() {
    let (mut stage, view) = carrying();
    pick_up(&mut stage);
    stage.keys("left down down down enter");
    assert_eq!(told(&mut stage, &view), ["folder Some(\"harbor\") beam"]);
}

fn a_choice_not_all_here() {
    let nodes = || {
        let under = (0..40).map(|nth| TreeNode::new(format!("job{nth}"), format!("job{nth}")));
        vec![TreeNode::new("jobs", "Jobs").children(under)]
    };
    let (mut stage, _) = stage((), move |(), _, _| {
        div().h(px(200.0)).child(
            Tree::new("tree", "Jobs", nodes())
                .default_open(["jobs"])
                .selected(["job30", "not-here-yet"]),
        )
    });
    stage.settle();
    assert!(stage.has("job30"));
    stage.scroll(
        point(px(50.0), px(100.0)),
        point(px(0.0), px(2000.0)),
        Default::default(),
    );
    stage.settle();
    assert!(!stage.has("job30"), "it stays where the reader scrolled");
}

type Columns = (Vec<(&'static str, Vec<&'static str>)>, Vec<BoardMove>);

fn board((columns, _): &Columns, cx: &mut gpui::Context<crate::Held<Columns>>) -> impl IntoElement + use<> {
    let columns = columns.iter().map(|(name, cards)| {
        let cards = cards
            .iter()
            .map(|card| BoardCard::new(*card, *card).on_select(|_, _, _| {}));
        BoardColumn::new(*name, *name).cards(cards)
    });
    let columns: Vec<_> = columns.collect();
    Board::new("board", columns)
        .column_width(px(150.0))
        .on_column_move(|_, _, _| {})
        .on_move(cx.listener(|held, moved: &BoardMove, _, _| held.state.1.push(moved.clone())))
}

fn columns() -> Columns {
    (
        vec![
            ("Ready", vec!["one", "two"]),
            ("Doing", vec!["three"]),
            ("Done", vec![]),
        ],
        Vec::new(),
    )
}

fn the_dragged_card_goes() {
    let (mut stage, view) = stage(columns(), |state, _, cx| board(state, cx));
    let (from, to) = (stage.find("one").center(), stage.find("three").center());
    stage.drag_and_hold(from, to);
    stage.update(|_, cx| {
        view.update(cx, |held, cx| {
            held.state.0[0].1 = vec!["two"];
            cx.notify();
        })
    });
    assert!(!stage.update(|_, cx| cx.has_active_drag()));
    stage.let_go();
    assert!(stage.update(|_, cx| view.read(cx).state.1.is_empty()));
}

fn the_dragged_column_goes() {
    let (mut stage, view) = stage(columns(), |state, _, cx| board(state, cx));
    let (from, to) = (stage.find("Move Done").center(), stage.find("one").center());
    stage.drag_and_hold(from, to);
    stage.update(|_, cx| {
        view.update(cx, |held, cx| {
            held.state.0.truncate(1);
            cx.notify();
        })
    });
    stage.carry_to(to + point(px(20.0), px(20.0)));
    stage.let_go();
}

fn escape_puts_a_dragged_card_back() {
    let (mut stage, view) = stage(columns(), |state, _, cx| board(state, cx));
    let (from, to) = (stage.find("one").center(), stage.find("three").center());
    stage.drag_and_hold(from, to);
    stage.keys("escape");
    assert!(!stage.update(|_, cx| cx.has_active_drag()));
    stage.let_go();
    assert!(stage.update(|_, cx| view.read(cx).state.1.is_empty()));

    stage.drag(from, to);
    let moved = stage.update(|_, cx| view.read(cx).state.1.clone());
    assert_eq!(moved.len(), 1);
    assert_eq!(
        (moved[0].from.column.as_ref(), moved[0].to.column.as_ref()),
        ("Ready", "Doing")
    );
}

fn the_focused_card_goes() {
    let heard = Rc::new(Cell::new(0));
    let hears = heard.clone();
    let (mut stage, view) = stage(columns(), move |state, _, cx| heard_by(&hears, board(state, cx)));
    stage.click("one");
    assert!(hears_a_key(&mut stage, &heard));
    stage.update(|_, cx| {
        view.update(cx, |held, cx| {
            held.state.0[0].1 = vec!["two"];
            cx.notify();
        })
    });
    assert!(hears_a_key(&mut stage, &heard));
}

fn an_event_of_two_days() {
    const HOUR: i64 = 3_600_000;
    let (mut stage, view) = stage(Some(SharedString::from("watch")), |open, _, cx| {
        let event = CalendarEvent::new("watch", "Night watch", 22 * HOUR, 26 * HOUR);
        Agenda::new("agenda", [Day(0), Day(1)], vec![event])
            .zone(Zone::utc())
            .detail(|_, _, _| div().child(sokkel_gpui::probe("details")).child("Two on watch"))
            .open(open.clone())
            .on_open_change(cx.listener(|held, open: &Option<SharedString>, _, cx| {
                held.state = open.clone();
                cx.notify();
            }))
    });
    let shown = stage.names().into_iter().filter(|(name, _)| name == "details").count();
    assert_eq!(shown, 1);
    let inside = stage.find("details").center();
    stage.press_at(inside, 1);
    assert!(
        stage.update(|_, cx| view.read(cx).state.is_some()),
        "a press inside leaves it open"
    );
}

fn the_choice_changes_in_a_drag() {
    const HOUR: i64 = 3_600_000;
    let (mut stage, view) = stage(("nightly-export", 0_usize), |(chosen, _), _, cx| {
        let lane = |id: &'static str| TimelineLane::new(id, id, [TimelineRun::new("next", 6 * HOUR)]);
        RunTimeline::new("runs", 0, 12 * HOUR, [lane("nightly-export"), lane("sync-inventory")])
            .now(HOUR)
            .selected(SharedString::from(*chosen))
            .on_shift(cx.listener(|held, _: &TimelineShift, _, _| held.state.1 += 1))
    });
    let handle = stage.find("Upcoming runs of nightly-export").center();
    stage.drag_and_hold(handle, handle + point(px(60.0), px(0.0)));
    for chosen in ["none", "nightly-export"] {
        stage.update(|_, cx| {
            view.update(cx, |held, cx| {
                held.state.0 = chosen;
                cx.notify();
            })
        });
    }
    stage.carry_to(handle + point(px(90.0), px(0.0)));
    stage.let_go();
    assert_eq!(stage.update(|_, cx| view.read(cx).state.1), 0);
}

fn a_question_goes_with_its_action() {
    let (mut stage, view) = stage(true, |running, _, _| {
        let card = TaskCard::new("task", "Export harbor", TaskState::Executing).now(0);
        match running {
            true => card.action(TaskAction::new("Stop", |_, _| {}).confirm("Stop the export?")),
            false => card,
        }
    });
    stage.click("Stop");
    assert!(stage.has("Keep"));
    for running in [false, true] {
        stage.update(|_, cx| {
            view.update(cx, |held, cx| {
                held.state = running;
                cx.notify();
            })
        });
    }
    assert!(!stage.has("Keep"));
}

fn a_list_fits_its_items_to_its_height() {
    let (mut stage, view) = stage(150.0, |height, _, _| {
        let items = (1..=5).map(|nth| {
            ActivityItem::new(format!("{nth}"), format!("Run {nth}"), "today")
                .action(format!("Open {nth}"), |_, _, _| {})
        });
        gpui::div()
            .w(px(400.0))
            .h(px(*height))
            .child(ActivityList::new("list", items).no_head().fit())
    });
    let mut shown = |height: f32| {
        stage.update(|_, cx| {
            view.update(cx, |held, cx| {
                held.state = height;
                cx.notify();
            })
        });
        (1..=5).filter(|nth| stage.has(&format!("Open {nth}"))).count()
    };
    assert_eq!(shown(150.0), 2, "and the line that counts the rest");
    assert_eq!(shown(400.0), 5);
    assert_eq!(shown(20.0), 0);
}

fn a_title_holds_a_line_break() {
    let (mut stage, _) = stage((), |_, _, _| {
        let words = "nightly-export\nof harbor";
        col()
            .w(px(200.0))
            .child(ItemCard::new("item", words))
            .child(ApiLink::new("link", words))
    });
    // measured once the width is known, where gpui panics on a break
    stage.settle();
}

fn a_name_refused_later_is_kept_open() {
    let (mut stage, view) = stage(0, |_, _, cx| {
        let view = cx.entity();
        Tree::new("tree", "Jobs", vec![TreeNode::new("intake", "Intake")]).on_rename_later(move |to, _, cx| {
            view.update(cx, |view, _| view.state += 1);
            let taken = to.name.as_ref() == "Harbor";
            cx.spawn(async move |cx| {
                cx.background_executor().timer(std::time::Duration::from_secs(1)).await;
                if taken {
                    Err("That name is taken.".into())
                } else {
                    Ok(())
                }
            })
        })
    });
    stage.keys("tab f2");
    stage.type_text("Harbor");
    stage.keys("enter enter");
    stage.update(|_, cx| assert_eq!(view.read(cx).state, 1, "asked once"));
    stage.advance(std::time::Duration::from_secs(1));
    assert!(
        stage.heard().iter().any(|said| said == "That name is taken."),
        "{:?}",
        stage.heard()
    );
    stage.type_text("s");
    stage.keys("enter");
    stage.advance(std::time::Duration::from_secs(1));
    stage.keys("f2");
    stage.keys("escape");
    stage.update(|_, cx| assert_eq!(view.read(cx).state, 2));
}

const SETUP: &str = "otpauth://totp/Tidevann:ada@example.org?secret=JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP&issuer=Tidevann";

/// The text that a scanner reads from what the window draws.
fn scanned(stage: &mut Stage) -> Option<String> {
    let image = stage.image();
    let (width, height) = (image.width() as usize, image.height() as usize);
    let mut gray =
        rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| image.get_pixel(x as u32, y as u32).0[1]);
    let grids = gray.detect_grids();
    grids.first().and_then(|grid| grid.decode().ok()).map(|(_, text)| text)
}

fn a_scanner_reads_the_code() {
    for level in [QrLevel::Low, QrLevel::Medium, QrLevel::Quartile, QrLevel::High] {
        for (side, room) in [(200.0, 400.0), (240.0, 187.0), (333.0, 400.0)] {
            let (mut stage, _) = stage((), move |(), _, _| {
                let code = QrCode::new("setup", "Setup", SETUP).level(level).size(side);
                div().p(px(7.5)).child(div().w(px(room)).child(code))
            });
            assert_eq!(
                scanned(&mut stage).as_deref(),
                Some(SETUP),
                "{level:?} at {side} in {room}"
            );
        }
    }
}
