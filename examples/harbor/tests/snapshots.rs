//! The harbor watch's pictures. The feed's own evening starts at 2026-11-20 17:00 UTC.

use std::time::Duration;

use gpui::{App, Entity};
use harbor::Harbor;
use sokkel_gpui::{Appearance, Scheme, TaskState, TrackAffiliation, appearance, set_appearance};
use tidevann_shared::shots::{Act, NOW, Shot, Stage, put, saved, shot, take};

const CARGO: &str = "257300512";

fn change(
    stage: &mut Stage,
    app: &Entity<Harbor>,
    act: impl FnOnce(&mut Harbor, &mut gpui::Window, &mut gpui::Context<Harbor>),
) {
    stage.update(|window, cx| app.update(cx, |app, cx| act(app, window, cx)));
    saved(stage);
}

fn night(cx: &mut App) {
    let look = appearance(cx).clone();
    set_appearance(
        Appearance {
            theme: "darkroom".into(),
            scheme: Scheme::Dark,
            ..look
        },
        cx,
    );
}

/// The app put to its night look, and to what the page needs.
fn at_night(stage: &mut Stage, app: &Entity<Harbor>) {
    stage.update(|_, cx| night(cx));
    put(stage, app, |app| app.pick(Some("257100070".into())));
}

fn shots() -> Vec<Shot<Harbor>> {
    let picked: Act<Harbor> = |stage, app| put(stage, app, |app| app.pick(Some(CARGO.into())));
    let following: Act<Harbor> = |stage, app| {
        put(stage, app, |app| app.pick(Some("4b8e12".into())));
        stage.click("Follow");
        stage.advance(Duration::from_secs(2));
    };
    let back: Act<Harbor> = |stage, app| {
        put(stage, app, |app| {
            app.pick(Some(CARGO.into()));
            app.show(Some(app.now() - 5_400_000));
        });
    };
    let grid: Act<Harbor> = |stage, app| {
        change(stage, app, |app, _, cx| {
            app.set(
                |settings| {
                    settings.unit = sokkel_gpui_maps::DistanceUnit::Km;
                    settings.coordinates = harbor::data::Coordinates::Mgrs;
                    settings.paused = true;
                },
                cx,
            );
            app.pick(Some("47a1c3".into()));
        });
        stage.click("Go to coordinates");
    };
    let hostile: Act<Harbor> = |stage, app| {
        change(stage, app, |app, window, cx| {
            app.judge(&"4b8e12".into(), TrackAffiliation::Hostile, window, cx);
        });
    };
    let every_task: Act<Harbor> = |stage, app| put(stage, app, |app| app.desk.tasks = harbor::TasksShown::All);
    let new_task: Act<Harbor> = |stage, _| stage.click("New");
    let edited: Act<Harbor> = |stage, app| {
        change(stage, app, |app, window, cx| {
            let zone = app.zones.rows()[1].clone();
            app.asked = Some(harbor::Asked::zone(&zone, window, cx));
        });
    };
    let in_zone: Act<Harbor> = |stage, app| put(stage, app, |app| app.pick(Some("patrol-box".into())));
    let done: Act<Harbor> = |stage, app| {
        change(stage, app, |app, window, cx| {
            app.judge(&"257300512".into(), TrackAffiliation::Pending, window, cx);
            app.move_task("task-42", TaskState::Executing, cx);
            app.show_zone("boarding", true, cx);
        });
    };
    let palette: Act<Harbor> = |stage, app| {
        put(stage, app, |app| app.show(Some(app.now() - 60_000)));
        stage.activate();
        stage.keys("cmd-k");
    };
    vec![
        shot("watch", "watch"),
        shot("watch_picked", "watch").dark().act(picked),
        shot("watch_night", "watch").act(at_night),
        shot("watch_following", "watch").act(following),
        shot("watch_back", "watch").act(back),
        shot("watch_grid", "watch").act(grid),
        shot("watch_hostile", "watch").act(hostile),
        shot("watch_phone", "watch").phone(),
        shot("tasks", "tasks"),
        shot("tasks_all", "tasks").dark().act(every_task),
        shot("tasks_new", "tasks").act(new_task),
        shot("zones", "zones").act(in_zone),
        shot("zones_edit", "zones").act(edited),
        shot("log", "log").act(done),
        shot("log_phone", "log").phone(),
        shot("palette", "watch").act(palette),
        shot("settings", "settings"),
        shot("settings_feed", "settings/feed"),
        shot("settings_look", "settings/appearance").dark(),
    ]
}

fn main() {
    take(NOW, shots());
}
