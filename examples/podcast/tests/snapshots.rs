//! The app's pictures: its pages, the bar grown and over the whole window, and what opens over the
//! page.

use std::time::Duration;

use gpui::Entity;
use podcast::Podcast;
use podcast::state::Podcasts;
use sokkel_gpui_media::SleepTimer;
use tidevann_shared::shots::{NOW, Stage, put, shot, take};

/// Has the podcasts do something, as a press does.
fn does(stage: &mut Stage, app: &Entity<Podcast>, act: impl FnOnce(&mut Podcasts)) {
    stage.update(|window, cx| app.update(cx, |app, cx| app.act(window, cx, act)));
    stage.settle();
}

/// What the player starts with, playing 12 seconds on from where it was left.
fn plays(stage: &mut Stage, app: &Entity<Podcast>) {
    stage.activate();
    does(stage, app, |podcasts| {
        podcasts.set_playing(true);
        podcasts.seek(60.0);
    });
    // long enough for the picture of the sound to rise
    stage.advance(Duration::from_millis(400));
}

fn main() {
    let shots = vec![
        shot("home", "").tall(1100.0).act(plays),
        shot("new", "inbox").act(|stage, app| {
            does(stage, app, |podcasts| podcasts.check_for_new(true));
            stage.advance(Duration::from_millis(2500));
        }),
        shot("queue", "queue").act(plays),
        shot("queue_dropped_on", "show/low-tide-hours").dark().act(|stage, _| {
            let row = stage.find("The causeway to the island").center();
            let queue = stage.find("Queue").center();
            stage.drag_and_hold(row, queue);
        }),
        shot("discover", "discover").dark(),
        shot("discover_found", "discover/all/harbor").tall(1000.0),
        shot("shows", "shows").act(plays),
        shot("show", "show/low-tide-hours").act(plays),
        shot("episode", "episode/low-tide-hours-3").tall(1100.0).act(plays),
        shot("episode_dark", "episode/tidevann-weekly-2").dark(),
        shot("episode_menu", "starred").act(|stage, _| {
            stage.activate();
            let names = stage.names();
            let more = names.iter().find(|(name, _)| name.starts_with("More: "));
            stage.press_at(more.expect("an episode").1.center(), 1);
            stage.advance(Duration::from_millis(400));
        }),
        shot("downloads", "downloads").act(|stage, app| {
            does(stage, app, |podcasts| podcasts.download("tidevann-weekly-3"));
            stage.advance(Duration::from_millis(1700));
        }),
        shot("stats", "stats"),
        shot("settings", "settings/playback").dark(),
        shot("search", "stats").act(|stage, _| {
            stage.activate();
            stage.click("Search podcasts");
            stage.type_text("tide");
            stage.advance(Duration::from_millis(400));
        }),
        shot("bar_grown", "inbox").act(|stage, app| {
            put(stage, app, |app| app.bar_size = 300.0);
            does(stage, app, |podcasts| podcasts.set_sleep(Some(SleepTimer::Minutes(30))));
            plays(stage, app);
        }),
        shot("fullscreen_transcript", "").act(|stage, app| {
            put(stage, app, |app| app.fullscreen = true);
            plays(stage, app);
            stage.click("Transcript");
            stage.advance(Duration::from_millis(400));
        }),
        shot("phone_home", "").phone().act(plays),
        shot("phone_episode", "episode/low-tide-hours-3")
            .phone()
            .dark()
            .act(plays),
        shot("phone_queue", "queue").phone().act(plays),
    ];
    take::<Podcast>(NOW, shots);
}
