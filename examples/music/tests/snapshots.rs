//! The player's pictures: its pages, the bar grown and over the whole window, the queue beside the
//! page, and what opens over it.

use std::time::Duration;

use gpui::{Context, Entity};
use music::Music;
use music::data::Layout;
use music::look::Look;
use music::player::Start;
use tidevann_shared::shots::{NOW, Stage, put, shot, take};

/// Has the app do something that needs its context, and lets what follows from it settle.
fn have(stage: &mut Stage, app: &Entity<Music>, act: impl FnOnce(&mut Music, &mut Context<Music>)) {
    stage.update(|_, cx| {
        app.update(cx, |app, cx| {
            act(app, cx);
            cx.notify();
        })
    });
    stage.settle();
}

/// A song of an album playing, so many seconds in.
fn plays_at(stage: &mut Stage, app: &Entity<Music>, album: &str, at: usize, seconds: f64) {
    stage.activate();
    have(stage, app, |app, cx| {
        app.play_album(album, Start::InOrder(at), cx);
        app.play(cx, |player, library, now| player.seek(library, seconds, now));
    });
    // long enough for the picture of the sound to rise
    stage.advance(Duration::from_millis(400));
}

fn plays(stage: &mut Stage, app: &Entity<Music>) {
    plays_at(stage, app, "salt-and-cedar", 1, 31.0);
}

fn grown(stage: &mut Stage, app: &Entity<Music>, layout: Layout, look: Look) {
    put(stage, app, |app| {
        let settings = &mut app.library.settings;
        (settings.layout, settings.look, settings.bar_size) = (layout, look, Some(300.0));
    });
    plays(stage, app);
}

fn main() {
    let shots = vec![
        shot("albums", ""),
        shot("album", "albums/salt-and-cedar").act(plays),
        shot("artists", "artists"),
        shot("artist", "artists/eelgrass").dark(),
        shot("tracks", "tracks"),
        shot("favorites", "favorites").tall(1400.0),
        shot("downloads", "downloads").act(|stage, app| {
            have(stage, app, |app, cx| {
                app.library.download("open-water", sokkel_gpui::now(cx));
                app.download_on(cx);
            });
            stage.advance(Duration::from_millis(2000));
        }),
        shot("radio", "radio").tall(1000.0).dark().act(|stage, app| {
            have(stage, app, |app, cx| {
                app.start_radio(music::catalog::StationKind::Artist, "grace", cx);
            });
            put(stage, app, |app| app.library.settings.queue_open = true);
        }),
        shot("playlist", "playlists/morning-run").act(|stage, app| {
            plays(stage, app);
            put(stage, app, |app| app.library.settings.queue_open = true);
        }),
        shot("playlist_dropped_on", "playlists/morning-run").act(|stage, _| {
            let list = stage.find("Long drive").center();
            let row = stage.find("Move Breakwater and Cove").center();
            stage.drag_and_hold(row, list);
        }),
        shot("results", "search/harbor").tall(1100.0),
        shot("search", "albums").dark().act(|stage, _| {
            stage.activate();
            stage.click("Search");
            stage.type_text("grace");
            stage.advance(Duration::from_millis(400));
        }),
        shot("song_menu", "albums/open-water").act(|stage, _| {
            stage.activate();
            let more = stage.names().into_iter().find(|(name, _)| name.starts_with("More for"));
            stage.press_at(more.expect("a song").1.center(), 1);
            let names = stage.names();
            let add = names.iter().rfind(|(name, _)| name == "Add to playlist");
            stage.press_at(add.expect("a menu").1.center(), 1);
            stage.advance(Duration::from_millis(400));
        }),
        shot("history", "").act(|stage, app| {
            plays(stage, app);
            put(stage, app, |app| {
                app.library.settings.queue_open = true;
                app.panel_tab = "history".into();
            });
        }),
        shot("bar_rows", "tracks").act(|stage, app| grown(stage, app, Layout::Rows, Look::Spectrum)),
        shot("bar_stage", "tracks")
            .dark()
            .act(|stage, app| grown(stage, app, Layout::Stage, Look::Area)),
        shot("fullscreen", "").act(|stage, app| {
            put(stage, app, |app| app.fullscreen = true);
            grown(stage, app, Layout::Stage, Look::Ring);
        }),
        shot("fullscreen_panel", "").act(|stage, app| {
            put(stage, app, |app| app.fullscreen = true);
            grown(stage, app, Layout::Panel, Look::Mirror);
        }),
        shot("fullscreen_words", "").act(|stage, app| {
            put(stage, app, |app| {
                app.fullscreen = true;
                app.library.settings.lyrics = true;
            });
            plays_at(stage, app, "open-water", 0, 16.0);
        }),
        shot("settings", "settings/visualizer").dark(),
        shot("phone_albums", "").phone().act(plays),
        shot("phone_album", "albums/salt-and-cedar").phone().dark(),
    ];
    take::<Music>(NOW, shots);
}
