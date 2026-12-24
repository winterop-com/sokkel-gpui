//! The app's pictures, at 2026-11-18 09:00 UTC.

use gpui::Entity;
use status::Board;
use status::live::ScenarioKind;
use tidevann_shared::shots::{Act, NOW, Stage, put, saved, shot, take};

/// Takes readings two seconds apart; the weather starts calm, so only what was asked goes wrong.
fn readings(stage: &mut Stage, app: &Entity<Board>, count: i64) {
    stage.update(|window, cx| {
        app.update(cx, |board, cx| {
            for one in 1..=count {
                board.read(NOW + one * 2000, window, cx);
            }
            cx.notify();
        });
    });
    saved(stage);
}

fn main() {
    let trouble: Act<Board> = |stage, app| {
        put(stage, app, |board| {
            board.live.trigger(ScenarioKind::Spike, Some(6), NOW);
        });
        readings(stage, app, 12);
    };
    let arranged: Act<Board> = |stage, _| stage.click("Edit");
    let site: Act<Board> = |stage, app| {
        put(stage, app, |board| {
            board.live.trigger(ScenarioKind::Region, Some(8), NOW);
        });
        readings(stage, app, 12);
        stage.update(|_, cx| app.update(cx, |board, cx| board.regions.choose(Some("singapore"), cx)));
    };
    let report: Act<Board> = |stage, _| {
        stage.activate();
        stage.click("Report incident");
    };
    let window: Act<Board> = |stage, _| {
        stage.activate();
        stage.click("Schedule maintenance");
        stage.type_text("Moving to larger disks");
    };
    let hand_over: Act<Board> = |stage, _| {
        stage.activate();
        stage.click("Hand over");
    };
    let palette: Act<Board> = |stage, _| {
        stage.activate();
        stage.keys("cmd-k");
        stage.type_text("sto");
    };
    let settings: Act<Board> = |stage, app| {
        put(stage, app, |board| board.frame.settings = Some("simulation".into()));
    };
    let refused: Act<Board> = |stage, _| {
        stage.activate();
        stage.click("Subscribe");
        stage.click("Some services");
        stage.click("Subscribe");
        // the way down from the top bar is named alike
        let button = stage.names().iter().rfind(|(name, _)| name == "Subscribe").unwrap().1;
        stage.press_at(button.center(), 1);
    };
    take::<Board>(
        NOW,
        vec![
            shot("overview", "").tall(1500.0),
            shot("overview_trouble", "").dark().act(trouble),
            shot("overview_phone", "").phone(),
            shot("overview_arranged", "").act(arranged),
            shot("services", "services").act(trouble),
            shot("service", "services/storage").tall(1500.0),
            shot("service_day", "services/worker/2026-11-01").tall(1500.0).dark(),
            shot("incidents", "incidents"),
            shot("incidents_phone", "incidents").phone(),
            shot("incident", "incidents/incident-41"),
            shot("on_call", "on-call"),
            shot("regions", "regions").act(site),
            shot("report", "services/storage").act(report),
            shot("maintenance", "services/storage").act(window),
            shot("hand_over", "on-call").act(hand_over),
            shot("palette", "").act(palette),
            shot("settings", "").act(settings),
            shot("public", "public").tall(2400.0),
            shot("public_refused", "public").act(refused),
            shot("public_phone", "public").phone().dark(),
        ],
    );
}
