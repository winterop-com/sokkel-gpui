//! The files of a folder as tiles, the permission matrix, the capability picker and the hover card.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{Entity, Modifiers, SharedString, div, point, prelude::*, px};
use sokkel_gpui::{
    Button, Capability, CapabilityPicker, DragData, FileEntry, FileGrid, FileKind, FileTile, GrantChange, Grants,
    HoverCard, MatrixGroup, MatrixPermission, MatrixRole, PermissionMatrix, PickerItem, TextLink, col, count_changes,
    drop_place, probe, row, scroll_area,
};
use sokkel_gpui_testkit::Stage;

use crate::{Held, Test, stage};

pub const TESTS: &[Test] = &[
    ("file grid: the keys go over the tiles", the_keys_go_over_the_tiles),
    ("file grid: a press selects and opens", a_press_selects_and_opens),
    (
        "file grid: a long folder draws those in view",
        a_long_folder_draws_those_in_view,
    ),
    ("file grid: the page scrolls to a tile", the_page_scrolls_to_a_tile),
    (
        "file grid: a file that goes leaves its place",
        a_file_that_goes_leaves_its_place,
    ),
    ("file grid: a tile is dragged", a_tile_is_dragged),
    (
        "file tile: it opens and selects by key",
        a_tile_opens_and_selects_by_key,
    ),
    ("matrix: a cell tells its change", a_cell_tells_its_change),
    (
        "matrix: a built-in role does not change",
        a_built_in_role_does_not_change,
    ),
    ("matrix: one role at a time", one_role_at_a_time),
    ("picker: the keys pick an item", the_keys_pick_an_item),
    (
        "picker: the search and the chips narrow it",
        the_search_and_the_chips_narrow_it,
    ),
    ("picker: the focus outlives its chip", the_focus_outlives_its_chip),
    (
        "picker: a long list draws those in view",
        a_long_list_draws_those_in_view,
    ),
    ("hover card: the pointer opens it", the_pointer_opens_a_card),
    ("hover card: the pointer goes onto it", the_pointer_goes_onto_a_card),
    ("hover card: the focus opens it", the_focus_opens_a_card),
    ("hover card: Escape closes it", escape_closes_a_card),
];

#[derive(Default)]
struct Folder {
    files: Rc<Vec<FileEntry>>,
    selected: Vec<SharedString>,
    opened: Vec<SharedString>,
}

fn files(count: usize) -> Folder {
    let file = |nth: usize| {
        let name = format!("run-{nth}.log");
        FileEntry::new(name.clone(), name, FileKind::Text).size(2_048)
    };
    Folder {
        files: Rc::new((0..count).map(file).collect()),
        ..Folder::default()
    }
}

fn grid(folder: &Folder, cx: &mut gpui::Context<Held<Folder>>) -> FileGrid {
    FileGrid::new("folder", "Runs", folder.files.clone())
        .selected(folder.selected.clone())
        .on_select(cx.listener(|held, ids: &[SharedString], _, cx| {
            held.state.selected = ids.to_vec();
            cx.notify();
        }))
        .on_open(cx.listener(|held, file: &FileEntry, _, _| held.state.opened.push(file.id.clone())))
        .drag_kind("file")
}

/// Four tiles in a row, in a box that is 400 tall.
fn folder(count: usize) -> (Stage, Entity<Held<Folder>>) {
    stage(files(count), |folder, _, cx| {
        div().w(px(680.0)).h(px(400.0)).p(px(8.0)).child(grid(folder, cx))
    })
}

fn opened(stage: &mut Stage, view: &Entity<Held<Folder>>) -> Vec<SharedString> {
    stage.update(|_, cx| view.update(cx, |held, _| std::mem::take(&mut held.state.opened)))
}

fn selected(stage: &mut Stage, view: &Entity<Held<Folder>>) -> Vec<SharedString> {
    stage.update(|_, cx| view.read(cx).state.selected.clone())
}

