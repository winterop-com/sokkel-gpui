//! The site's pictures.

use std::time::Duration;

use gpui::Entity;
use tidevann_shared::Demo as _;
use tidevann_shared::shots::{NOW, Stage, put, shot, take};
use video::VideoSite;

/// Lets a video play on, and stops it on a picture.
fn play(stage: &mut Stage, seconds: u64) {
    stage.activate();
    stage.advance(Duration::from_secs(seconds));
    stage.keys("k");
    stage.settle();
}

/// Opens the menu of the first card there is.
fn menu(stage: &mut Stage, name: &str) {
    stage.activate();
    stage.click(name);
}

fn search(stage: &mut Stage, app: &Entity<VideoSite>) {
    stage.activate();
    put(stage, app, |app: &mut VideoSite| app.search_for("harbor"));
}

fn main() {
    let shots = vec![
        shot("home", ""),
        shot("home_continue", "").act(|stage, _| {
            stage.activate();
            stage.click("Continue watching");
        }),
        shot("home_menu", "")
            .dark()
            .act(|stage, _| menu(stage, "More actions: Reading a tide table in one day")),
        shot("watch", "watch/first-light")
            .tall(1200.0)
            .act(|stage, _| play(stage, 6)),
        shot("watch_stats", "watch/night-train").dark().act(|stage, _| {
            stage.activate();
            stage.keys("i");
            play(stage, 5);
        }),
        shot("watch_theater", "watch/aurora-fjord").act(|stage, _| {
            stage.activate();
            stage.keys("t");
            play(stage, 7);
        }),
        shot("watch_next", "watch/night-train/list/later").act(|stage, _| {
            stage.activate();
            stage.keys("9");
            stage.advance(Duration::from_secs(8));
        }),
        shot("save", "watch/glacier").act(|stage, app| {
            play(stage, 4);
            put(stage, app, |app: &mut VideoSite| {
                app.saving = app.playing.as_ref().map(|playing| playing.video)
            });
        }),
        shot("channel", "channel/harbor"),
        shot("channel_about", "channel/juniper/about"),
        shot("subscriptions", "subscriptions"),
        shot("subscriptions_manage", "subscriptions").act(|stage, _| {
            stage.activate();
            stage.click("Manage");
        }),
        shot("library", "library").tall(1400.0),
        shot("history", "history"),
        shot("playlist", "playlist/coast-mornings"),
        shot("playlists", "playlists"),
        shot("downloads", "downloads").act(|stage, app| {
            for id in ["aurora-fjord", "night-train", "glacier"] {
                put(stage, app, |app: &mut VideoSite| app.go(&format!("watch/{id}")));
                stage.click("Download");
                stage.advance(Duration::from_secs(8));
            }
            put(stage, app, |app: &mut VideoSite| app.go("downloads"));
        }),
        shot("search", "").act(search),
        shot("settings", "settings"),
        shot("settings_captions", "settings/captions").dark(),
        shot("phone_home", "").phone(),
        shot("phone_watch", "watch/first-light")
            .phone()
            .act(|stage, _| play(stage, 6)),
    ];
    take::<VideoSite>(NOW, shots);
}
