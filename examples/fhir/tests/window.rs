//! What someone does with the workbench, pressed and typed in a window.

use std::time::Duration;

use fhir::Fhir;
use fhir::data::model::version_of;
use fhir::pages::fhirpath::Answer;
use gpui::Entity;
use sokkel_gpui_testkit::run;
use tidevann_shared::Demo as _;
use tidevann_shared::shots::{NOW, Stage, stage};

struct Work {
    stage: Stage,
    app: Entity<Fhir>,
}

impl Work {
    fn at(path: &str) -> Self {
        let (mut stage, app) = stage::<Fhir>((1280.0, 800.0), false, false, NOW, path);
        stage.activate();
        Self { stage, app }
    }

    fn read<R>(&mut self, read: impl FnOnce(&Fhir) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    fn put<R>(&mut self, put: impl FnOnce(&mut Fhir) -> R) -> R {
        let app = self.app.clone();
        let out = self.stage.update(|_, cx| {
            app.update(cx, |app, cx| {
                cx.notify();
                put(app)
            })
        });
        self.stage.settle();
        out
    }

    fn page(&mut self) -> String {
        self.read(|app| app.frame.path.join("/"))
    }

    fn wait(&mut self) {
        self.stage.advance(Duration::from_secs(2));
    }

    /// Writes `text` over what the largest part of this name holds.
    fn write(&mut self, name: &str, text: &str) {
        let names = self.stage.names();
        let named = names.iter().filter(|(one, _)| one == name).map(|(_, at)| *at);
        let area = |at: &gpui::Bounds<gpui::Pixels>| f32::from(at.size.width) * f32::from(at.size.height);
        let editor = named.max_by(|a, b| area(a).total_cmp(&area(b)));
        self.stage.press_at(editor.expect("the editor is shown").center(), 1);
        self.stage.keys("cmd-a");
        self.stage.type_text(text);
    }

    /// Puts a draft of the resource open, as its editor would.
    fn draft(&mut self, change: impl FnOnce(&str) -> String) {
        let app = self.app.clone();
        self.stage.update(|window, cx| {
            app.update(cx, |app, cx| {
                let state = app.resource.as_ref().expect("a resource is open").state.clone();
                let text = change(&state.read(cx).text(cx));
                state.update(cx, |state, cx| state.set_text(text.clone(), window, cx));
                let key = app.resource.as_ref().expect("a resource is open").key.clone();
                app.type_resource(&key, &text);
                cx.notify();
            });
        });
        self.stage.settle();
    }

    /// Presses the last of what has this name: a dialog's button, not the page's under it.
    fn click_last(&mut self, name: &str) {
        let names = self.stage.names();
        let last = names.iter().rev().find(|(one, _)| one == name);
        let at = last.unwrap_or_else(|| panic!("no {name} among {names:?}")).1;
        self.stage.press_at(at.center(), 1);
    }

    fn version(&mut self, key: &str) -> Option<f64> {
        self.read(|app| app.backend.resources.get(key).map(|row| version_of(&row.resource)))
    }
}

fn a_resource_is_saved_as_a_new_version() {
    let key = "Patient/pat-001";
    let mut work = Work::at("resources/Patient/pat-001");
    let before = work.version(key).unwrap();
    work.stage.keys("cmd-s");
    work.wait();
    assert_eq!(work.version(key), Some(before), "nothing was changed");
    work.write(key, "{ ");
    assert!(work.read(|app| app.editing.draft(key).is_some()), "a draft is kept");
    work.stage.keys("cmd-s");
    work.wait();
    assert_eq!(work.version(key), Some(before), "it does not read as JSON");
    assert!(
        work.read(|app| !app.editing.answer(key).is_empty()),
        "the server's findings are kept"
    );
    work.stage.click("Revert");
    assert!(work.read(|app| app.editing.draft(key).is_none()));
    work.draft(|text| text.replacen("\"active\": true", "\"active\": false", 1));
    work.stage.keys("cmd-s");
    work.wait();
    assert_eq!(work.version(key), Some(before + 1.0));
    assert!(work.read(|app| app.editing.draft(key).is_none()));
}

fn a_draft_waits_while_other_pages_are_read() {
    let mut work = Work::at("resources/Patient/pat-001");
    work.draft(|text| text.replacen("\"active\": true", "\"active\": false", 1));
    work.put(|app| app.go("search"));
    work.put(|app| app.go("resources/Patient/pat-001"));
    let app = work.app.clone();
    let text = work.stage.update(|_, cx| {
        let open = app.read(cx).resource.as_ref().expect("a resource is open");
        open.state.read(cx).text(cx)
    });
    assert!(text.contains("\"active\": false"));
}

fn a_resource_is_made_and_deleted() {
    let mut work = Work::at("resources/Organization/new");
    work.draft(|text| text.replacen("\"name\": \"\"", "\"name\": \"Clinic by the pier\"", 1));
    work.stage.click("Create");
    work.wait();
    let page = work.page();
    let key = page.strip_prefix("resources/").expect("it opened").to_owned();
    assert_eq!(work.version(&key), Some(1.0), "{page}");
    work.stage.click("Delete");
    work.click_last("Delete");
    work.wait();
    assert_eq!(work.version(&key), None);
    assert_eq!(work.page(), "resources/Organization");
}

fn a_resource_pointed_at_stays() {
    let key = "Patient/pat-001";
    let mut work = Work::at("resources/Patient/pat-001");
    work.stage.click("Delete");
    work.click_last("Delete");
    work.wait();
    assert!(work.version(key).is_some());
    assert!(work.read(|app| !app.editing.answer(key).is_empty()));
}

fn an_expression_is_evaluated_as_it_is_typed() {
    let mut work = Work::at("fhirpath/Patient/pat-001");
    assert!(matches!(
        work.read(|app| app.playground.answer.clone()),
        Answer::Done { items: 1, .. }
    ));
    work.write("FHIRPath expression", "name.given(");
    assert!(matches!(
        work.read(|app| app.playground.answer.clone()),
        Answer::Refused { .. }
    ));
    work.put(|app| app.prefs.live = false);
    work.write("FHIRPath expression", "id | gender");
    assert_eq!(work.read(|app| app.playground.answer.clone()), Answer::Nothing);
    work.stage.keys("cmd-enter");
    assert!(matches!(
        work.read(|app| app.playground.answer.clone()),
        Answer::Done { items: 2, .. }
    ));
}

fn a_search_is_run_and_kept() {
    let mut work = Work::at("search");
    work.write("Query", "Library?status=draft");
    let ran = work.read(|app| app.finder.ran.clone());
    assert_ne!(ran, "Library?status=draft", "it runs on Enter");
    work.stage.keys("enter");
    assert_eq!(work.read(|app| app.finder.ran.clone()), "Library?status=draft");
    let held = work.read(|app| app.backend.searches().len());
    work.write("Query", "Patient?gender=female");
    work.stage.keys("enter");
    work.stage.click("Save");
    work.stage.type_text("Women");
    work.stage.keys("enter");
    work.wait();
    assert_eq!(work.read(|app| app.backend.searches().len()), held + 1);
}

fn a_library_is_made_and_published() {
    let mut work = Work::at("cql");
    work.stage.click("New");
    work.wait();
    let page = work.page();
    let id = page.strip_prefix("cql/").expect("it opened").to_owned();
    work.stage.click("Publish");
    work.wait();
    let key = format!("Library/{id}");
    let status = work.read(|app| {
        app.backend
            .resources
            .get(&key)
            .map(|row| row.resource["status"].clone())
    });
    assert_eq!(status, Some("active".into()));
    // its content is fixed now, until the version is raised
    work.write(&format!("{key} CQL"), "library NewLibrary1 version '0.1.0'\n// more\n");
    let version = work.version(&key);
    work.stage.keys("cmd-s");
    work.wait();
    assert_eq!(work.version(&key), version);
    work.write(&format!("{key} CQL"), "library NewLibrary1 version '0.2.0'\n// more\n");
    work.stage.keys("cmd-s");
    work.wait();
    assert_eq!(work.version(&key), version.map(|version| version + 1.0));
}

/// Whatever is typed, the page answers.
fn hard_texts_are_refused_not_fatal() {
    let mut work = Work::at("fhirpath/server");
    work.put(|app| app.playground.chosen = "server".into());
    work.put(|app| app.go("fhirpath"));
    for expression in [
        "(".repeat(20_000),
        "-".repeat(20_000),
        "repeat(%context)".to_owned(),
        "descendants().descendants().descendants()".to_owned(),
        "'\u{0}\u{1f600}'.toChars()".to_owned(),
        "'(' .matches('(((((')".to_owned(),
    ] {
        let app = work.app.clone();
        work.stage.update(|window, cx| {
            app.update(cx, |app, cx| {
                app.playground.write(expression, window, cx);
                cx.notify();
            });
        });
        work.stage.settle();
    }
    let mut work = Work::at("resources/Patient/pat-001");
    for text in [
        "[".repeat(20_000),
        "{\"a\":".repeat(5_000),
        "\u{0}".to_owned(),
        "1e999999".to_owned(),
    ] {
        work.draft(|_| text);
        work.stage.keys("cmd-s");
        work.wait();
    }
    assert!(work.version("Patient/pat-001").is_some());
}

fn main() {
    run(&[
        (
            "a_resource_is_saved_as_a_new_version",
            a_resource_is_saved_as_a_new_version,
        ),
        (
            "a_draft_waits_while_other_pages_are_read",
            a_draft_waits_while_other_pages_are_read,
        ),
        ("a_resource_is_made_and_deleted", a_resource_is_made_and_deleted),
        ("a_resource_pointed_at_stays", a_resource_pointed_at_stays),
        (
            "an_expression_is_evaluated_as_it_is_typed",
            an_expression_is_evaluated_as_it_is_typed,
        ),
        ("a_search_is_run_and_kept", a_search_is_run_and_kept),
        ("a_library_is_made_and_published", a_library_is_made_and_published),
        ("hard_texts_are_refused_not_fatal", hard_texts_are_refused_not_fatal),
    ]);
}