fn the_keys_go_over_the_tiles() {
    let (mut stage, view) = folder(10);
    stage.keys("tab enter");
    assert_eq!(opened(&mut stage, &view), ["run-0.log"]);
    stage.keys("right down enter");
    assert_eq!(opened(&mut stage, &view), ["run-5.log"]);
    stage.keys("down enter");
    assert_eq!(
        opened(&mut stage, &view),
        ["run-9.log"],
        "the row below has one more tile"
    );
    stage.keys("home enter end enter");
    assert_eq!(opened(&mut stage, &view), ["run-0.log", "run-9.log"]);
    stage.keys("home space right right shift-space");
    assert_eq!(selected(&mut stage, &view), ["run-0.log", "run-1.log", "run-2.log"]);
    stage.keys("space");
    assert_eq!(selected(&mut stage, &view), ["run-0.log", "run-1.log"]);
    assert!(opened(&mut stage, &view).is_empty(), "Space selects");
}

fn a_press_selects_and_opens() {
    let (mut stage, view) = folder(10);
    stage.click("run-1.log");
    assert_eq!(opened(&mut stage, &view), ["run-1.log"]);
    stage.click("Select run-2.log");
    assert_eq!(selected(&mut stage, &view), ["run-2.log"]);
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    stage.click_with("run-4.log", shift);
    assert_eq!(selected(&mut stage, &view), ["run-2.log", "run-3.log", "run-4.log"]);
    assert!(
        opened(&mut stage, &view).is_empty(),
        "a press with Shift or on a checkbox does not open"
    );
    // the keys go on from the pressed tile
    stage.keys("right enter");
    assert_eq!(opened(&mut stage, &view), ["run-5.log"]);
}

fn a_long_folder_draws_those_in_view() {
    let (mut stage, view) = folder(1_000);
    let tiles = |stage: &mut Stage| {
        let names = stage.names().into_iter().map(|(name, _)| name);
        names.filter(|name| name.starts_with("run-")).count()
    };
    let few = tiles(&mut stage);
    assert!((8..=40).contains(&few), "{few} tiles are drawn");
    stage.keys("tab end enter");
    assert_eq!(opened(&mut stage, &view), ["run-999.log"]);
    assert!(stage.has("run-999.log") && !stage.has("run-0.log"));
    let few = tiles(&mut stage);
    assert!((4..=40).contains(&few), "{few} tiles are drawn");
    stage.keys("home pagedown enter");
    let far = opened(&mut stage, &view);
    assert!(far[0] != "run-0.log" && stage.has(&far[0]), "a page down is {far:?}");
}

fn the_page_scrolls_to_a_tile() {
    let (mut stage, view) = stage(files(100), |folder, window, cx| {
        let grid = grid(folder, cx);
        let page = scroll_area("page", window, cx, |area| {
            area.child(col().flex_none().child(div().h(px(300.0)).flex_none()).child(grid))
        });
        div().w(px(680.0)).h(px(400.0)).child(page.size_full())
    });
    assert!(!stage.has("run-60.log"), "the tiles below the page are not drawn");
    stage.keys("tab end enter");
    assert_eq!(opened(&mut stage, &view), ["run-99.log"]);
    assert!(stage.has("run-99.log"));
    let last = stage.find("run-99.log");
    assert!(
        last.bottom() <= px(400.0) && last.top() >= px(0.0),
        "the tile is in view: {last:?}"
    );
}

fn a_file_that_goes_leaves_its_place() {
    let (mut stage, view) = folder(6);
    // the grip of the third file has the focus as the file goes
    stage.keys("tab right right tab");
    stage.update(|_, cx| {
        view.update(cx, |held, cx| {
            let mut files = held.state.files.to_vec();
            files.remove(2);
            held.state.files = Rc::new(files);
            cx.notify();
        })
    });
    stage.settle();
    stage.keys("shift-tab enter");
    assert_eq!(opened(&mut stage, &view), ["run-3.log"]);
}

