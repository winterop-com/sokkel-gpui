//! The console's pictures, at 2026-11-18 09:00 UTC.

use gpui::{Entity, point, px};
use runs::{Console, DEMO_START};
use sokkel_gpui::Appearance;
use tidevann_shared::shots::{Act, Shot, Stage, put, shot, take};

/// Opens the second newest run beside the list.
fn beside(stage: &mut Stage, console: &Entity<Console>) {
    put(stage, console, |console| {
        let id = console.runs[1].run.id.clone();
        console.open(&id);
    });
}

fn shots() -> Vec<Shot<Console>> {
    const FAILED: &str = "runs/run_toos50a9";
    let arrange: Act<Console> = |stage, _| stage.click("Edit");
    let drag: Act<Console> = |stage, _| {
        stage.click("Edit");
        let from = stage.find("Move Runs").center();
        let to = stage.find("Move Queued").center();
        stage.drag_and_hold(from, point(to.x - px(60.0), to.y + px(20.0)));
    };
    let choose: Act<Console> = |stage, _| {
        stage.click("Edit");
        let from = stage.find("Move Runs").center();
        let to = stage.find("Move Queued").center();
        stage.drag(from, point(to.x - px(60.0), to.y + px(20.0)));
        stage.click("Done");
    };
    let palette: Act<Console> = |stage, _| {
        stage.activate();
        stage.keys("cmd-k");
        stage.type_text("nig");
    };
    let new_job: Act<Console> = |stage, _| {
        stage.activate();
        stage.click("New");
    };
    let typed_job: Act<Console> = |stage, _| {
        stage.activate();
        stage.click("New");
        stage.type_text("Weekly cleanup");
    };
    let refused_job: Act<Console> = |stage, _| {
        stage.activate();
        stage.click("New");
        stage.click("Make job");
    };
    let made_job: Act<Console> = |stage, _| {
        stage.activate();
        stage.click("New");
        stage.type_text("Weekly cleanup");
        stage.click("Make job");
    };
    let steps: Act<Console> = |stage, console| {
        beside(stage, console);
        stage.click("Steps");
    };
    let log: Act<Console> = |stage, console| {
        beside(stage, console);
        stage.click("Log");
    };
    let started: Act<Console> = |stage, console| {
        stage.click("Run a job");
        stage.click("nightly-export");
        let _ = console;
    };
    let cancel: Act<Console> = |stage, console| {
        put(stage, console, |console| {
            let id = console.runs[0].run.id.clone();
            console.cancelling = vec![id];
        });
    };
    let chosen: Act<Console> = |stage, console| {
        put(stage, console, |console| {
            let ids = console.runs.iter().take(3);
            console.list.selected = ids.map(|run| run.run.id.clone().into()).collect();
        });
    };
    let view: Act<Console> = |stage, _| {
        stage.click("All runs");
        stage.click("Failures");
    };
    let keys: Act<Console> = |stage, _| {
        stage.click("Account");
        stage.click("Keyboard shortcuts");
    };
    let commands: Act<Console> = |stage, _| {
        stage.activate();
        stage.keys("cmd-k");
    };
    let states: Act<Console> = |stage, _| {
        stage.click("All runs");
        stage.click("Failures");
        stage.click("State is failed");
    };
    let appearance: Act<Console> = |stage, _| {
        stage.click("Account");
        stage.click("Appearance");
    };
    let out: Act<Console> = |stage, console| put(stage, console, Console::sign_out);
    let recalled: Act<Console> = |stage, console| {
        put(stage, console, Console::sign_out);
        stage.activate();
        stage.type_text("ada");
        stage.keys("tab");
        stage.type_text("tide");
        stage.click("Remember me");
        stage.click("Sign in");
        stage.advance(std::time::Duration::from_millis(700));
        put(stage, console, Console::sign_out);
        let seam = stage.find("Brand pane width").center();
        stage.drag(seam, point(px(480.0), seam.y));
    };
    let refused: Act<Console> = |stage, console| {
        put(stage, console, Console::sign_out);
        stage.activate();
        stage.type_text("ada");
        stage.keys("tab");
        stage.type_text("water");
        stage.keys("enter");
        stage.advance(std::time::Duration::from_millis(700));
    };
    let collapsed: Act<Console> = |stage, console| put(stage, console, |console| console.frame.rail_collapsed = true);
    let off: Act<Console> = |stage, console| {
        put(stage, console, |console| {
            console.set_prefs(|prefs| prefs.scheduler = false)
        });
    };
    let edit: Act<Console> = |stage, _| {
        stage.activate();
        stage.click("Edit Retries");
    };
    let paper: Act<Console> = |stage, _| {
        stage.update(|_, cx| {
            let look = Appearance {
                theme: "paper".into(),
                ..sokkel_gpui::appearance(cx).clone()
            };
            sokkel_gpui::set_appearance(look, cx);
        });
        stage.settle();
    };
    vec![
        shot("overview", ""),
        shot("overview_whole", "").tall(1500.0),
        shot("overview_dark", "").tall(1500.0).dark(),
        shot("overview_phone", "").phone(),
        shot("overview_arranging", "").tall(1500.0).act(arrange),
        shot("overview_dragging", "").tall(1500.0).act(drag),
        shot("overview_arranged", "").act(choose),
        shot("overview_paper", "").act(paper),
        shot("rail_collapsed", "").act(collapsed),
        shot("list", "runs"),
        shot("list_dark", "runs").dark(),
        shot("list_phone", "runs").phone(),
        shot("list_chosen", "runs").act(chosen),
        shot("list_view", "runs").act(view),
        shot("list_started", "runs").act(started),
        shot("panel", "runs").act(beside),
        shot("panel_dark", "runs").dark().act(beside),
        shot("panel_phone", "runs").phone().act(beside),
        shot("panel_steps", "runs").act(steps),
        shot("panel_log", "runs").act(log),
        shot("cancel", "runs").act(cancel),
        shot("run", FAILED),
        shot("run_whole", FAILED).tall(1500.0),
        shot("run_dark", FAILED).tall(1500.0).dark(),
        shot("run_phone", FAILED).phone(),
        shot("run_missing", "runs/run_none"),
        shot("jobs", "jobs"),
        shot("jobs_dark", "jobs").dark(),
        shot("jobs_phone", "jobs").phone(),
        shot("job", "jobs/nightly-export"),
        shot("job_dark", "jobs/nightly-export").dark(),
        shot("job_phone", "jobs/nightly-export").phone(),
        shot("job_editing", "jobs/nightly-export").act(edit),
        shot("new_job", "jobs").act(new_job),
        shot("new_job_typed", "jobs").act(typed_job),
        shot("new_job_refused", "jobs").act(refused_job),
        shot("new_job_made", "jobs").act(made_job),
        shot("schedules", "schedules"),
        shot("schedules_dark", "schedules").dark(),
        shot("schedules_phone", "schedules").phone(),
        shot("schedules_off", "schedules").act(off),
        shot("settings", "settings"),
        shot("settings_phone", "settings").phone(),
        shot("appearance", "").act(appearance),
        shot("palette", "runs").act(palette),
        shot("palette_of_a_run", FAILED).act(commands),
        shot("shortcuts", "").act(keys),
        shot("sign_in", "").act(out),
        shot("sign_in_recalled", "").act(recalled),
        shot("sign_in_refused", "").act(refused),
        shot("sign_in_phone", "").phone().act(out),
        shot("missing", "nowhere"),
        shot("list_states", "runs").act(states),
    ]
}

fn main() {
    take(DEMO_START, shots());
}
