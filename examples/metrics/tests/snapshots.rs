//! The app's pictures, at 2026-11-18 09:00 UTC.

use metrics::Metrics;
use tidevann_shared::shots::{Act, NOW, Shot, put, shot, take};

fn shots() -> Vec<Shot<Metrics>> {
    let edit: Act<Metrics> = |stage, _| stage.click("Edit");
    let share: Act<Metrics> = |stage, _| {
        stage.click("Share");
        stage.click("Lock the time range");
    };
    let empty: Act<Metrics> = |stage, _| {
        stage.activate();
        stage.click("New");
        stage.type_text("Night shift");
        stage.keys("enter");
    };
    let inspect: Act<Metrics> = |stage, app| {
        put(stage, app, |app| app.inspect("services-7"));
    };
    let thresholds: Act<Metrics> = |stage, _| {
        stage.click("Add thresholds");
        stage.click("Add step");
    };
    let leave: Act<Metrics> = |stage, _| {
        stage.click("Stat");
        stage.click("Workers");
    };
    let fired: Act<Metrics> = |stage, _| stage.click("Fired");
    let rule: Act<Metrics> = |stage, _| stage.click("New rule");
    vec![
        shot("services", "d/services"),
        shot("services_whole", "d/services").tall(1570.0).dark(),
        shot("services_phone", "d/services").phone(),
        shot("workers", "d/workers").tall(1040.0),
        shot("jobs", "d/jobs").tall(1090.0),
        shot("arranging", "d/jobs").act(edit),
        shot("logs", "d/workers?view=workers-9"),
        shot("inspect", "d/services").act(inspect),
        shot("share", "d/services?range=1h&service=api").act(share),
        shot("empty", "dashboards").act(empty),
        shot("dashboards", "dashboards"),
        shot("editor", "d/services/new"),
        shot("editor_whole", "d/services/edit/services-1")
            .tall(1620.0)
            .dark()
            .act(thresholds),
        shot("editor_phone", "d/services/new").phone(),
        shot("leaving", "d/workers/new").act(leave),
        shot("alerts", "alerts"),
        shot("alerts_fired", "alerts").dark().act(fired),
        shot("alerts_phone", "alerts").phone(),
        shot("rule", "alerts").tall(1000.0).act(rule),
        shot("settings", "settings"),
    ]
}

fn main() {
    take(NOW, shots());
}