/// Three tiles beside a place that takes files, and how many files came to it.
fn with_bin() -> (Stage, Rc<Cell<usize>>) {
    let dropped = Rc::new(Cell::new(0));
    let hear = dropped.clone();
    let (stage, _) = stage(files(3), move |folder, _, cx| {
        let hear = hear.clone();
        let bin = div()
            .id("bin")
            .relative()
            .w(px(180.0))
            .h(px(200.0))
            .on_drop(move |data: &DragData, _, _| {
                assert_eq!((data.kind.as_ref(), data.id.as_ref()), ("file", "run-1.log"));
                hear.set(hear.get() + 1);
            })
            .child(probe("Archive"))
            .child(drop_place("Archive", |data| data.kind == "file"));
        row()
            .items_start()
            .child(div().w(px(380.0)).child(grid(folder, cx)))
            .child(bin)
    });
    (stage, dropped)
}

fn a_tile_is_dragged() {
    let (mut stage, dropped) = with_bin();
    let (from, to) = (stage.find("run-1.log").center(), stage.find("Archive").center());
    stage.drag(from, to);
    assert_eq!(dropped.get(), 1);
    let (mut stage, dropped) = with_bin();
    stage.keys("tab right tab space right space");
    assert_eq!(dropped.get(), 1, "the grip moves it from the keyboard");
}

fn a_tile_opens_and_selects_by_key() {
    let (mut stage, view) = stage((0, false), |(_, on), _, cx| {
        let file = FileEntry::new("plan", "plan.pdf", FileKind::Pdf);
        div().w(px(160.0)).child(
            FileTile::new("plan", file)
                .selected(*on)
                .on_select(cx.listener(|held, on: &bool, _, cx| {
                    held.state.1 = *on;
                    cx.notify();
                }))
                .on_open(cx.listener(|held, _: &FileEntry, _, _| held.state.0 += 1)),
        )
    });
    stage.keys("tab enter space");
    assert_eq!(stage.update(|_, cx| view.read(cx).state), (2, false));
    stage.keys("tab space");
    assert_eq!(stage.update(|_, cx| view.read(cx).state), (2, true));
}

fn groups() -> Vec<MatrixGroup> {
    vec![MatrixGroup::new(
        "runs",
        "Runs",
        [
            MatrixPermission::new("read", "View runs"),
            MatrixPermission::new("start", "Start runs"),
        ],
    )]
}

fn roles() -> Vec<MatrixRole> {
    vec![
        MatrixRole::new("admin", "Admin").locked(true),
        MatrixRole::new("operator", "Operator"),
    ]
}

fn grants() -> Grants {
    Grants::new()
        .role("admin", ["read", "start"])
        .role("operator", ["read"])
}

fn matrix(width: f32) -> (Stage, Entity<Held<(Grants, f32)>>) {
    stage((grants(), width), |(now, width), _, cx| {
        let matrix = PermissionMatrix::new("access", "Access", roles(), groups())
            .value(now.clone())
            .saved(grants())
            .on_change(cx.listener(|held, change: &GrantChange, _, cx| {
                held.state.0.set(&change.role, &change.permission, change.granted);
                cx.notify();
            }));
        div().w(px(*width)).child(matrix)
    })
}

fn a_cell_tells_its_change() {
    let (mut stage, view) = matrix(580.0);
    assert!(!stage.has("Changed"));
    stage.click("Start runs for Operator");
    let now = stage.update(|_, cx| view.read(cx).state.0.clone());
    assert!(now.has("operator", "start"));
    assert_eq!(count_changes(&now, &grants(), &roles(), &groups()), 1);
    assert!(stage.has("Changed"));
    stage.click("Start runs for Operator");
    assert!(!stage.has("Changed"), "it is as it was saved");
}

fn a_built_in_role_does_not_change() {
    let (mut stage, view) = matrix(580.0);
    assert!(stage.has("Built in, read-only"));
    // Tab goes from the table to the checkbox of the role that is built in, then to that of the other role
    stage.keys("tab tab space");
    let same = stage.update(|_, cx| view.read(cx).state.0 == grants());
    assert!(same);
    stage.keys("tab space");
    let now = stage.update(|_, cx| view.read(cx).state.0.clone());
    assert!(!now.has("operator", "read"), "the focus is on one checkbox only");
    stage.click("Start runs for Admin");
    let still = stage.update(|_, cx| view.read(cx).state.0.has("admin", "start"));
    assert!(still);
}

