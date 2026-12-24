//! The dashboards' pictures, at 2026-11-18 09:00 UTC.

use std::rc::Rc;

use dashboard::Dashboards;
use gpui::{Entity, point, px};
use sokkel_gpui::Moved;
use tidevann_shared::shots::{Act, NOW, Shot, Stage, put, shot, take};

/// Ten minutes later, when some sites are in trouble and most runs have failed.
fn later(stage: &mut Stage, app: &Entity<Dashboards>) {
    put(stage, app, |app| {
        let live = Rc::make_mut(&mut app.live);
        for tick in 1..=200 {
            live.tick(NOW + tick * 3000);
        }
    });
}

fn shots() -> Vec<Shot<Dashboards>> {
    let site: Act<Dashboards> = |stage, app| {
        later(stage, app);
        // Dublin, which is slow by then
        stage.press_at(point(px(549.0), px(451.0)), 1);
    };
    let edit: Act<Dashboards> = |stage, _| stage.click("Edit");
    let configure: Act<Dashboards> = |stage, _| {
        stage.click("Edit");
        stage.click("Configure Runs and failures");
    };
    let note: Act<Dashboards> = |stage, _| {
        stage.click("Edit");
        stage.click("Configure Read me");
    };
    let leave: Act<Dashboards> = |stage, _| {
        stage.click("Edit");
        stage.click("Remove Runs");
        stage.click("Cancel");
    };
    let clash: Act<Dashboards> = |stage, _| {
        stage.activate();
        stage.click("New dashboard");
        stage.type_text("team");
    };
    let delete: Act<Dashboards> = |stage, _| {
        stage.click("More");
        stage.click("Delete");
    };
    let palette: Act<Dashboards> = |stage, _| {
        stage.activate();
        stage.keys("cmd-k");
    };
    let empty: Act<Dashboards> = |stage, _| {
        stage.activate();
        stage.click("New dashboard");
        stage.type_text("Night shift");
        stage.keys("enter");
    };
    let reordered: Act<Dashboards> = |stage, app| {
        put(stage, app, |app| {
            app.reorder(&Moved {
                id: "team".into(),
                from: 2,
                to: 0,
            });
        });
    };
    let paused: Act<Dashboards> = |stage, app| {
        put(stage, app, |app| {
            app.prefs.live = false;
            app.prefs.twelve_hour = true;
        });
    };
    vec![
        shot("overview", "d/overview"),
        shot("overview_whole", "d/overview").tall(1560.0).dark(),
        shot("overview_phone", "d/overview").phone(),
        shot("overview_paused", "d/overview").tall(1560.0).act(paused),
        shot("operations", "d/operations").tall(1500.0),
        shot("operations_later", "d/operations").tall(1500.0).dark().act(later),
        shot("site", "d/operations").act(site),
        shot("team", "d/team").tall(1240.0),
        shot("edit", "d/overview").act(edit),
        shot("edit_phone", "d/team").phone().act(edit),
        shot("configure", "d/overview").act(configure),
        shot("configure_note", "d/overview").dark().act(note),
        shot("leave", "d/overview").act(leave),
        shot("list", "dashboards").act(reordered),
        shot("name_in_use", "dashboards").act(clash),
        shot("delete", "d/operations").act(delete),
        shot("empty", "d/overview").act(empty),
        shot("nowhere", "d/harbor"),
        shot("palette", "d/team").act(palette),
        shot("settings", "settings"),
    ]
}

fn main() {
    take(NOW, shots());
}
