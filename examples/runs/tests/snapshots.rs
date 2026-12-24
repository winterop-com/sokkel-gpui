//! Takes the console's pictures, at 2026-11-18 09:00 UTC, and compares them with the saved ones.
//!
//! `make snap ONLY=runs_` takes the ones whose name holds a word; `UPDATE_SNAPSHOTS=1` saves what
//! was drawn. Look at a picture before saving it.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use gpui::{Entity, point, prelude::*, px};
use runs::{Console, DEMO_START};
use sokkel_gpui::{Appearance, Scheme};
use sokkel_gpui_testkit::{Stage, compare};

type Act = fn(&mut Stage, &Entity<Console>);

const WINDOW: (f32, f32) = (1280.0, 800.0);
const TALL: (f32, f32) = (1280.0, 1500.0);
const PHONE: (f32, f32) = (390.0, 844.0);

struct Shot {
    name: &'static str,
    path: &'static str,
    size: (f32, f32),
    dark: bool,
    act: Act,
}

fn still(_: &mut Stage, _: &Entity<Console>) {}

/// Changes the console by hand and draws it again.
fn put(stage: &mut Stage, console: &Entity<Console>, change: impl FnOnce(&mut Console)) {
    stage.update(|_, cx| {
        console.update(cx, |console, cx| {
            change(console);
            cx.notify();
        })
    });
    stage.settle();
}

/// Opens the second newest run beside the list.
fn beside(stage: &mut Stage, console: &Entity<Console>) {
    put(stage, console, |console| {
        let id = console.runs[1].run.id.clone();
        console.open(&id);
    });
}

