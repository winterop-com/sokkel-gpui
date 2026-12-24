//! The app's pictures, without a window. Look at each before saving it.

use std::time::Duration;

use gpui::Entity;
use notes::Notes;
use notes::backend::Asking;
use notes::model::View;
use tidevann_shared::shots::{Act, NOW, Stage, put, shot, take};

fn ask(stage: &mut Stage, app: &Entity<Notes>, what: Asking) {
    stage.update(|window, cx| app.update(cx, |app, cx| app.ask(what, window, cx)));
}

fn main() {
    let typed: Act<Notes> = |stage, _| {
        stage.activate();
        stage.click("nightly-export as markdown");
        stage.keys("cmd-down enter");
        stage.type_text("Blåbærsyltetøy på skjærgården, se [[harb");
    };
    let read: Act<Notes> = |stage, app| {
        put(stage, app, |app| {
            app.backend.prefs.views.insert("retry".into(), View::Read);
            app.panel_tab = "outline".into();
        })
    };
    let properties: Act<Notes> = |stage, app| put(stage, app, |app| app.panel_tab = "properties".into());
    let switcher: Act<Notes> = |stage, _| {
        stage.activate();
        stage.keys("cmd-o");
        stage.type_text("Brønnøysund");
        stage.advance(Duration::from_secs(1));
    };
    let top: Act<Notes> = |stage, _| {
        stage.activate();
        stage.keys("/");
        stage.type_text("retry");
        stage.advance(Duration::from_secs(1));
    };
    let taken: Act<Notes> = |stage, _| {
        stage.activate();
        let (_, field) = stage
            .names()
            .into_iter()
            .rfind(|(name, _)| name == "New note")
            .expect("the field");
        stage.press_at(field.center(), 1);
        stage.type_text("nightly-export");
        stage.keys("enter");
    };
    let row_menu: Act<Notes> = |stage, _| {
        let at = stage.names().into_iter().filter(|(name, _)| name == "Actions").nth(3);
        let at = at.expect("a row's menu").1.center();
        stage.press_at(at, 1);
    };
    let sheet: Act<Notes> = |stage, _| stage.click("Show the panel");
    let shots = vec![
        shot("all", "notes"),
        shot("folder", "folder/jobs").dark(),
        shot("quick_add_taken", "notes").act(taken),
        shot("typed", "note/nightly-export").act(typed),
        shot("read", "note/retry").dark().act(read),
        shot("properties", "note/retry").act(properties),
        shot("embed", "note/restore"),
        shot("tree_menu", "notes").act(row_menu),
        shot("daily", "daily"),
        shot("tags", "tags"),
        shot("graph", "graph").dark(),
        shot("search_found", "search/retry"),
        shot("top_search", "notes").act(top),
        shot("switcher", "note/nightly-export").act(switcher),
        shot("dialog_move", "note/nightly-export").act(|stage, app| {
            ask(
                stage,
                app,
                Asking::MoveNote {
                    id: "nightly-export".into(),
                },
            )
        }),
        shot("dialog_delete_folder", "folder/jobs")
            .dark()
            .act(|stage, app| ask(stage, app, Asking::DeleteFolder { id: "jobs".into() })),
        shot("settings_daily", "settings/daily"),
        shot("phone", "note/nightly-export").phone(),
        shot("phone_all", "notes").phone(),
        shot("phone_panel", "note/nightly-export").phone().dark().act(sheet),
    ];
    take(NOW, shots);
}
