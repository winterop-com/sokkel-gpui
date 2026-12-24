//! What someone does with the workspace, pressed and typed in a window.

use std::time::Duration;

use gpui::Entity;
use sokkel_gpui_testkit::run;
use studio::Studio;
use studio::app::Asking;
use studio::desk::{Bench, Outcome, Picking};
use studio::model::{PipelineView, RunState};
use tidevann_shared::shots::{NOW, Stage, stage};

const EXPORT: &str = "harbor-nightly-export";

struct Work {
    stage: Stage,
    app: Entity<Studio>,
}

impl Work {
    fn at(path: &str) -> Self {
        Self::tall(path, 800.0)
    }

    fn tall(path: &str, height: f32) -> Self {
        let (mut stage, app) = stage::<Studio>((1280.0, height), false, false, NOW, path);
        stage.activate();
        Self { stage, app }
    }

    fn read<R>(&mut self, read: impl FnOnce(&Studio) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    /// The text of the file shown, as it stands in its editor.
    fn text(&mut self) -> String {
        let app = self.app.clone();
        let text = self
            .stage
            .update(|_, cx| app.read(cx).desk.as_ref().map(|desk| desk.doc.read(cx).text()));
        text.expect("a file is shown").to_string()
    }

    /// Reads what stands beside the file shown.
    fn beside<R>(&mut self, read: impl FnOnce(&Bench) -> R) -> R {
        self.read(|app| read(&app.desk.as_ref().expect("a file is shown").bench))
    }

    fn saved(&mut self, id: &str) -> String {
        self.read(|app| app.backend.file(id).expect("the file is there").text.clone())
    }

    fn dirty(&mut self) -> Vec<String> {
        let app = self.app.clone();
        self.stage.update(|_, cx| app.read(cx).dirty(cx))
    }

    fn page(&mut self) -> String {
        self.read(|app| app.frame.path.join("/"))
    }

    fn wait(&mut self, ms: u64) {
        self.stage.advance(Duration::from_millis(ms));
    }

    /// Writes at the end of the file shown.
    fn write(&mut self, words: &str) {
        let name = self.read(|app| app.file().expect("a file is shown").name.clone());
        let editor = self.editor(&name);
        self.stage.press_at(editor, 1);
        self.stage.keys("cmd-down");
        self.stage.type_text(words);
    }

    /// The middle of the largest part of this name: the editor, not the tab or the row.
    fn editor(&mut self, name: &str) -> gpui::Point<gpui::Pixels> {
        let names = self.stage.names();
        let named = names.iter().filter(|(one, _)| one == name).map(|(_, at)| *at);
        let area = |at: &gpui::Bounds<gpui::Pixels>| f32::from(at.size.width) * f32::from(at.size.height);
        let largest = named.max_by(|a, b| area(a).total_cmp(&area(b)));
        largest.unwrap_or_else(|| panic!("no {name} among {names:?}")).center()
    }
}

fn a_file_is_saved_when_asked() {
    let mut work = Work::at(&format!("file/{EXPORT}"));
    let before = work.saved(EXPORT);
    work.write("# Blåbær\n");
    assert_eq!(work.dirty(), [EXPORT]);
    assert_eq!(work.saved(EXPORT), before);
    work.stage.keys("cmd-s");
    assert!(work.dirty().is_empty());
    assert_eq!(work.saved(EXPORT), format!("{before}# Blåbær\n"));
}

fn the_graph_and_the_text_go_back_together() {
    let mut work = Work::at(&format!("file/{EXPORT}"));
    let before = work.text();
    work.stage.click("validate, validate");
    work.stage.keys("delete");
    let without = work.text();
    assert!(!without.contains("id: validate"), "{without}");
    let said = work.beside(|bench| match bench {
        Bench::Pipeline(bench) => bench.said.as_ref().map(|said| said.words.to_string()),
        _ => None,
    });
    assert_eq!(said.as_deref(), Some("Removed validate. Undo brings it back."));
    work.stage.keys("cmd-z");
    assert_eq!(work.text(), before);
    work.stage.keys("cmd-shift-z");
    assert_eq!(work.text(), without);
}

fn a_step_is_added_after_another() {
    let mut work = Work::at(&format!("file/{EXPORT}"));
    work.stage.click("notify, notify");
    work.stage.click("Add a step");
    let after = work.beside(|bench| match bench {
        Bench::Pipeline(bench) => bench.picking.clone(),
        _ => None,
    });
    assert!(matches!(after, Some(Picking::Button { after: Some(step), .. }) if step == "notify"));
    work.stage.type_text("upload");
    work.stage.keys("enter");
    let text = work.text();
    assert!(text.contains("id: upload-2"), "{text}");
    assert!(text.contains("needs: [notify]"), "{text}");
}

fn a_step_renamed_is_renamed_where_it_is_named() {
    let mut work = Work::at(&format!("file/{EXPORT}"));
    work.stage.click("validate, validate");
    work.stage.click("Step");
    work.stage.click("Id");
    work.stage.keys("cmd-a");
    work.stage.type_text("upload");
    work.stage.keys("enter");
    assert!(work.text().contains("id: validate"), "the name is taken");
    work.stage.keys("cmd-a");
    work.stage.type_text("check");
    work.stage.keys("enter");
    let text = work.text();
    assert!(text.contains("id: check"), "{text}");
    assert!(text.contains("needs: [check]"), "{text}");
    assert!(text.contains("${steps.check.rows}"), "{text}");
}

fn a_setting_of_a_step_is_written_into_the_text() {
    let mut work = Work::tall(&format!("file/{EXPORT}"), 1600.0);
    work.stage.click("upload, upload");
    work.stage.click("Step");
    work.stage.click("path");
    work.stage.keys("cmd-a");
    work.stage.type_text("daily.json");
    let text = work.text();
    assert!(text.contains("path: daily.json"), "{text}");
    // one stretch of typing is one edit to undo
    work.stage.click("validate, validate");
    work.stage.keys("cmd-z");
    assert!(!work.text().contains("daily.json"));
}

fn a_run_goes_to_its_end() {
    let mut work = Work::at(&format!("file/{EXPORT}"));
    let rows = work.read(|app| {
        app.tables()
            .iter()
            .find(|table| table.name == "runs")
            .map(|table| table.rows.len())
    });
    work.stage.click("Run");
    assert_eq!(work.read(|app| app.backend.runs[0].state), RunState::Running);
    assert!(work.stage.has("Cancel"));
    work.wait(10_000);
    assert_ne!(work.read(|app| app.backend.runs[0].state), RunState::Running);
    let after = work.read(|app| {
        app.tables()
            .iter()
            .find(|table| table.name == "runs")
            .map(|table| table.rows.len())
    });
    assert_eq!(after, rows.map(|rows| rows + 1), "the run is a row to query");
    work.stage.click("Open run");
    assert!(work.page().starts_with("runs/"));
    work.stage.click("Run again");
    assert_eq!(work.read(|app| app.backend.runs.len()), 2);
    work.wait(300);
    work.stage.click("Cancel");
    let states = work.read(|app| {
        app.backend
            .runs_newest()
            .iter()
            .map(|run| run.state)
            .collect::<Vec<_>>()
    });
    assert_eq!(states[0], RunState::Cancelled);
}

fn a_tab_with_changes_asks_before_it_closes() {
    let mut work = Work::at(&format!("file/{EXPORT}"));
    let before = work.saved(EXPORT);
    work.write("# more\n");
    work.stage.keys("cmd-k");
    work.stage.type_text("close the tab");
    work.stage.keys("enter");
    let asking = work.read(|app| app.question.as_ref().map(|question| question.asking.clone()));
    assert_eq!(
        asking,
        Some(Asking::Close {
            ids: vec![EXPORT.to_owned()]
        })
    );
    work.stage.click("Don't save");
    assert_eq!(work.saved(EXPORT), before);
    assert_eq!(work.page(), "file/harbor-order-schema", "the tab in its place");
    work.write(" ");
    work.stage.keys("cmd-k");
    work.stage.type_text("close the other");
    work.stage.keys("enter");
    assert_eq!(work.read(|app| app.backend.prefs.tabs.len()), 1);
}

fn the_window_asks_before_changes_are_lost() {
    let mut work = Work::at(&format!("file/{EXPORT}"));
    work.write("# more\n");
    work.stage.update(|_, cx| sokkel_gpui::desktop::start("Studio", cx));
    work.stage
        .keys(if cfg!(target_os = "macos") { "cmd-w" } else { "ctrl-w" });
    assert!(work.read(|app| app.leaving));
    work.stage.click("Stay");
    assert_eq!(work.dirty(), [EXPORT]);
}

fn a_file_is_renamed_in_its_row() {
    let mut work = Work::at("runs");
    work.stage.click_right("import-orders.yaml");
    work.stage.click("Rename");
    work.stage.keys("cmd-a");
    work.stage.type_text("nightly-export");
    work.stage.keys("enter");
    let named = |app: &Studio| app.backend.file("harbor-import-orders").map(|file| file.name.clone());
    assert_eq!(work.read(named).as_deref(), Some("import-orders.yaml"), "taken");
    work.stage.keys("cmd-a");
    work.stage.type_text("import-all.yaml");
    work.stage.keys("enter");
    assert_eq!(work.read(named).as_deref(), Some("import-all.yaml"));
}

fn a_file_is_made_and_deleted() {
    let mut work = Work::at("file/harbor-order-schema");
    work.stage.click("New file");
    work.stage.type_text("tide-table");
    work.stage.keys("enter");
    let page = work.page();
    assert!(
        page.starts_with("file/") && page != "file/harbor-order-schema",
        "{page}"
    );
    let id = page.trim_start_matches("file/").to_owned();
    let name = work.read(|app| app.backend.file(&id).map(|file| file.name.clone()));
    assert_eq!(
        name.as_deref(),
        Some("tide-table.schema.json"),
        "of the kind of the one shown"
    );
    work.stage.click_right("tide-table.schema.json");
    work.stage.click("Delete");
    work.stage.click("Delete");
    assert!(work.read(|app| app.backend.file(&id).is_none()));
}

fn a_value_tried_is_kept() {
    let mut work = Work::at("file/harbor-order-schema");
    let tried = "A value tried against order.schema.json";
    work.stage.click(tried);
    work.stage.keys("cmd-a");
    work.stage.type_text("[]");
    work.wait(600);
    let kept = work.read(|app| app.backend.samples.get("harbor-order-schema").cloned());
    assert_eq!(kept.as_deref(), Some("[]"));
    // a schema that does not read tries nothing
    work.write("{");
    work.wait(600);
    let (text, app) = (work.text(), work.app.clone());
    let reads = work.stage.update(|_, cx| {
        app.update(cx, |app, cx| match app.desk.as_mut().map(|desk| &mut desk.bench) {
            Some(Bench::Schema(bench)) => bench.schema(&text.into(), cx).is_some(),
            _ => true,
        })
    });
    assert!(!reads);
}

fn a_query_runs_by_its_key() {
    let mut work = Work::at("file/juniper-slow-steps");
    let editor = work.editor("slow-steps.sql");
    work.stage.press_at(editor, 1);
    work.stage.keys("cmd-a");
    work.stage.type_text("select count(*) as many from runs");
    work.stage.keys("cmd-enter");
    let rows = work.beside(|bench| match bench {
        Bench::Query(bench) => match &bench.outcome {
            Outcome::Done { columns, rows, .. } => Some((columns.clone(), rows.len())),
            Outcome::Refused { .. } => None,
        },
        _ => None,
    });
    assert_eq!(rows, Some((vec!["many".to_owned()], 1)));
    work.stage.keys("cmd-a");
    work.stage.type_text("select nothing from runs");
    work.stage.keys("cmd-enter");
    assert!(
        work.beside(|bench| matches!(bench, Bench::Query(bench) if matches!(bench.outcome, Outcome::Refused { .. })))
    );
}

fn the_window_goes_on_in_the_same_document() {
    let mut work = Work::at(&format!("file/{EXPORT}"));
    work.stage.click("Pop out");
    let editor = work.editor("nightly-export.yaml");
    work.stage.press_at(editor, 1);
    work.stage.keys("cmd-down");
    work.stage.type_text("# from the window\n");
    assert!(work.text().ends_with("# from the window\n"));
    work.stage.keys("cmd-s");
    assert!(work.dirty().is_empty());
    work.stage.keys("escape");
    assert!(work.read(|app| app.desk.as_ref().is_some_and(|desk| desk.popped.is_none())));
}

fn the_view_is_kept() {
    let mut work = Work::at(&format!("file/{EXPORT}"));
    work.stage.click("Graph");
    assert_eq!(work.read(|app| app.backend.prefs.pipeline_view), PipelineView::Graph);
    work.stage.click("Tables toggle");
    work.stage.click("runs");
    assert_eq!(work.page(), "table/runs");
}

fn main() {
    run(&[
        ("saving", a_file_is_saved_when_asked),
        ("one undo", the_graph_and_the_text_go_back_together),
        ("a step added", a_step_is_added_after_another),
        ("a step renamed", a_step_renamed_is_renamed_where_it_is_named),
        ("a step set", a_setting_of_a_step_is_written_into_the_text),
        ("a run", a_run_goes_to_its_end),
        ("closing a tab", a_tab_with_changes_asks_before_it_closes),
        ("closing the window", the_window_asks_before_changes_are_lost),
        ("a file renamed", a_file_is_renamed_in_its_row),
        ("a file made and deleted", a_file_is_made_and_deleted),
        ("a value tried", a_value_tried_is_kept),
        ("a query", a_query_runs_by_its_key),
        ("popped out", the_window_goes_on_in_the_same_document),
        ("the view", the_view_is_kept),
    ]);
}
