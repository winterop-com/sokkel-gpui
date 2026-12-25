//! The app's pictures, at 2026-11-18 09:00 UTC.

use departures::Departures;
use tidevann_shared::shots::{Act, NOW, put, shot, take};

fn main() {
    let open: Act<Departures> = |stage, _| stage.click("Juniper – Airport");
    let planned: Act<Departures> = |stage, _| stage.click("Planned");
    let none: Act<Departures> = |stage, _| {
        stage.activate();
        stage.click("Station or line");
        stage.type_text("market");
    };
    let plain: Act<Departures> = |stage, app| {
        put(stage, app, |app| {
            app.settings.via = false;
            app.settings.two_languages = false;
            app.settings.rows = 8;
        });
    };
    let palette: Act<Departures> = |stage, _| {
        stage.activate();
        stage.keys("cmd-k");
    };
    let settings: Act<Departures> = |stage, app| {
        put(stage, app, |app| app.frame.settings = Some("boards".into()));
    };
    take::<Departures>(
        NOW,
        vec![
            shot("board", ""),
            shot("board_dark", "stations/juniper").dark(),
            shot("board_plain", "stations/old-town").act(plain),
            shot("board_phone", "").phone(),
            shot("traffic", "traffic").act(open),
            shot("traffic_planned", "traffic").act(planned),
            shot("traffic_none", "traffic").act(none),
            shot("traffic_phone", "traffic").phone(),
            shot("lines", "lines"),
            shot("lines_phone", "lines").phone(),
            shot("wall", "stations/harbor/wall"),
            shot("wall_dark", "stations/larkspur/wall").tall(1080.0).dark(),
            shot("wall_phone", "stations/harbor/wall").phone(),
            shot("palette", "").act(palette),
            shot("settings", "").act(settings),
            shot("missing", "platforms"),
        ],
    );
}
