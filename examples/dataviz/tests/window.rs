//! What a person does with the datasets, the charts and the boards, pressed and typed in a window.

use std::path::PathBuf;
use std::rc::Rc;

use dataviz::model::{Aggregate, ColumnType, Dataset, DatasetSource, Preferences, Span, ViewKind};
use dataviz::share::unpack;
use dataviz::{Kept, Visualizer};
use gpui::Entity;
use sokkel_gpui_testkit::run;
use tidevann_shared::Demo as _;
use tidevann_shared::shots::{NOW, Stage, put, stage};

struct Home {
    stage: Stage,
    app: Entity<Visualizer>,
}

impl Home {
    fn at(path: &str) -> Self {
        let (mut stage, app) = stage::<Visualizer>((1440.0, 1500.0), false, false, NOW, path);
        stage.activate();
        Self { stage, app }
    }

    fn read<R>(&mut self, read: impl FnOnce(&Visualizer) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    fn go(&mut self, path: &str) {
        put(&mut self.stage, &self.app, |app| app.go(path));
    }

    fn path(&mut self) -> String {
        self.read(|app| app.frame.path.join("/"))
    }

    fn press_all(&mut self, names: &[&str]) {
        for name in names {
            self.stage.click(name);
        }
    }

    /// Presses the one of that name drawn last, as in a dialog over a page with the same words.
    fn press_last(&mut self, name: &str) {
        let names = self.stage.names();
        let at = names.iter().rev().find(|(one, _)| one == name);
        let at = at.unwrap_or_else(|| panic!("no part named `{name}` among {names:?}"));
        self.stage.press_at(at.1.center(), 1);
    }

    /// Opens the import with the caret where rows are pasted.
    fn ask_rows(&mut self) {
        self.press_all(&["Import", "Paste"]);
        self.press_last("Rows");
    }

    fn dataset(&mut self, name: &str) -> Dataset {
        let named = |app: &Visualizer| app.datasets.rows().iter().find(|one| one.name == name).cloned();
        self.read(named)
            .unwrap_or_else(|| panic!("no dataset is called {name}"))
    }

    fn copied(&mut self) -> String {
        let text = self.stage.update(|_, cx| cx.read_from_clipboard()?.text());
        text.expect("something was copied")
    }

    fn paste(&mut self, text: &str) {
        let item = gpui::ClipboardItem::new_string(text.to_owned());
        self.stage.update(|_, cx| cx.write_to_clipboard(item));
        self.stage
            .keys(if cfg!(target_os = "macos") { "cmd-v" } else { "ctrl-v" });
    }
}

/// A file of these bytes in a folder of the test's own, which goes with it.
struct File(PathBuf);

impl File {
    fn new(name: &str, bytes: &[u8]) -> Self {
        let folder = std::env::temp_dir().join(format!("dataviz-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let path = folder.join(name);
        std::fs::write(&path, bytes).expect("a file");
        Self(path)
    }
}

impl Drop for File {
    fn drop(&mut self) {
        std::fs::remove_dir_all(self.0.parent().expect("its folder")).ok();
    }
}

impl Home {
    fn drop_file(&mut self, file: &File) {
        let at = self.stage.find("Choose a file").center();
        self.stage.hold_files(&[&file.0.to_string_lossy()], at);
        self.stage.drop_files();
        self.stage.settle();
    }
}

fn pasted_rows_become_a_dataset() {
    let mut home = Home::at("datasets");
    home.ask_rows();
    home.paste("Quay;Depth;Checked\nNorth;12,5;2026-01-02\nSouth;9;2026-02-03\n");
    home.press_last("Import");
    let made = home.dataset("Pasted data");
    assert_eq!(home.path(), format!("datasets/{}", made.id));
    assert_eq!((made.source, made.rows.len()), (DatasetSource::Paste, 2));
    let kinds: Vec<ColumnType> = made.columns.iter().map(|column| column.kind).collect();
    assert_eq!(kinds, [ColumnType::Text, ColumnType::Text, ColumnType::Date]);
}

fn a_file_dropped_is_read_and_named() {
    let file = File::new("harbor-calls.csv", b"\xef\xbb\xbfQuay,Calls\nNorth,4\nSouth,7\nWest,\n");
    let mut home = Home::at("datasets");
    home.stage.click("Import");
    home.drop_file(&file);
    home.press_last("Import");
    let made = home.dataset("harbor calls");
    assert_eq!(made.description, "Imported from harbor-calls.csv.");
    assert_eq!(made.columns[0].name, "Quay", "the mark at its start is no letter");
    assert_eq!(made.columns[1].kind, ColumnType::Number);
}

fn odd_files_are_refused_or_read_and_never_break() {
    let deep = [b"[".repeat(200_000), b"]".repeat(200_000)].concat();
    let wide = [b"a,".repeat(5_000), b"\n".to_vec(), b"1,".repeat(5_000)].concat();
    let cases: [(&str, &[u8]); 9] = [
        ("empty.csv", b""),
        ("space.csv", b" \n\t\n"),
        ("quote.csv", b"a,b\n\"never closed,1\n2,3"),
        ("bytes.csv", b"\x00\xff\xfe,\xc3\x28\n\x80,\xed\xa0\x80\n"),
        ("ragged.csv", b"a,b\n1\n1,2,3,4\n,\n"),
        ("odd.json", b"[{\"a\":1e999},{\"a\":{\"b\":[1]}},null,3]"),
        ("cut.json", b"[{\"a\":1"),
        ("deep.json", &deep),
        ("wide.csv", &wide),
    ];
    let mut home = Home::at("datasets");
    for (name, bytes) in cases {
        let file = File::new(name, bytes);
        home.stage.click("Import");
        home.drop_file(&file);
        home.press_last("Import");
        home.go("charts");
        home.go("datasets");
    }
    let large = File::new("large.csv", &b"1234567,\n".repeat(700_000));
    let before = home.read(|app| app.datasets.rows().len());
    home.stage.click("Import");
    home.drop_file(&large);
    home.press_last("Import");
    assert_eq!(home.read(|app| app.datasets.rows().len()), before);
    assert!(home.stage.has("Choose a file"), "the dialog stands");
}

fn cells_rows_and_columns_change_in_place() {
    let mut home = Home::at("datasets");
    home.ask_rows();
    home.paste("Quay,Calls\nNorth,4\nSouth,7");
    home.press_last("Import");
    let rows = |home: &mut Home| -> Vec<Vec<String>> {
        let rows = home.dataset("Pasted data").rows;
        rows.iter().map(|row| row.cells.clone()).collect()
    };
    home.stage.click("Row");
    assert_eq!(rows(&mut home)[0], ["", ""]);
    let quay = home.stage.find("import-r1 Quay · text").center();
    home.stage.press_at(quay, 2);
    home.stage
        .keys(if cfg!(target_os = "macos") { "cmd-a" } else { "ctrl-a" });
    home.stage.type_text("Quay 1");
    home.stage.keys("enter");
    assert_eq!(rows(&mut home)[1], ["Quay 1", "4"]);

    home.press_all(&["Columns", "Column"]);
    let made = home.dataset("Pasted data");
    assert_eq!(made.columns[2].name, "New column");
    assert!(made.rows.iter().all(|row| row.cells.len() == 3));
    assert_ne!(made.rows[0].id, made.rows[1].id);
}

fn a_view_is_picked_and_the_chart_saved() {
    let mut home = Home::at("build");
    home.press_all(&["Pie", "Count", "Name"]);
    home.stage.type_text("Calls by quay");
    home.stage.keys("enter");
    let path = home.path();
    let chart = home.read(|app| app.charts.rows()[0].clone());
    assert_eq!(path, format!("charts/{}", chart.id));
    assert_eq!(chart.name, "Calls by quay");
    assert_eq!(
        (chart.spec.view, chart.spec.aggregate),
        (ViewKind::Pie, Aggregate::Count)
    );
    assert_eq!(chart.spec.limit, 10, "a pie of everything has too many slices");
}

fn leaving_an_unsaved_chart_asks_first() {
    let mut home = Home::at("charts");
    let chart = home.read(|app| app.charts.rows()[0].clone());
    let path = format!("charts/{}", chart.id);
    home.go(&path);
    home.stage.click("Boards");
    assert_eq!(home.path(), "boards", "nothing has changed yet");
    home.go(&path);
    home.stage.click(if chart.spec.view == ViewKind::Table {
        "Pie"
    } else {
        "Table"
    });
    home.stage.click("Settings");
    assert!(home.read(|app| app.frame.settings.is_some()), "settings stand over it");
    home.stage.keys("escape");
    home.stage.click("Boards");
    home.stage.click("Stay");
    assert_eq!(home.path(), path);
    home.stage.click("Discard");
    home.stage.click("Boards");
    assert_eq!(home.path(), "boards", "the changes were given up");
}

fn the_window_asks_before_an_unsaved_chart_is_lost() {
    let mut home = Home::at("build");
    home.stage.update(|_, cx| sokkel_gpui::desktop::start("Visualizer", cx));
    home.stage
        .keys(if cfg!(target_os = "macos") { "cmd-w" } else { "ctrl-w" });
    home.stage.click("Stay");
    assert_eq!(home.path(), "build");
}

fn a_shared_link_opens_the_same_chart() {
    let mut home = Home::at("charts");
    let chart = home.read(|app| app.charts.rows()[0].clone());
    let dataset = home
        .read(|app| app.datasets.get(&chart.dataset_id).cloned())
        .expect("its data");
    home.go(&format!("charts/{}", chart.id));
    home.press_all(&["Share", "Copy link"]);
    let link = home.copied();
    assert!(link.contains("#/shared/z"), "{link}");
    home.stage.keys("escape");
    let app = home.app.clone();
    home.stage
        .update(|window, cx| app.update(cx, |app, cx| app.ask_link(window, cx)));
    home.stage.settle();
    home.paste(&link);
    home.press_last("Open");
    home.stage.settle();
    home.stage.click("Keep a copy");
    let kept = home.read(|app| app.charts.rows()[0].clone());
    assert_eq!((&kept.name, &kept.spec), (&chart.name, &chart.spec));
    let data = home
        .read(|app| app.datasets.get(&kept.dataset_id).cloned())
        .expect("its data");
    assert_eq!(data.source, DatasetSource::Link);
    assert_eq!((data.columns, data.rows.len()), (dataset.columns, dataset.rows.len()));
}

fn broken_links_open_nothing() {
    let mut home = Home::at("datasets");
    for packed in ["zAAAA", "j%%%", "hello", "", "jeyJ2Ijo5fQ", "\u{e5}pen", "z\u{1f30a}"] {
        home.go(&format!("shared/{packed}"));
        home.stage.settle();
        assert!(!home.stage.has("Keep a copy"), "{packed}");
        assert!(unpack(packed).is_err(), "{packed}");
    }
    let app = home.app.clone();
    home.stage
        .update(|window, cx| app.update(cx, |app, cx| app.ask_link(window, cx)));
    home.stage.settle();
    let path = home.path();
    home.paste("https://dataviz.tidevann.example.org/#/boards");
    home.press_last("Open");
    assert_eq!(home.path(), path, "what is no chart's link opens nothing");
}

fn a_chart_taken_off_a_board_comes_back() {
    let mut home = Home::at("boards");
    let board = home.read(|app| app.boards.rows()[0].clone());
    home.go(&format!("boards/{}", board.id));
    let items = |home: &mut Home| home.read(|app| app.boards.get(&board.id).expect("it").items.clone());
    home.press_all(&["Panel actions", "Remove from board"]);
    assert_eq!(items(&mut home).len(), board.items.len() - 1);
    home.stage.click("Undo");
    assert_eq!(items(&mut home), board.items);

    home.stage.click("Edit");
    home.press_all(&["Panel actions", "Remove from board"]);
    assert_eq!(items(&mut home), board.items, "held in a draft");
    home.stage.click("Cancel");
    assert_eq!(items(&mut home), board.items);
}

fn a_board_is_presented_full_screen() {
    let mut home = Home::at("boards");
    let id = home.read(|app| app.boards.rows()[0].id.clone());
    home.go(&format!("boards/{id}"));
    home.stage.click("Present");
    assert_eq!(home.path(), format!("boards/{id}/present"));
    assert!(home.stage.update(|window, _| window.is_fullscreen()));
    home.stage.click("Stop presenting");
    assert_eq!(home.path(), format!("boards/{id}"));
    assert!(!home.stage.update(|window, _| window.is_fullscreen()));
}

fn a_board_made_from_the_builder_starts_with_its_chart() {
    let mut home = Home::at("charts");
    let chart = home.read(|app| app.charts.rows()[0].clone());
    home.go(&format!("charts/{}", chart.id));
    home.press_all(&["Add to board", "New board"]);
    home.stage.type_text("Morning");
    home.stage.keys("enter");
    let board = home.read(|app| app.boards.rows()[0].clone());
    assert_eq!(
        (board.name.as_str(), home.path()),
        ("Morning", format!("boards/{}", board.id))
    );
    assert_eq!((&board.items[0].chart_id, board.items[0].span), (&chart.id, Span::Half));
}

fn a_dataset_goes_with_its_charts() {
    let mut home = Home::at("datasets");
    let dataset = home.read(|app| app.charts.rows()[0].dataset_id.clone());
    home.go(&format!("datasets/{dataset}"));
    home.press_all(&["More", "Delete"]);
    home.press_last("Delete");
    assert_eq!(home.path(), "datasets");
    assert!(home.read(|app| app.datasets.get(&dataset).is_none()));
    assert!(home.read(|app| app.charts.rows().iter().all(|chart| chart.dataset_id != dataset)));
    // the boards keep the places of charts that are gone, and say so
    let boards: Vec<String> = home.read(|app| app.boards.rows().iter().map(|board| board.id.clone()).collect());
    for board in boards {
        home.go(&format!("boards/{board}"));
    }
    home.go("build");
    home.go("charts/none");
    home.stage.click("Leave");
    assert_eq!(home.path(), "charts/none");
    assert!(!home.stage.has("Save"));
}

fn what_is_kept_comes_back() {
    let mut home = Home::at("datasets");
    let fresh = home.read(|app| app.kept());
    assert_eq!(fresh, Kept::default(), "nothing has changed yet");
    home.ask_rows();
    home.paste("Quay,Calls\nNorth,4");
    home.press_last("Import");
    let kept = home.read(|app| app.kept());
    let text = serde_json::to_string(&kept).expect("it is written");
    let back: Kept = serde_json::from_str(&text).expect("it is read");
    assert_eq!(back, kept);
    let mut other = Home::at("datasets");
    let app = other.app.clone();
    other
        .stage
        .update(|window, cx| app.update(cx, |app, cx| app.restore(back, window, cx)));
    let (ours, theirs) = (home.dataset("Pasted data"), other.dataset("Pasted data"));
    assert_eq!(ours, theirs);
    assert!(!Rc::ptr_eq(&ours.rows, &theirs.rows));
    assert_eq!(other.read(|app| app.prefs.clone()), Preferences::default());
}

fn main() {
    run(&[
        ("pasted rows become a dataset", pasted_rows_become_a_dataset),
        ("a file dropped is read and named", a_file_dropped_is_read_and_named),
        (
            "odd files are refused or read, and never break",
            odd_files_are_refused_or_read_and_never_break,
        ),
        (
            "cells, rows and columns change in place",
            cells_rows_and_columns_change_in_place,
        ),
        (
            "a view is picked and the chart saved",
            a_view_is_picked_and_the_chart_saved,
        ),
        (
            "leaving an unsaved chart asks first",
            leaving_an_unsaved_chart_asks_first,
        ),
        (
            "the window asks before an unsaved chart is lost",
            the_window_asks_before_an_unsaved_chart_is_lost,
        ),
        ("a shared link opens the same chart", a_shared_link_opens_the_same_chart),
        ("broken links open nothing", broken_links_open_nothing),
        (
            "a chart taken off a board comes back",
            a_chart_taken_off_a_board_comes_back,
        ),
        ("a board is presented full screen", a_board_is_presented_full_screen),
        (
            "a board made from the builder starts with its chart",
            a_board_made_from_the_builder_starts_with_its_chart,
        ),
        ("a dataset goes with its charts", a_dataset_goes_with_its_charts),
        ("what is kept comes back", what_is_kept_comes_back),
    ]);
}