fn shots() -> Vec<Shot> {
    let shot = |name, path, size, act| Shot {
        name,
        path,
        size,
        dark: false,
        act,
    };
    let dark = |name, path, size, act| Shot {
        dark: true,
        ..shot(name, path, size, act)
    };
    const FAILED: &str = "runs/run_toos50a9";
    let arrange: Act = |stage, _| stage.click("Edit");
    let drag: Act = |stage, _| {
        stage.click("Edit");
        let from = stage.find("Move Runs").center();
        let to = stage.find("Move Queued").center();
        stage.drag_and_hold(from, point(to.x - px(60.0), to.y + px(20.0)));
    };
    let choose: Act = |stage, _| {
        stage.click("Edit");
        let from = stage.find("Move Runs").center();
        let to = stage.find("Move Queued").center();
        stage.drag(from, point(to.x - px(60.0), to.y + px(20.0)));
        stage.click("Done");
    };
    let palette: Act = |stage, _| {
        stage.activate();
        stage.keys("cmd-k");
        stage.type_text("nig");
    };
    let new_job: Act = |stage, _| {
        stage.activate();
        stage.click("New");
    };
    let typed_job: Act = |stage, _| {
        stage.activate();
        stage.click("New");
        stage.type_text("Weekly cleanup");
    };
    let refused_job: Act = |stage, _| {
        stage.activate();
        stage.click("New");
        stage.click("Make job");
    };
    let made_job: Act = |stage, _| {
        stage.activate();
        stage.click("New");
        stage.type_text("Weekly cleanup");
        stage.click("Make job");
    };
    let steps: Act = |stage, console| {
        beside(stage, console);
        stage.click("Steps");
    };
    let log: Act = |stage, console| {
        beside(stage, console);
        stage.click("Log");
    };
    let started: Act = |stage, console| {
        stage.click("Run a job");
        stage.click("nightly-export");
        let _ = console;
    };
    let cancel: Act = |stage, console| {
        put(stage, console, |console| {
            let id = console.runs[0].run.id.clone();
            console.cancelling = vec![id];
        });
    };
    let chosen: Act = |stage, console| {
        put(stage, console, |console| {
            let ids = console.runs.iter().take(3);
            console.list.selected = ids.map(|run| run.run.id.clone().into()).collect();
        });
    };
    let view: Act = |stage, _| {
        stage.click("All runs");
        stage.click("Failures");
    };
    let keys: Act = |stage, _| {
        stage.click("Account");
        stage.click("Keyboard shortcuts");
    };
    let commands: Act = |stage, _| {
        stage.activate();
        stage.keys("cmd-k");
    };
    let states: Act = |stage, _| {
        stage.click("All runs");
        stage.click("Failures");
        stage.click("State is failed");
    };
    let appearance: Act = |stage, _| {
        stage.click("Account");
        stage.click("Appearance");
    };
    let out: Act = |stage, console| put(stage, console, Console::sign_out);
    let recalled: Act = |stage, console| {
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
    let refused: Act = |stage, console| {
        put(stage, console, Console::sign_out);
        stage.activate();
        stage.type_text("ada");
        stage.keys("tab");
        stage.type_text("water");
        stage.keys("enter");
        stage.advance(std::time::Duration::from_millis(700));
    };
    let collapsed: Act = |stage, console| put(stage, console, |console| console.rail_collapsed = true);
    let off: Act = |stage, console| {
        put(stage, console, |console| {
            console.set_prefs(|prefs| prefs.scheduler = false)
        });
    };
    let edit: Act = |stage, _| {
        stage.activate();
        stage.click("Edit Retries");
    };
    let paper: Act = |stage, _| {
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
        shot("overview", "", WINDOW, still),
        shot("overview_whole", "", TALL, still),
        dark("overview_dark", "", TALL, still),
        shot("overview_phone", "", PHONE, still),
        shot("overview_arranging", "", TALL, arrange),
        shot("overview_dragging", "", TALL, drag),
        shot("overview_arranged", "", WINDOW, choose),
        shot("overview_paper", "", WINDOW, paper),
        shot("rail_collapsed", "", WINDOW, collapsed),
        shot("list", "runs", WINDOW, still),
        dark("list_dark", "runs", WINDOW, still),
        shot("list_phone", "runs", PHONE, still),
        shot("list_chosen", "runs", WINDOW, chosen),
        shot("list_view", "runs", WINDOW, view),
        shot("list_started", "runs", WINDOW, started),
        shot("panel", "runs", WINDOW, beside),
        dark("panel_dark", "runs", WINDOW, beside),
        shot("panel_phone", "runs", PHONE, beside),
        shot("panel_steps", "runs", WINDOW, steps),
        shot("panel_log", "runs", WINDOW, log),
        shot("cancel", "runs", WINDOW, cancel),
        shot("run", FAILED, WINDOW, still),
        shot("run_whole", FAILED, TALL, still),
        dark("run_dark", FAILED, TALL, still),
        shot("run_phone", FAILED, PHONE, still),
        shot("run_missing", "runs/run_none", WINDOW, still),
        shot("jobs", "jobs", WINDOW, still),
        dark("jobs_dark", "jobs", WINDOW, still),
        shot("jobs_phone", "jobs", PHONE, still),
        shot("job", "jobs/nightly-export", WINDOW, still),
        dark("job_dark", "jobs/nightly-export", WINDOW, still),
        shot("job_phone", "jobs/nightly-export", PHONE, still),
        shot("job_editing", "jobs/nightly-export", WINDOW, edit),
        shot("new_job", "jobs", WINDOW, new_job),
        shot("new_job_typed", "jobs", WINDOW, typed_job),
        shot("new_job_refused", "jobs", WINDOW, refused_job),
        shot("new_job_made", "jobs", WINDOW, made_job),
        shot("schedules", "schedules", WINDOW, still),
        dark("schedules_dark", "schedules", WINDOW, still),
        shot("schedules_phone", "schedules", PHONE, still),
        shot("schedules_off", "schedules", WINDOW, off),
        shot("settings", "settings", WINDOW, still),
        shot("settings_phone", "settings", PHONE, still),
        shot("appearance", "", WINDOW, appearance),
        shot("palette", "runs", WINDOW, palette),
        shot("palette_of_a_run", FAILED, WINDOW, commands),
        shot("shortcuts", "", WINDOW, keys),
        shot("sign_in", "", WINDOW, out),
        shot("sign_in_recalled", "", WINDOW, recalled),
        shot("sign_in_refused", "", WINDOW, refused),
        shot("sign_in_phone", "", PHONE, out),
        shot("missing", "nowhere", WINDOW, still),
        shot("list_states", "runs", WINDOW, states),
    ]
}

fn draw(shot: &Shot, path: &Path) -> Result<(), String> {
    let appearance = Appearance {
        scheme: if shot.dark { Scheme::Dark } else { Scheme::Light },
        ..Default::default()
    };
    let mut held = None;
    let mut stage = Stage::with_assets(
        sokkel_gpui::Assets::with(runs::Pictures),
        shot.size,
        shot.size == PHONE,
        appearance,
        |window, cx| {
            runs::init(cx);
            sokkel_gpui::set_now(Some(DEMO_START), cx);
            let console = cx.new(|cx| {
                let mut console = Console::at(DEMO_START, window, cx);
                console.go(shot.path);
                console
            });
            held = Some(console.clone());
            console.into()
        },
    );
    if let Some(console) = held {
        (shot.act)(&mut stage, &console);
    }
    compare(path, &stage.image()).map_err(|difference| format!("{difference:?}"))
}

fn main() {
    let only = std::env::var("ONLY").unwrap_or_default();
    let words: Vec<&str> = only.split_whitespace().collect();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    let mut shots = shots();
    shots.retain(|shot| words.is_empty() || words.iter().any(|word| format!("runs_{}", shot.name).contains(word)));
    let mut failed = Vec::new();
    for shot in &shots {
        let path = folder.join(format!("runs_{}.png", shot.name));
        match catch_unwind(AssertUnwindSafe(|| draw(shot, &path))) {
            Ok(Ok(())) => {}
            Ok(Err(difference)) => failed.push(format!("{}: {difference}", shot.name)),
            Err(_) => failed.push(format!("{}: panicked, see above", shot.name)),
        }
    }
    println!("{} pictures of the console, {} differ", shots.len(), failed.len());
    for line in &failed {
        println!("  {line}");
    }
    if !failed.is_empty() {
        std::process::exit(1);
    }
}
