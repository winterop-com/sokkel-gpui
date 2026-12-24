//! The app's pictures, at 2026-11-18 09:00 UTC.

use std::time::Duration;

use studio::Studio;
use tidevann_shared::shots::{Act, NOW, Stage, put, shot, take};

const PIPELINE: &str = "file/harbor-nightly-export";

/// Puts the caret at the end of the file shown: its editor is the lowest part of its name.
fn at_the_end(stage: &mut Stage, name: &str) {
    stage.activate();
    let names = stage.names();
    let named = names.iter().filter(|(one, _)| one == name).map(|(_, at)| *at);
    let editor = named.max_by(|a, b| f32::from(a.size.height).total_cmp(&f32::from(b.size.height)));
    stage.press_at(editor.expect("the editor is shown").center(), 1);
    stage.keys("cmd-down");
}

fn main() {
    let step: Act<Studio> = |stage, _| {
        stage.activate();
        stage.click("validate, validate");
        stage.click("Step");
    };
    let started: Act<Studio> = |stage, _| {
        stage.activate();
        stage.click("Run");
        stage.advance(Duration::from_millis(3500));
    };
    let ran: Act<Studio> = |stage, _| {
        stage.activate();
        stage.click("Run");
        stage.advance(Duration::from_secs(60));
    };
    let listed: Act<Studio> = |stage, _| {
        stage.activate();
        stage.click("Run");
        stage.advance(Duration::from_secs(60));
        stage.click("Run");
        stage.click("Runs");
    };
    let one: Act<Studio> = |stage, _| {
        stage.activate();
        stage.click("Run");
        stage.advance(Duration::from_secs(60));
        stage.click("Open run");
    };
    let broken: Act<Studio> = |stage, _| {
        at_the_end(stage, "nightly-export.yaml");
        stage.type_text("  - id: [");
    };
    let picking: Act<Studio> = |stage, app| {
        put(stage, app, |app| {
            app.backend.prefs.pipeline_view = studio::model::PipelineView::Graph;
        });
        stage.activate();
        stage.click("Add a step");
    };
    let popped: Act<Studio> = |stage, _| {
        stage.activate();
        stage.click("Pop out");
    };
    let refused: Act<Studio> = |stage, _| {
        at_the_end(stage, "slow-steps.sql");
        stage.type_text(" limit many");
        stage.keys("cmd-enter");
    };
    let new: Act<Studio> = |stage, _| {
        stage.activate();
        stage.click("New file");
        stage.type_text("Harbor plan");
    };
    let closing: Act<Studio> = |stage, _| {
        at_the_end(stage, "nightly-export.yaml");
        stage.type_text("# more");
        stage.click("Close nightly-export.yaml");
    };
    let palette: Act<Studio> = |stage, _| {
        stage.activate();
        stage.keys("cmd-p");
    };
    let settings: Act<Studio> = |stage, app| {
        put(stage, app, |app| app.frame.settings = Some("editor".into()));
    };
    take(
        NOW,
        vec![
            shot("pipeline", PIPELINE),
            shot("pipeline_step", PIPELINE).dark().act(step),
            shot("pipeline_running", PIPELINE).act(started),
            shot("pipeline_ran", PIPELINE).act(ran),
            shot("pipeline_broken", PIPELINE).act(broken),
            shot("pipeline_picking", PIPELINE).act(picking),
            shot("pipeline_popped", PIPELINE).act(popped),
            shot("pipeline_phone", PIPELINE).phone(),
            shot("schema", "file/harbor-order-schema"),
            shot("query", "file/juniper-slow-steps").dark(),
            shot("query_refused", "file/juniper-slow-steps").act(refused),
            shot("table", "table/runs"),
            shot("runs", "runs"),
            shot("runs_listed", PIPELINE).act(listed),
            shot("run", PIPELINE).act(one),
            shot("run_phone", PIPELINE).phone().act(one),
            shot("new_file", PIPELINE).act(new),
            shot("closing", PIPELINE).act(closing),
            shot("open_file", PIPELINE).act(palette),
            shot("settings", PIPELINE).act(settings),
        ],
    );
}
