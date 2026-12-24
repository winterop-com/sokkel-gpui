//! The network watch's pictures, at 2026-11-18 09:00 UTC.

use gpui::Entity;
use network::Network;
use network::model::{ColorBy, GroupBy, Showing};
use sokkel_gpui::set_now;
use tidevann_shared::Demo as _;
use tidevann_shared::shots::{Act, NOW, Shot, Stage, put, saved, shot, take};

/// The watch followed for `seconds` more.
fn later(stage: &mut Stage, app: &Entity<Network>, seconds: i64) {
    stage.update(|window, cx| {
        set_now(Some(NOW + seconds * 1000), cx);
        app.update(cx, |app, cx| app.tick(window, cx));
    });
    saved(stage);
}

fn shots() -> Vec<Shot<Network>> {
    let process: Act<Network> = |stage, app| {
        later(stage, app, 75);
        put(stage, app, |app| app.prefs.color_by = ColorBy::Process);
    };
    // the host the shell's session is with, which stays connected
    let host: Act<Network> = |stage, app| put(stage, app, |app| app.picked = Some("203.0.113.37".into()));
    let globe: Act<Network> = |stage, app| {
        put(stage, app, |app| app.shown_at = Some(NOW - 400_000));
        stage.click("View as a globe");
    };
    let by_process: Act<Network> = |stage, app| {
        put(stage, app, |app| app.prefs.group_by = GroupBy::Process);
    };
    let by_remote: Act<Network> = |stage, app| {
        put(stage, app, |app| {
            app.prefs.group_by = GroupBy::Remote;
            app.prefs.live = false;
        });
    };
    let back: Act<Network> = |stage, app| {
        put(stage, app, |app| {
            app.prefs.span = 900;
            app.shown_at = Some(NOW - 200_000);
        });
    };
    let raised: Act<Network> = |stage, app| later(stage, app, 900);
    let checked: Act<Network> = |stage, app| {
        later(stage, app, 900);
        put(stage, app, |app| {
            let first = app
                .alerts
                .rows()
                .iter()
                .filter(|alert| alert.title.starts_with("First"));
            app.checked = first.map(|alert| alert.id.clone().into()).collect();
        });
    };
    let clear: Act<Network> = |stage, app| {
        put(stage, app, |app| app.showing = Showing::All);
        stage.click("Clear acknowledged");
    };
    let palette: Act<Network> = |stage, app| {
        put(stage, app, |app| app.shown_at = Some(NOW - 60_000));
        stage.activate();
        stage.keys("cmd-k");
        stage.type_text("live");
    };
    vec![
        shot("map", "map"),
        shot("map_process", "map").dark().act(process),
        shot("map_host", "map").act(host),
        shot("map_globe", "map").act(globe),
        shot("map_phone", "map").phone(),
        shot("connections", "connections"),
        shot("connections_by_process", "connections").dark().act(by_process),
        shot("connections_by_remote", "connections").act(by_remote),
        shot("connections_phone", "connections").phone(),
        shot("traffic", "traffic").tall(1480.0),
        shot("traffic_back", "traffic").tall(1240.0).dark().act(back),
        shot("alerts", "alerts").act(raised),
        shot("alerts_checked", "alerts").dark().act(checked),
        shot("alerts_none", "alerts"),
        shot("alerts_clear", "alerts").act(clear),
        shot("nowhere", "harbor"),
        shot("palette", "connections").act(palette),
        shot("settings", "settings"),
        shot("settings_alerts", "settings/alerts"),
        shot("settings_data", "settings/data").dark(),
    ]
}

fn main() {
    take(NOW, shots());
}