fn one_role_at_a_time() {
    let (mut stage, view) = matrix(300.0);
    assert!(!stage.has("View runs for Operator"));
    let cell = stage.find("View runs for Admin");
    assert!(cell.right() <= px(300.0), "the cell is in view: {cell:?}");
    stage.click("Role");
    stage.click("Operator");
    assert!(stage.has("View runs for Operator") && !stage.has("View runs for Admin"));
    stage.update(|_, cx| {
        view.update(cx, |held, cx| {
            held.state.1 = 580.0;
            cx.notify();
        })
    });
    stage.settle();
    assert!(stage.has("View runs for Operator") && stage.has("View runs for Admin"));
    assert!(!stage.has("Role"));
    stage.update(|window, cx| assert!(window.focused(cx).is_some_and(|focus| focus.is_rendered(window))));
}

fn blocks() -> Vec<PickerItem> {
    vec![
        PickerItem::new("http.fetch")
            .name("Fetch")
            .group("Sources")
            .capabilities(["reads", "network"]),
        PickerItem::new("file.read").group("Sources").capabilities(["reads"]),
        PickerItem::new("rows.filter").name("Filter").group("Transform"),
        PickerItem::new("mail.send").name("Send").capabilities(["network"]),
    ]
}

fn picker(items: Vec<PickerItem>) -> (Stage, Entity<Held<Vec<SharedString>>>) {
    let items = Rc::new(items);
    stage(Vec::new(), move |_, _, cx| {
        let able = ["reads", "network"].map(|id| Capability::new(id, id));
        div().w(px(480.0)).h(px(400.0)).child(
            CapabilityPicker::new("blocks", items.clone(), able)
                .on_select(cx.listener(|held, code: &SharedString, _, _| held.state.push(code.clone()))),
        )
    })
}

fn picks(stage: &mut Stage, view: &Entity<Held<Vec<SharedString>>>) -> Vec<SharedString> {
    stage.update(|_, cx| view.update(cx, |held, _| std::mem::take(&mut held.state)))
}

fn the_keys_pick_an_item() {
    let (mut stage, view) = picker(blocks());
    stage.keys("tab enter");
    assert_eq!(
        picks(&mut stage, &view),
        ["http.fetch"],
        "the first row has the highlight"
    );
    stage.keys("down enter end enter down enter");
    assert_eq!(picks(&mut stage, &view), ["file.read", "mail.send", "mail.send"]);
    stage.keys("home alt-down enter alt-up enter up enter");
    assert_eq!(picks(&mut stage, &view), ["rows.filter", "http.fetch", "http.fetch"]);
    stage.click("Send");
    assert_eq!(picks(&mut stage, &view), ["mail.send"]);
    stage.keys("enter");
    assert_eq!(
        picks(&mut stage, &view),
        ["mail.send"],
        "the pointer moved the highlight"
    );
}

fn the_search_and_the_chips_narrow_it() {
    let (mut stage, view) = picker(blocks());
    stage.click("reads");
    assert!(stage.has("Fetch") && stage.has("file.read") && !stage.has("Filter") && !stage.has("Send"));
    stage.click("network");
    assert!(stage.has("Fetch") && !stage.has("file.read"));
    stage.click("Clear the filters");
    assert!(stage.has("Send") && !stage.has("Clear the filters"));
    // the search has the focus now
    stage.type_text(" FILTER ");
    assert!(stage.has("Filter") && !stage.has("Fetch"));
    stage.keys("enter");
    assert_eq!(picks(&mut stage, &view), ["rows.filter"]);
}

