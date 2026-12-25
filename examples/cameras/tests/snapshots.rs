//! The watch's pictures, seconds after someone walked in at the harbor gate.

use cameras::Cameras;
use gpui::{Entity, point, px};
use tidevann_shared::shots::{NOW, Stage, put, shot, take};

const WATCHED: i64 = NOW + 4_590_000;

/// Closes the tour, which a first visit opens.
fn begin(stage: &mut Stage, app: &Entity<Cameras>) {
    stage.activate();
    put(stage, app, Cameras::end_tour);
}

/// Presses a part's last namesake: the panel's and not the rail's.
fn press_last(stage: &mut Stage, name: &str) {
    let at = stage.names().into_iter().rfind(|(one, _)| one == name);
    stage.press_at(at.expect("a part of this name").1.center(), 1);
}

fn main() {
    let shots = vec![
        shot("wall", "").act(begin),
        shot("wall_place", "").dark().act(|stage, app| {
            begin(stage, app);
            stage.click("Harbor");
        }),
        shot("tour", "").act(|stage, _| {
            stage.activate();
            stage.click("Next");
        }),
        shot("tour_last", "").act(|stage, _| {
            stage.activate();
            for _ in 0..3 {
                stage.click("Next");
            }
        }),
        shot("camera", "cameras/harbor-quay").act(begin),
        shot("camera_following", "cameras/harbor-gate").act(|stage, app| {
            begin(stage, app);
            put(stage, app, |app| {
                app.on_camera.followed = Some(("harbor-gate", "p3-306".into()));
            });
        }),
        shot("camera_zone", "cameras/harbor-gate").act(|stage, app| {
            begin(stage, app);
            press_last(stage, "Zones");
            press_last(stage, "Gate");
            stage.move_to(point(px(1100.0), px(500.0)));
        }),
        shot("camera_drawing", "cameras/harbor-gate").act(|stage, app| {
            begin(stage, app);
            press_last(stage, "Zones");
            stage.click("Draw a zone");
            stage.press_at(point(px(560.0), px(240.0)), 1);
            stage.press_at(point(px(760.0), px(260.0)), 1);
            stage.move_to(point(px(720.0), px(360.0)));
        }),
        shot("camera_asleep", "cameras/juniper-yard").act(begin),
        shot("review", "alerts").tall(1200.0).act(|stage, app| {
            begin(stage, app);
            // the second newest: the newest is of this minute, which is not whole yet
            let names = stage.names().into_iter().filter(|(name, _)| name == "Person in Gate");
            let second = names.map(|(_, at)| at.center()).nth(1).expect("an alert");
            stage.press_at(second, 1);
        }),
        shot("sightings", "sightings").act(begin),
        shot("sightings_picked", "sightings").dark().act(|stage, app| {
            begin(stage, app);
            stage.click("Go to person at 10:15:27");
            stage.click("Tags");
            stage.type_text("known");
            stage.keys("enter");
        }),
        shot("alerts", "alerts").act(|stage, app| {
            begin(stage, app);
            put(stage, app, |app| {
                let second = app.watch.newest()[1].id.clone();
                app.watch.take(&second);
            });
            stage.click("All");
        }),
        shot("palette", "alerts").dark().act(|stage, app| {
            begin(stage, app);
            stage.keys("cmd-k");
            stage.type_text("harbor");
        }),
        shot("zones", "zones").act(begin),
        shot("settings", "settings/finder").act(begin),
        shot("inbox", "").act(|stage, app| {
            begin(stage, app);
            put(stage, app, |app| app.inbox = true);
        }),
        shot("phone_wall", "").phone().act(begin),
        shot("phone_camera", "cameras/harbor-quay").phone().act(begin),
        shot("phone_alerts", "alerts").phone().act(begin),
    ];
    take::<Cameras>(WATCHED, shots);
}
