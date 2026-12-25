//! What a listener does, pressed, typed and dragged in a window.

use std::time::Duration;

use gpui::{Context, Entity, Modifiers, SharedString, point, px};
use music::Music;
use music::player::Start;
use sokkel_gpui::{now, set_now};
use sokkel_gpui_media::RepeatMode;
use sokkel_gpui_sound::SoundPlayer;
use sokkel_gpui_testkit::run;
use tidevann_shared::Demo as _;
use tidevann_shared::say_silent;
use tidevann_shared::shots::{NOW, Stage, put, stage};

struct Room {
    stage: Stage,
    app: Entity<Music>,
}

impl Room {
    fn at(path: &str) -> Self {
        let (mut stage, app) = stage::<Music>((1280.0, 900.0), false, false, NOW, path);
        stage.activate();
        Self { stage, app }
    }

    /// The same with an album playing from its first song.
    fn playing(path: &str) -> Self {
        let mut room = Self::at(path);
        room.have(|app, cx| app.play_album("salt-and-cedar", Start::InOrder(0), cx));
        room
    }

    fn have(&mut self, act: impl FnOnce(&mut Music, &mut Context<Music>)) {
        let app = self.app.clone();
        self.stage.update(|_, cx| {
            app.update(cx, |app, cx| {
                act(app, cx);
                cx.notify();
            })
        });
        self.stage.settle();
    }