fn the_focus_outlives_its_chip() {
    let (mut stage, view) = picker(blocks());
    stage.keys("tab");
    stage.type_text("filter");
    stage.keys("enter");
    assert_eq!(picks(&mut stage, &view), ["rows.filter"]);
    // both chips leave nothing, so Tab goes over them
    stage.keys("tab enter shift-tab");
    let (mut stage, view) = picker(blocks());
    stage.keys("tab tab space tab tab space");
    assert!(!stage.has("Clear the filters"));
    stage.keys("down enter");
    assert_eq!(picks(&mut stage, &view), ["file.read"], "the search has the focus");
}

fn a_long_list_draws_those_in_view() {
    let item = |nth: usize| {
        PickerItem::new(format!("block-{nth}"))
            .description("Reads a file.")
            .capabilities(["reads"])
    };
    let (mut stage, view) = picker((0..1_000).map(item).collect());
    let rows = |stage: &mut Stage| {
        let names = stage.names().into_iter().map(|(name, _)| name);
        names.filter(|name| name.starts_with("block-")).count()
    };
    let few = rows(&mut stage);
    assert!((4..=30).contains(&few), "{few} rows are drawn");
    stage.keys("tab end enter");
    assert_eq!(picks(&mut stage, &view), ["block-999"]);
    let last = stage.find("block-999");
    assert!(last.bottom() <= px(400.0), "the last row is in view: {last:?}");
}

/// A link with a card, and a button after it.
fn card() -> Stage {
    let (stage, _) = stage((), |_, _, _| {
        let content = |_: &mut gpui::Window, _: &mut gpui::App| {
            div()
                .relative()
                .h(px(60.0))
                .child(probe("the card"))
                .child(Button::new("copy", "Copy"))
        };
        col()
            .items_start()
            .gap(px(200.0))
            .child(
                HoverCard::new("service")
                    .trigger(TextLink::new("api", "Orders API").on_click(|_, _, _| {}))
                    .content(content),
            )
            .child(Button::new("after", "After"))
    });
    stage
}

const REST: Duration = Duration::from_millis(610);
const LEFT: Duration = Duration::from_millis(310);

fn the_pointer_opens_a_card() {
    let mut stage = card();
    stage.hover("Orders API");
    stage.advance(Duration::from_millis(500));
    assert!(!stage.has("the card"), "the pointer has to rest");
    stage.advance(Duration::from_millis(110));
    assert!(stage.has("the card"));
    stage.hover("After");
    assert!(stage.has("the card"), "the pointer has time to come to the card");
    stage.advance(LEFT);
    assert!(!stage.has("the card"));
    stage.hover("Orders API");
    stage.advance(Duration::from_millis(300));
    stage.hover("After");
    stage.advance(REST);
    assert!(!stage.has("the card"), "the pointer only went over the link");
}

fn the_pointer_goes_onto_a_card() {
    let mut stage = card();
    stage.hover("Orders API");
    stage.advance(REST);
    stage.hover("After");
    stage.advance(Duration::from_millis(100));
    stage.hover("the card");
    stage.advance(Duration::from_secs(2));
    assert!(stage.has("the card"));
    stage.click("Copy");
    stage.advance(LEFT);
    assert!(stage.has("the card"), "a press in the card does not close it");
    let away = stage.find("After").center() + point(px(200.0), px(0.0));
    stage.press_at(away, 1);
    assert!(!stage.has("the card"), "a press outside does");
}

fn the_focus_opens_a_card() {
    let mut stage = card();
    stage.activate();
    stage.keys("tab");
    assert!(stage.has("the card"), "it does not wait for the keyboard");
    stage.keys("tab");
    assert!(!stage.has("the card"), "the focus went to the next control");
    stage.keys("enter shift-tab");
    assert!(stage.has("the card"));
}

fn escape_closes_a_card() {
    let mut stage = card();
    stage.activate();
    stage.keys("tab escape");
    assert!(!stage.has("the card"));
    stage.advance(REST);
    assert!(!stage.has("the card"), "it stays closed");
    stage.hover("Orders API");
    stage.advance(REST);
    assert!(stage.has("the card"), "the pointer opens it again");
    stage.keys("escape");
    assert!(!stage.has("the card"));
}
