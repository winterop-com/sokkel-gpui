//! The app's pictures, at 2026-11-18 09:00 UTC.

use fhir::Fhir;
use tidevann_shared::shots::{Act, NOW, Stage, put, shot, take};

const PATIENT: &str = "resources/Patient/pat-001";

/// Puts another text in the editor of the resource open.
fn rewrite(stage: &mut Stage, app: &gpui::Entity<Fhir>, from: &str, to: &str) {
    stage.update(|window, cx| {
        app.update(cx, |app, cx| {
            let state = app.resource.as_ref().expect("a resource is open").state.clone();
            let text = state.read(cx).text(cx).replacen(from, to, 1);
            state.update(cx, |state, cx| state.set_text(text.clone(), window, cx));
            let key = app.resource.as_ref().expect("a resource is open").key.clone();
            app.type_resource(&key, &text);
            cx.notify();
        });
    });
    stage.settle();
}

fn write(stage: &mut Stage, app: &gpui::Entity<Fhir>, expression: &'static str) {
    stage.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.playground.write(expression, window, cx);
            cx.notify();
        });
    });
    stage.settle();
}

fn main() {
    let broken: Act<Fhir> = |stage, app| {
        rewrite(stage, app, "\"female\"", "\"woman\",\n  \"nickname\": \"Ada\"");
        stage.activate();
        stage.click("Problems 2");
        let names = stage.names();
        let first = names.iter().find(|(name, _)| name.starts_with("Expected one of"));
        stage.press_at(first.expect("the problem is listed").1.center(), 1);
    };
    let history: Act<Fhir> = |stage, app| {
        rewrite(stage, app, "\"active\": true", "\"active\": false");
        stage.click("History");
    };
    let references: Act<Fhir> = |stage, _| stage.click("References");
    let refused: Act<Fhir> = |stage, app| write(stage, app, "name.where(use = 'official'\n  .given");
    let server: Act<Fhir> = |stage, _| {
        stage.activate();
        stage.click("Examples");
        stage.click("High blood pressure");
    };
    let parameters: Act<Fhir> = |stage, _| stage.click("Parameters");
    let bundle: Act<Fhir> = |stage, _| stage.click("Bundle");
    let saving: Act<Fhir> = |stage, app| {
        stage.update(|window, cx| {
            app.update(cx, |app, cx| {
                app.finder.write("Encounter?date=ge2026-06-01", window, cx);
                cx.notify();
            });
        });
        stage.settle();
        stage.activate();
        stage.click("Save");
        stage.type_text("Visits since June");
    };
    let palette: Act<Fhir> = |stage, _| {
        stage.activate();
        stage.keys("cmd-k");
        stage.type_text("tro");
    };
    let settings: Act<Fhir> = |stage, app| {
        put(stage, app, |app| app.frame.settings = Some("editors".into()));
    };
    take(
        NOW,
        vec![
            shot("overview", "").tall(1100.0),
            shot("overview_phone", "").phone(),
            shot("patients", "resources/Patient"),
            shot("observations", "resources/Observation").dark(),
            shot("patient", PATIENT),
            shot("patient_problems", PATIENT).act(broken),
            shot("patient_history", PATIENT).dark().act(history),
            shot("condition_references", "resources/Condition/cond-001").act(references),
            shot("resource_missing", "resources/Patient/nobody"),
            shot("resource_phone", PATIENT).phone(),
            shot("fhirpath", "fhirpath"),
            shot("fhirpath_refused", "fhirpath").dark().act(refused),
            shot("fhirpath_server", "fhirpath").act(server),
            shot("libraries", "cql"),
            shot("library", "cql/lib-hypertension").dark(),
            shot("search", "search"),
            shot("search_parameters", "search").act(parameters),
            shot("search_bundle", "search").dark().act(bundle),
            shot("search_saving", "search").act(saving),
            shot("search_phone", "search").phone(),
            shot("palette", "").act(palette),
            shot("settings", "").act(settings),
        ],
    );
}