    fn read<R>(&mut self, read: impl FnOnce(&Music) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    fn go(&mut self, path: &str) {
        put(&mut self.stage, &self.app, |app| app.go(path));
    }

    fn page(&mut self) -> String {
        self.read(|app| app.frame.path.join("/"))
    }

    fn song(&mut self) -> String {
        self.read(|app| app.song().expect("a song").title.to_string())
    }

    fn position(&mut self) -> f64 {
        self.read(|app| app.player.position)
    }

    /// Lets time pass, the held clock moving with it.
    fn wait(&mut self, millis: u64) {
        for _ in 0..millis / 100 {
            self.stage.update(|_, cx| set_now(Some(now(cx) + 100), cx));
            self.stage.advance(Duration::from_millis(100));
        }
    }

    /// The last part of this name: what opened last lies over the rest.
    fn click_last(&mut self, name: &str) {
        let names = self.stage.names();
        let at = names.iter().rfind(|(one, _)| one == name);
        let at = at.unwrap_or_else(|| panic!("no {name} among {names:?}")).1.center();
        self.stage.press_at(at, 1);
    }

    fn songs_on(&mut self, playlist: &str) -> Vec<SharedString> {
        self.read(|app| {
            let playlist = app.library.playlist(playlist).expect("a playlist");
            app.library
                .listed(playlist)
                .into_iter()
                .map(|(_, song)| song.title)
                .collect()
        })
    }
}

fn a_row_plays_its_list_and_a_second_press_pauses_it() {
    let mut room = Room::at("albums/salt-and-cedar");
    room.stage.click("Play Turning Marsh");
    assert_eq!(room.song(), "Turning Marsh");
    room.wait(2_000);
    let at = room.position();
    assert!((1.8..2.2).contains(&at), "{at}");
    room.stage.click("Play Turning Marsh");
    room.wait(2_000);
    assert!(!room.read(|app| app.player.playing));
    assert!(room.position() - at < 0.2);
    assert_eq!(room.read(|app| app.player.queue.up_next().len()), 7);
}

fn a_song_ends_in_the_next_and_the_last_one_stops() {
    let mut room = Room::playing("");
    // 41 seconds of Low Lagoon
    room.wait(42_000);
    assert_eq!(room.song(), "Silver High Water");
    room.have(|app, cx| app.play_album("salt-and-cedar", Start::InOrder(9), cx));
    room.wait(70_000);
    assert_eq!(room.song(), "Passage");
    assert_eq!(room.read(|app| (app.player.playing, app.player.position)), (false, 0.0));
}

fn songs_fade_into_each_other_and_run_at_the_speed_set() {
    let mut room = Room::playing("");
    room.have(|app, _| {
        app.library.settings.crossfade = 8.0;
        app.library.settings.rate = 2.0;
    });
    // 33 of its 41 seconds, played twice as fast
    room.wait(16_000);
    assert_eq!(room.song(), "Low Lagoon");
    let (at, length) = room.read(|app| (app.player.position, app.song().expect("a song").duration));
    // the first sixth of a second was made before the speed was set
    assert!((31.7..32.0).contains(&at), "{at} of {length}");
    room.wait(((length - 8.0 - at) / 2.0 * 1000.0) as u64 + 200);
    assert_eq!(room.song(), "Silver High Water");
}

/// How loud a sound was just now: nothing where none was heard.
fn loudest(output: &SoundPlayer) -> f32 {
    let heard = output.heard(Duration::ZERO);
    heard.into_iter().fold(0.0, |most, sample| most.max(sample.abs()))
}

fn what_is_heard_follows_the_player() {
    let mut room = Room::playing("");
    room.wait(4_000);
    let whole = room.read(|app| loudest(&app.output));
    assert!(whole > 0.02, "{whole}");
    room.have(|app, _| app.library.settings.muted = true);
    room.wait(300);
    assert_eq!(room.read(|app| loudest(&app.output)), 0.0);
    room.have(|app, _| app.library.settings.muted = false);
    // the one that comes is put under the one that goes, each heard as it plays
    room.have(|app, _| app.library.settings.crossfade = 8.0);
    room.wait(31_000);
    assert_eq!(room.song(), "Silver High Water");
    let at = room.position();
    assert!((0.5..5.0).contains(&at), "{at}");
    assert!(room.read(|app| loudest(&app.output)) > 0.01);
    room.stage.keys("space");
    let held = room.position();
    room.wait(400);
    assert_eq!(room.read(|app| loudest(&app.output)), 0.0, "a pause is silent");
    assert_eq!(room.position(), held);

    room.stage.heard();
    room.stage.update(|_, cx| say_silent(cx));
    room.stage.settle();
    assert!(room.stage.heard().iter().any(|told| told.contains("No sound output")));
}

fn the_keys_drive_the_player() {
    let mut room = Room::at("");
    room.stage.keys("space");
    assert!(room.read(|app| app.player.playing));
    let first = room.song();
    room.stage.keys("n");
    assert_ne!(room.song(), first);
    room.stage.keys("p");
    assert_eq!(room.song(), first);
    room.stage.keys("right right left");
    assert!((4.9..5.5).contains(&room.position()));
    room.stage.keys("r r");
    assert_eq!(room.read(|app| app.player.queue.repeat()), RepeatMode::One);
    room.stage.keys("m up s q v");
    let settings = room.read(|app| app.library.settings.clone());
    assert!(!settings.muted, "louder is heard again");
    assert!((settings.volume - 0.85).abs() < 1e-9);
    assert!(settings.queue_open && !settings.bar_visualizer);
    assert!(room.read(|app| app.player.queue.shuffle()));
    room.stage.keys("l");
    assert!(room.read(|app| app.fullscreen && app.library.settings.lyrics));
    room.stage.keys("f");
    assert!(!room.read(|app| app.fullscreen));
}

fn a_station_never_runs_out_and_takes_no_way_back() {
    let mut room = Room::at("albums/open-water");
    room.stage.click("More");
    room.stage.click("Start radio");
    let first = room.song();
    assert_eq!(room.read(|app| app.library.stations.len()), 1);
    for _ in 0..5 {
        room.stage.keys("n");
        assert_eq!(room.read(|app| app.player.queue.up_next().len()), 3);
    }
    let now = room.song();
    assert_ne!(now, first);
    room.stage.keys("p s right");
    assert_eq!(room.song(), now);
    assert!(room.position() < 1.0);
    room.go("radio");
    let middle = room.stage.find("Slack Water").center();
    room.stage
        .scroll(middle, point(px(0.0), px(-2_000.0)), Modifiers::default());
    room.stage.click("More actions: Open Water radio");
    room.stage.click("Remove station");
    assert!(room.read(|app| app.library.stations.is_empty()));
}

fn a_playlist_is_made_changed_and_deleted() {
    let mut room = Room::at("albums/salt-and-cedar");
    room.stage.click("Add to playlist");
    room.stage.click("New playlist");
    room.stage.type_text("Harbor walk");
    room.stage.click("Create");
    let page = room.page();
    let made = page.strip_prefix("playlists/").expect("the playlist's page");
    assert!(room.stage.has("Harbor walk"));
    assert_eq!(room.songs_on(made).len(), 10);

    let more = "More for Low Lagoon";
    room.stage.click(more);
    room.stage.click("Remove from this playlist");
    assert_eq!(room.songs_on(made).len(), 9);
    // carried by its grip past the next one
    let first = room.songs_on(made);
    let row = |room: &mut Room, title: &str| room.stage.find(&format!("Play {title}")).center();
    let (from, to) = (row(&mut room, &first[0]), row(&mut room, &first[1]));
    let grip = room.stage.find(&format!("Move {}", first[0])).center();
    room.stage.drag(grip, point(grip.x, grip.y + (to.y - from.y) + px(6.0)));
    let after = room.songs_on(made);
    assert_eq!(after[..2], [first[1].clone(), first[0].clone()]);

    room.stage.click("More");
    room.stage.click("Delete");
    room.click_last("Delete");
    assert_eq!(room.page(), "playlists");
    assert!(room.read(|app| app.library.playlist(made).is_none()));
}

fn a_song_dropped_on_a_playlist_goes_at_its_end() {
    let mut room = Room::at("albums/salt-and-cedar");
    // the rail holds the library's tree until a song is carried
    assert!(!room.stage.has("Deep focus"));
    let row = room.stage.find("Play Passage").center();
    room.stage.drag_and_hold(row, row + point(px(-40.0), px(-40.0)));
    let list = room.stage.find("Deep focus").center();
    room.stage.carry_to(list);
    room.stage.let_go();
    assert_eq!(room.songs_on("deep-focus").last().map(|song| &**song), Some("Passage"));
    assert!(!room.stage.has("Deep focus"), "the tree is back");
}

fn a_download_comes_in_a_song_at_a_time_and_is_let_go() {
    let mut room = Room::at("albums/open-water");
    let done = |app: &Music| {
        let row = app.library.download_of("open-water");
        row.map(|row| (row.done, row.kept()))
    };
    room.stage.click("Download");
    room.wait(1_400);
    assert_eq!(room.read(done), Some((2, false)));
    room.wait(20_000);
    assert!(room.read(done).is_some_and(|(_, kept)| kept));
    room.go("downloads");
    room.stage.click("Remove all");
    room.click_last("Remove all");
    assert!(room.stage.has("Browse the albums"));
}

fn a_song_found_opens_its_album_and_plays_there() {
    for finds in ["search", "palette"] {
        let mut room = Room::at("artists");
        match finds {
            "search" => room.stage.click("Search"),
            _ => room.stage.keys("cmd-k"),
        }
        room.stage.type_text("turning marsh");
        room.wait(500);
        room.stage.keys("enter");
        assert_eq!(room.page(), "albums/salt-and-cedar", "by the {finds}");
        assert_eq!(room.song(), "Turning Marsh");
    }
}

fn back_leads_to_the_page_before_or_to_the_albums() {
    let mut room = Room::at("artists/grace");
    room.click_last("Open Water");
    assert_eq!(room.page(), "albums/open-water");
    room.stage.click("Back");
    assert_eq!(room.page(), "artists/grace");
    room.stage.click("Back");
    assert_eq!(room.page(), "");
}

fn the_queue_is_put_in_order_and_cleared() {
    let mut room = Room::playing("");
    room.stage.keys("q");
    let titles = |app: &Music| -> Vec<SharedString> {
        let next = app.player.queue.up_next();
        next.iter()
            .map(|next| app.library.song(&next.item.song).expect("a song").title)
            .collect()
    };
    let before = room.read(titles);
    let grip = room.stage.find(&format!("Move {}", before[0])).center();
    room.stage.press_at(grip, 1);
    room.stage.keys("down");
    let after = room.read(titles);
    assert_eq!(after[..2], [before[1].clone(), before[0].clone()]);
    room.stage.click("Remove from the queue");
    assert_eq!(room.read(titles).len(), before.len() - 1);
    room.stage.click("Clear");
    assert!(room.read(titles).is_empty());
}

fn the_player_stands_as_it_was_left() {
    let mut room = Room::playing("");
    room.wait(12_000);
    let left = room.read(|app| app.kept());
    let kept = serde_json::from_str(&serde_json::to_string(&left).unwrap()).unwrap();
    assert_eq!(left, kept);
    let mut next = Room::at("");
    let app = next.app.clone();
    next.stage
        .update(|window, cx| app.update(cx, |app, cx| app.restore(kept, window, cx)));
    assert_eq!(next.song(), "Low Lagoon");
    assert!((10.0..12.0).contains(&next.position()), "kept every five seconds");
    assert!(!next.read(|app| app.player.playing));
}

fn a_section_and_the_demo_go_back_to_how_they_came() {
    let mut room = Room::playing("settings/visualizer");
    room.have(|app, _| {
        app.library.settings.delay = 200.0;
        app.library.settings.rate = 1.5;
    });
    room.stage.click("Reset to defaults");
    room.click_last("Reset");
    let read = |app: &Music| (app.library.settings.delay, app.library.settings.rate);
    assert_eq!(room.read(read), (0.0, 1.5));
    room.go("settings/library");
    room.stage.click("Reset");
    room.click_last("Reset");
    assert_eq!(room.read(read), (0.0, 1.0));
    assert!(!room.read(|app| app.player.playing));
    let at = room.position();
    room.wait(3_000);
    assert_eq!(room.position(), at, "nothing plays on");
}

fn main() {
    run(&[
        (
            "a row plays its list and a second press pauses it",
            a_row_plays_its_list_and_a_second_press_pauses_it,
        ),
        (
            "a song ends in the next and the last one stops",
            a_song_ends_in_the_next_and_the_last_one_stops,
        ),
        (
            "songs fade into each other and run at the speed set",
            songs_fade_into_each_other_and_run_at_the_speed_set,
        ),
        ("what is heard follows the player", what_is_heard_follows_the_player),
        ("the keys drive the player", the_keys_drive_the_player),
        (
            "a station never runs out and takes no way back",
            a_station_never_runs_out_and_takes_no_way_back,
        ),
        (
            "a playlist is made, changed and deleted",
            a_playlist_is_made_changed_and_deleted,
        ),
        (
            "a song dropped on a playlist goes at its end",
            a_song_dropped_on_a_playlist_goes_at_its_end,
        ),
        (
            "a download comes in a song at a time and is let go",
            a_download_comes_in_a_song_at_a_time_and_is_let_go,
        ),
        (
            "a song found opens its album and plays there",
            a_song_found_opens_its_album_and_plays_there,
        ),
        (
            "back leads to the page before or to the albums",
            back_leads_to_the_page_before_or_to_the_albums,
        ),
        (
            "the queue is put in order and cleared",
            the_queue_is_put_in_order_and_cleared,
        ),
        ("the player stands as it was left", the_player_stands_as_it_was_left),
        (
            "a section and the demo go back to how they came",
            a_section_and_the_demo_go_back_to_how_they_came,
        ),
    ]);
}
