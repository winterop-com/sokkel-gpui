//! The app's pictures, at 2026-11-18 09:00 UTC.

use gpui::{point, px};
use tasks::Tasks;
use tasks::data::{Order, View};
use tidevann_shared::shots::{Act, NOW, put, saved, shot, take};

fn main() {
    let board: Act<Tasks> = |stage, app| {
        put(stage, app, |app| app.prefs.view = View::Board);
        let from = stage.find("Move Review the failed sync-inventory runs").center();
        let to = stage.find("Set up alerts for failed uploads").center();
        stage.drag(from, to);
        saved(stage);
    };
    let carried: Act<Tasks> = |stage, _| {
        let from = stage.find("Move Archive the cancelled runs from last month").center();
        let to = stage.find("Move Review the failed sync-inventory runs").center();
        stage.drag_and_hold(from, point(to.x, to.y - px(8.0)));
    };
    let card: Act<Tasks> = |stage, app| {
        put(stage, app, |app| app.prefs.view = View::Board);
        let from = stage.find("Move notify to the new scheduler").center();
        let to = stage.find("Speed up rebuild-index on the worker").center();
        stage.drag_and_hold(from, point(to.x, to.y - px(30.0)));
    };
    let typed: Act<Tasks> = |stage, _| {
        stage.activate();
        stage.keys("cmd-k enter");
        stage.type_text("Rotate the harbor keys");
    };
    let added: Act<Tasks> = |stage, _| {
        stage.activate();
        stage.click("Add a task");
        stage.type_text("Rotate the harbor keys");
        stage.keys("enter");
    };
    let done: Act<Tasks> = |stage, app| {
        put(stage, app, |app| {
            app.prefs.show_done = true;
            app.prefs.order = Order::Due;
        });
    };
    let emptied: Act<Tasks> = |stage, _| {
        for title in [
            "Rerun nightly-export for last week",
            "Review the failed sync-inventory runs",
            "Add a validate step to import-orders",
            "Draft the wording of send-digest",
        ] {
            stage.click(&format!("Mark {title} done"));
        }
        saved(stage);
    };
    let refused: Act<Tasks> = |stage, _| {
        stage.activate();
        stage.click("Speed up rebuild-index on the worker Title");
        stage.keys("enter cmd-a backspace enter");
    };
    let day: Act<Tasks> = |stage, app| {
        put(stage, app, |app| app.prefs.sunday_first = true);
        stage.activate();
        stage.click("Move notify to the new scheduler Due");
        stage.keys("enter down");
    };
    take::<Tasks>(
        NOW,
        vec![
            shot("inbox", ""),
            shot("inbox_dark", "").dark(),
            shot("inbox_phone", "").phone(),
            shot("project_by_due", "larkspur").act(done),
            shot("today_empty", "today").act(emptied),
            shot("typed", "").act(typed),
            shot("added", "upcoming").act(added),
            shot("moving", "").act(carried),
            shot("title_refused", "").act(refused),
            shot("due_calendar", "").act(day),
            shot("board", "").act(board),
            shot("board_dark", "").dark().act(card),
            shot("board_phone", "").phone().act(|stage, app| {
                put(stage, app, |app| app.prefs.view = View::Board);
                stage.click("More actions");
            }),
            shot("settings", "settings").act(|stage, _| stage.click("Open on")),
            shot("settings_phone", "settings").phone(),
            shot("reset", "settings/demo").act(|stage, _| stage.click("Reset")),
            shot("palette", "").act(|stage, _| {
                stage.activate();
                stage.keys("cmd-k");
            }),
            shot("missing", "nowhere"),
        ],
    );
}
