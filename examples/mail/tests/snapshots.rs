//! The app's pictures, without a window. Look at each before saving it.

use std::time::Duration;

use gpui::{Entity, point, px};
use mail::Mail;
use mail::model::Pane;
use tidevann_shared::shots::{Act, NOW, Stage, put, shot, take};

fn keys(stage: &mut Stage, keys: &'static str) {
    stage.activate();
    stage.keys(keys);
    stage.advance(Duration::from_secs(1));
}

fn below(stage: &mut Stage, app: &Entity<Mail>) {
    put(stage, app, |app| {
        (app.prefs.pane, app.prefs.compact) = (Pane::Below, true)
    });
}

fn main() {
    let selection: Act<Mail> = |stage, app| {
        put(stage, app, |app| {
            app.checked = ["budget", "index", "site"].map(str::to_owned).into();
        })
    };
    let search: Act<Mail> = |stage, _| {
        keys(stage, "/");
        stage.type_text("validate");
    };
    let nothing: Act<Mail> = |stage, _| {
        keys(stage, "/");
        stage.type_text("Brønnøysund");
    };
    let recipients: Act<Mail> = |stage, _| {
        keys(stage, "c");
        stage.type_text("linus@example.org, grace at example, ");
        stage.type_text("ma");
        stage.keys("down");
    };
    let dragged: Act<Mail> = |stage, _| {
        let from = stage.find("Juniper budget for the first quarter").center();
        let to = stage.find("larkspur").center();
        stage.drag_and_hold(from, point(to.x, to.y + px(2.0)));
    };
    let archived: Act<Mail> = |stage, _| keys(stage, "e");
    let pick: Act<Mail> = |stage, _| {
        stage.click("Snooze");
        stage.click("Pick a date and time");
    };
    let file: Act<Mail> = |stage, _| stage.click("Open rejected-rows.csv");
    let shots = vec![
        shot("inbox", "inbox"),
        shot("letter", "inbox/launch"),
        shot("letter_dark", "inbox/launch").dark(),
        shot("photos", "inbox/site"),
        shot("photo_open", "inbox/site").act(|stage, _| stage.click("Open the image full screen: lighthouse.jpg")),
        shot("selection", "inbox/index").dark().act(selection),
        shot("search", "inbox/orders").act(search),
        shot("no_match", "label/juniper").act(nothing),
        shot("dragged", "inbox/launch").act(dragged),
        shot("below", "sent/orders").act(below),
        shot("archived", "inbox/review").act(archived),
        shot("drafts", "drafts").dark(),
        shot("reply", "inbox/budget").act(|stage, _| keys(stage, "a")),
        shot("recipients", "inbox").dark().act(recipients),
        shot("snooze", "inbox/index").act(|stage, _| stage.click("Snooze")),
        shot("snooze_pick", "inbox/index").act(pick),
        shot("file", "inbox/export-failed").act(file),
        shot("settings", "settings/writing"),
        shot("phone_inbox", "inbox").phone(),
        shot("phone_letter", "inbox/export-failed").phone().dark(),
        shot("phone_compose", "inbox")
            .phone()
            .act(|stage, _| stage.click("New message")),
    ];
    take::<Mail>(NOW, shots);
}
