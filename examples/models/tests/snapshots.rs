//! The model runner's pictures: its pages, pulls and answers on their way, and what opens over
//! them.

use std::time::Duration;

use gpui::{Context, Entity, Window};
use models::Models;
use sokkel_gpui::{now, set_now};
use tidevann_shared::shots::{NOW, Stage, put, shot, take};

const THINKER: &str = "Why does a bigger model write slower than a small one? Think it through.";

/// Has the app do something, and lets what follows from it settle.
fn have(stage: &mut Stage, app: &Entity<Models>, act: impl FnOnce(&mut Models, &mut Window, &mut Context<Models>)) {
    stage.update(|window, cx| {
        app.update(cx, |app, cx| {
            act(app, window, cx);
            cx.notify();
        })
    });
    stage.settle();
}

/// Lets time pass, the held clock moving with it.
fn wait(stage: &mut Stage, millis: u64) {
    for _ in 0..millis / 50 {
        stage.update(|_, cx| set_now(Some(now(cx) + 50), cx));
        stage.advance(Duration::from_millis(50));
    }
}

fn found(stage: &mut Stage, _: &Entity<Models>) {
    wait(stage, 1500);
}

/// Pulls the last variant of the first few entries the library does not have it of.
fn pull(stage: &mut Stage, app: &Entity<Models>, count: usize) {
    have(stage, app, |app, window, cx| {
        app.run(window, cx, |engine| {
            let mut pulled = 0;
            for entry in models::data::catalog::catalog() {
                let variant = entry.variants.last().expect("a variant");
                if pulled < count && engine.pull(entry, variant).is_ok() {
                    pulled += 1;
                }
            }
        });
    });
}

fn pulls(stage: &mut Stage, app: &Entity<Models>) {
    pull(stage, app, 5);
    wait(stage, 4000);
    have(stage, app, |app, window, cx| {
        let ids: Vec<String> = app.engine.downloads.rows().iter().map(|pull| pull.id.clone()).collect();
        app.run(window, cx, |engine| {
            engine.pause_pull(&ids[0]);
            engine.cancel_pull(&ids[1]);
        });
    });
    wait(stage, 1000);
}

/// A model that thinks, asked in the conversation open, so far along.
fn streams(stage: &mut Stage, app: &Entity<Models>, millis: u64) {
    have(stage, app, |app, window, cx| {
        let id = app.frame.path[1].clone();
        app.engine.set_model(&id, "reef-8b-q4_k_m");
        app.send(THINKER, window, cx);
    });
    wait(stage, millis);
}

fn deletes(stage: &mut Stage, app: &Entity<Models>) {
    have(stage, app, |app, window, cx| {
        let model = app.engine.conversations.rows()[0].model.clone();
        app.ask_delete(vec![model], window, cx);
    });
}

fn main() {
    let shots = vec![
        shot("library", ""),
        shot("library-cards", "library").act(|stage, _| {
            stage.click("Grid");
            stage.settle();
        }),
        shot("library-chosen", "library").dark().act(|stage, app| {
            put(stage, app, |app: &mut Models| {
                let rows = app.engine.models.rows().iter().take(3);
                app.library.selected = rows.map(|model| model.id.clone().into()).collect();
            });
        }),
        shot("model", "library/tide-7b-instruct-q4_k_m").tall(1500.0),
        shot("disk", "disk").tall(2000.0),
        shot("discover", "discover").act(found),
        shot("discover-entry", "discover").act(|stage, app| {
            found(stage, app);
            put(stage, app, |app: &mut Models| {
                let entry = &models::data::catalog::catalog()[0];
                app.discover.open = Some(entry.id.clone().into());
            });
            wait(stage, 300);
        }),
        shot("downloads", "downloads").act(pulls),
        shot("chat", "chat"),
        shot("chat-streaming", "chat")
            .dark()
            .act(|stage, app| streams(stage, app, 5500)),
        shot("chat-settings", "chat").act(|stage, app| put(stage, app, |app: &mut Models| app.desk.panel = true)),
        shot("chat-new", "chat").act(|stage, app| have(stage, app, Models::new_chat)),
        shot("compare", "compare").tall(1300.0),
        shot("compare-streaming", "compare")
            .tall(1300.0)
            .dark()
            .act(|stage, _| {
                stage.click("Run all again");
                wait(stage, 5000);
            }),
        shot("runner", "runner").tall(1500.0),
        shot("runner-stopped", "runner").act(|stage, app| {
            have(stage, app, |app, window, cx| {
                app.run(window, cx, |engine| engine.stop_runner())
            });
            wait(stage, 2000);
        }),
        shot("settings", "settings"),
        shot("delete", "library").act(deletes),
        shot("palette", "library").act(|stage, _| {
            stage.keys("cmd-k");
            stage.settle();
        }),
        shot("phone-chat", "chat").phone(),
        shot("phone-conversations", "chat")
            .phone()
            .act(|stage, app| put(stage, app, |app: &mut Models| app.chat.sheet = true)),
        shot("phone-library", "library").phone().dark(),
    ];
    take::<Models>(NOW, shots);
}
