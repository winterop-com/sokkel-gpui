//! The editor's pictures.

use std::time::Duration;

use cut::{Asking, Cut};
use gpui::{Context, Entity, Pixels, Point, Window, point, px};
use sokkel_gpui_testkit::Stage;
use tidevann_shared::shots::{NOW, put, shot, take};

/// Moves the playhead of the open project to a second, still.
fn seek(stage: &mut Stage, app: &Entity<Cut>, to: f64) {
    put(stage, app, |app| {
        let editor = app.editor.as_mut().expect("a project is open");
        editor.playback.seek(to, 0.0);
    });
}

/// Does what a handler of the app does.
fn act(stage: &mut Stage, app: &Entity<Cut>, does: impl FnOnce(&mut Cut, &mut Window, &mut Context<Cut>)) {
    stage.update(|window, cx| app.update(cx, |app, cx| does(app, window, cx)));
}

/// Chooses clips by their ids.
fn choose(stage: &mut Stage, app: &Entity<Cut>, ids: &[&'static str]) {
    let ids = ids.iter().map(|id| (*id).into()).collect();
    put(stage, app, |app| app.select(ids));
}

fn center(stage: &mut Stage, name: &str) -> Point<Pixels> {
    stage.find(name).center()
}

fn main() {
    let shots = vec![
        shot("projects", ""),
        shot("projects_dark", "projects")
            .dark()
            .act(|stage, _| stage.hover("Harbor morning")),
        shot("projects_none", "projects").act(|stage, app| {
            for id in ["harbor", "juniper", "larkspur"] {
                act(stage, app, |app, window, cx| app.delete(id, window, cx));
            }
        }),
        shot("new_project", "projects").act(|stage, _| {
            stage.activate();
            stage.click("New");
            stage.type_text("harbor morning");
        }),
        shot("delete", "projects").act(|stage, app| {
            act(stage, app, |app, window, cx| {
                app.ask(Asking::Delete("harbor".into()), window, cx)
            });
        }),
        shot("editor", "p/harbor").act(|stage, app| seek(stage, app, 1.5)),
        shot("editor_dark", "p/juniper").dark().act(|stage, app| {
            seek(stage, app, 3.0);
            stage.activate();
            stage.keys("l l");
        }),
        shot("clip", "p/harbor").act(|stage, app| {
            seek(stage, app, 6.0);
            choose(stage, app, &["harbor-v2"]);
        }),
        shot("title", "p/harbor").dark().act(|stage, app| {
            seek(stage, app, 1.5);
            choose(stage, app, &["harbor-t1"]);
        }),
        shot("sound", "p/larkspur").act(|stage, app| {
            seek(stage, app, 9.0);
            choose(stage, app, &["larkspur-a1"]);
        }),
        shot("several", "p/harbor").act(|stage, app| choose(stage, app, &["harbor-v1", "harbor-v2", "harbor-a1"])),
        shot("dragging", "p/harbor").act(|stage, app| {
            seek(stage, app, 1.5);
            let from = center(stage, "Lighthouse beam");
            stage.drag_and_hold(from, point(px(1120.0), px(512.0)));
        }),
        shot("export", "p/harbor").act(|stage, _| {
            stage.activate();
            stage.click("Export");
        }),
        shot("export_running", "p/harbor").dark().act(|stage, app| {
            stage.activate();
            act(stage, app, Cut::ask_export);
            act(stage, app, Cut::start_export);
            for _ in 0..30 {
                stage.advance(Duration::from_millis(1));
            }
        }),
        shot("exported", "projects").act(|stage, app| {
            stage.activate();
            put(stage, app, |app| app.prefs.title_length = 2.0);
            act(stage, app, |app, window, cx| app.ask(Asking::New, window, cx));
            stage.type_text("Opening title");
            stage.keys("enter t");
            stage.click("Export");
            act(stage, app, Cut::start_export);
            for _ in 0..8 {
                stage.advance(Duration::from_millis(100));
            }
        }),
        shot("settings", "settings/editing"),
        shot("palette", "p/harbor").act(|stage, _| {
            stage.activate();
            stage.keys("cmd-k");
            stage.type_text("project");
        }),
        shot("projects_phone", "projects").phone(),
        shot("editor_phone", "p/harbor")
            .phone()
            .act(|stage, app| seek(stage, app, 1.5)),
    ];
    take(NOW, shots);
}
