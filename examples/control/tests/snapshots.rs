//! The control site's pictures, at 2026-11-18 09:00 UTC and some minutes on.

use control::Control;
use control::site::Site;
use gpui::{Context, Entity};
use sokkel_gpui::set_now;
use tidevann_shared::Demo as _;
use tidevann_shared::shots::{Act, NOW, Shot, Stage, put, saved, shot, take};

/// The site watched from the start to `seconds` after it.
fn later(stage: &mut Stage, app: &Entity<Control>, seconds: i64) {
    for second in (10..=seconds).step_by(10) {
        stage.update(|window, cx| {
            set_now(Some(NOW + second * 1000), cx);
            app.update(cx, |app, cx| app.tick(window, cx));
        });
    }
    saved(stage);
}

fn site(stage: &mut Stage, app: &Entity<Control>, change: impl FnOnce(&mut Site, &mut Context<Site>)) {
    stage.update(|_, cx| {
        let site = app.read(cx).site.clone();
        site.update(cx, change);
    });
    saved(stage);
}

fn pick(stage: &mut Stage, app: &Entity<Control>, key: &'static str) {
    site(stage, app, |site, cx| site.select(Some(key.into()), cx));
}

fn shots() -> Vec<Shot<Control>> {
    let track: Act<Control> = |stage, app| pick(stage, app, "satellites:25544");
    let incidents: Act<Control> = |stage, app| {
        pick(stage, app, "warnings:sim.2.83101");
        put(stage, app, |app| app.tab = "incidents".into());
    };
    let incident: Act<Control> = |stage, app| {
        let first = |site: &mut Site, cx: &mut Context<Site>| {
            let first = site.picture().incidents[0].key.clone();
            site.select(Some(first), cx);
        };
        site(stage, app, first);
    };
    let alerts: Act<Control> = |stage, app| {
        later(stage, app, 1320);
        put(stage, app, |app| app.tab = "alerts".into());
    };
    let layers: Act<Control> = |stage, app| {
        put(stage, app, |app| {
            app.tab = "layers".into();
            app.hidden.extend(["quakes", "warnings"]);
        });
    };
    let back: Act<Control> = |stage, app| {
        later(stage, app, 900);
        site(stage, app, |site, cx| site.play(Some(NOW + 300_000), cx));
        put(stage, app, |app| app.tab = "roster".into());
    };
    let coast: Act<Control> = |stage, app| later(stage, app, 40);
    let flat: Act<Control> = |stage, app| {
        later(stage, app, 780);
        site(stage, app, |site, cx| {
            site.set(|options| (options.globe, options.cycle) = (false, false), cx);
            site.select(Some("server:".into()), cx);
        });
    };
    let off: Act<Control> = |stage, app| {
        later(stage, app, 900);
        site(stage, app, |site, cx| {
            site.choose("station", |choice| choice.on = false, cx)
        });
        put(stage, app, |app| app.frame.rail_collapsed = true);
        stage.click("Hide the panel");
    };
    let history: Act<Control> = |stage, app| {
        later(stage, app, 2700);
        stage.click("History");
    };
    let signed_in: Act<Control> = |stage, app| site(stage, app, |site, cx| site.sign_in(true, cx));
    let palette: Act<Control> = |stage, app| {
        later(stage, app, 780);
        stage.activate();
        stage.keys("cmd-k");
    };
    vec![
        shot("operator", "operator"),
        shot("operator_station", "operator").dark().act(track),
        shot("operator_incident", "operator").act(incident),
        shot("operator_incidents", "operator").act(incidents),
        shot("operator_alerts", "operator").act(alerts),
        shot("operator_layers", "operator").dark().act(layers),
        shot("operator_back", "operator").act(back),
        shot("operator_phone", "operator").phone(),
        shot("wall", "wall").dark(),
        shot("wall_coast", "wall").act(coast),
        shot("wall_flat", "wall").tall(1180.0).dark().act(flat),
        shot("wall_phone", "wall").phone().dark(),
        shot("sources", "sources").act(off),
        shot("sources_checks", "sources/server").act(signed_in),
        shot("sources_history", "sources/server").dark().act(history),
        shot("sources_phone", "sources").phone(),
        shot("palette", "sources").act(palette),
        shot("settings", "settings"),
        shot("settings_server", "settings/server").dark().act(signed_in),
        shot("nowhere", "harbor"),
    ]
}

fn main() {
    take(NOW, shots());
}
