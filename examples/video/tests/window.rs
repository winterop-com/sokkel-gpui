//! What a viewer does on the site, pressed and typed in a window.

use std::time::Duration;

use gpui::Entity;
use sokkel_gpui_testkit::run;
use tidevann_shared::Demo as _;
use tidevann_shared::shots::{NOW, Stage, put, stage};
use video::VideoSite;

struct Room {
    stage: Stage,
    app: Entity<VideoSite>,
}

impl Room {
    fn at(path: &str) -> Self {
        let (mut stage, app) = stage::<VideoSite>((1280.0, 1200.0), false, false, NOW, path);
        stage.activate();
        Self { stage, app }
    }

    fn go(&mut self, path: &str) {
        put(&mut self.stage, &self.app, |app| app.go(path));
    }

    fn read<R>(&mut self, read: impl FnOnce(&VideoSite) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    fn page(&mut self) -> String {
        self.read(|app| app.frame.path.join("/"))
    }

    fn wait(&mut self, millis: u64) {
        self.stage.advance(Duration::from_millis(millis));
    }

    /// Where the video is and whether it plays.
    fn playing(&mut self) -> (f64, bool) {
        self.read(|app| {
            let playing = app.playing.as_ref().expect("a video");
            (playing.position, playing.on)
        })
    }

    fn has(&mut self, name: &str) -> bool {
        self.stage.has(name)
    }

    /// The last part of this name: what opened last lies over the rest.
    fn click_last(&mut self, name: &str) {
        let at = self.stage.names().into_iter().rfind(|(one, _)| one == name);
        let at = at.expect("a part of this name").1.center();
        self.stage.press_at(at, 1);
    }
}

fn near(ours: f64, meant: f64) {
    assert!((ours - meant).abs() < 0.1, "{ours} is not near {meant}");
}

fn a_video_plays_by_the_clock_and_its_keys() {
    let mut room = Room::at("watch/night-train");
    assert_eq!(room.playing(), (0.0, true));
    room.wait(2_000);
    near(room.playing().0, 2.0);
    room.stage.keys("k");
    let (stopped, on) = room.playing();
    assert!(!on);
    room.wait(1_000);
    assert_eq!(room.playing().0, stopped);
    room.stage.keys("l");
    near(room.playing().0, stopped + 10.0);
    room.stage.keys("left");
    near(room.playing().0, stopped + 5.0);
    room.stage.keys("5");
    let half = room.read(|app| app.playing.as_ref().map(|playing| playing.video.duration / 2.0));
    near(room.playing().0, half.expect("a video"));
    room.stage.keys("m");
    room.stage.keys("c");
    room.stage.keys("t");
    room.stage.keys("i");
    let turned = room.read(|app| {
        let prefs = &app.prefs;
        (app.muted, prefs.captions.on, prefs.theater, prefs.stats)
    });
    assert_eq!(turned, (true, false, true, true));
}

fn speed_moves_the_playhead_faster_and_is_kept() {
    let mut room = Room::at("watch/night-train");
    put(&mut room.stage, &room.app.clone(), |app| app.prefs.rate = 2.0);
    room.go("watch/salt-flats");
    room.wait(2_000);
    near(room.playing().0, 4.0);
}

fn a_video_picks_up_where_it_was_left() {
    let mut room = Room::at("watch/first-light");
    near(room.playing().0, 17.0);
    room.wait(6_000);
    room.stage.keys("k");
    let left = room.playing().0;
    room.go("watch/first-light/at/30");
    near(room.playing().0, 30.0);
    room.stage.keys("k");
    room.go("watch/tide-table");
    // seen to its end, so from its start
    assert_eq!(room.playing().0, 0.0);
    near(left, 23.0);
}

fn the_next_video_plays_after_a_countdown() {
    let mut room = Room::at("watch/night-train/list/later");
    room.stage.keys("9");
    let rest = room.read(|app| app.playing.as_ref().map(|playing| playing.video.duration / 10.0));
    room.wait((rest.expect("a video") * 1000.0) as u64 + 200);
    assert!(room.read(|app| app.playing.as_ref().is_some_and(|playing| playing.ended)));
    assert!(room.read(|app| app.keeps.history.get("night-train").is_some_and(|row| row.finished)));
    room.wait(9_000);
    assert_eq!(room.page(), "watch/spring-tide/list/later");
}

fn staying_keeps_the_ended_video() {
    let mut room = Room::at("watch/night-train");
    room.stage.keys("9");
    room.wait(8_000);
    room.stage.click("Stay here");
    room.wait(10_000);
    assert_eq!(room.page(), "watch/night-train");
    room.stage.keys("k");
    let (position, on) = room.playing();
    assert!(on && position < 1.0);
}

fn a_paused_history_remembers_nothing() {
    let mut room = Room::at("history");
    room.stage.click("Keep history");
    room.go("watch/glacier");
    room.wait(6_000);
    assert!(room.read(|app| app.keeps.history.get("glacier").is_none()));
}

fn the_history_is_cleared_once_asked() {
    let mut room = Room::at("history/clear");
    assert_eq!(room.page(), "history");
    room.stage.click("Clear history");
    assert!(room.read(|app| app.keeps.history.rows().is_empty()));
    assert!(!room.has("First light over the northern coast"));
}

fn a_download_arrives_and_goes() {
    let mut room = Room::at("watch/glacier");
    room.stage.click("Download");
    room.wait(1_000);
    let share = room.read(|app| app.fetching.get("glacier").map(|fetch| fetch.share));
    assert!(share.is_some_and(|share| (0.4..0.6).contains(&share)));
    room.wait(1_500);
    let bytes = room.read(|app| app.keeps.downloads.get("glacier").map(|row| row.bytes));
    let clip = room.read(|app| app.playing.as_ref().map(|playing| playing.video.duration));
    assert_eq!(bytes, clip.map(|seconds| (850_000.0 * seconds / 8.0) as u64));
    room.go("downloads");
    room.stage.click("Actions");
    room.stage.click("Remove the download");
    assert!(room.read(|app| app.keeps.downloads.rows().is_empty()));
}

fn a_comment_is_said_answered_and_deleted() {
    let mut room = Room::at("watch/first-light");
    let count = |room: &mut Room| {
        room.read(|app| {
            let here = app.keeps.comments.rows().iter();
            here.filter(|row| row.video == "first-light" && !row.reported).count()
        })
    };
    let before = count(&mut room);
    let app = room.app.clone();
    put(&mut room.stage, &app, |app| {
        let video = app.playing.as_ref().expect("a video").video;
        app.keeps.say(video, None, " Lovely. ", NOW);
        let said = app.keeps.comments.rows()[0].id.clone();
        app.keeps.say(video, Some(&said), "Is it not?", NOW + 1);
        app.keeps.like_comment(&said);
        app.keeps.dislike_comment(&said);
    });
    assert_eq!(count(&mut room), before + 2);
    let said = room.read(|app| app.keeps.comments.rows()[1].clone());
    assert_eq!(
        (said.text.as_str(), said.likes, said.liked, said.disliked),
        ("Lovely.", 0, false, true)
    );
    put(&mut room.stage, &app, |app| app.keeps.unsay(&said.id));
    assert_eq!(count(&mut room), before);
}

fn a_search_is_asked_from_the_top_bar() {
    let mut room = Room::at("");
    room.stage.click("Search");
    room.stage.type_text("harbor light/fog");
    room.stage.keys("enter");
    assert_eq!(room.read(|app| app.asked().to_owned()), "harbor light/fog");
    assert!(!room.has("How a harbor wakes up"));
    room.go("search/harbor");
    assert_eq!(room.read(|app| app.asked().to_owned()), "harbor");
    assert!(room.has("How a harbor wakes up"));
}

fn a_playlist_is_made_and_deleted() {
    let mut room = Room::at("playlists");
    room.stage.click("New playlist");
    room.stage.type_text("Rainy days");
    room.stage.keys("enter");
    assert_eq!(room.read(|app| app.keeps.own_lists().count()), 3);
    let made = room.read(|app| app.keeps.playlists.rows()[0].id.clone());
    room.go(&format!("playlist/{made}"));
    assert!(room.has("Find videos"));
    room.stage.click("Delete");
    room.click_last("Delete playlist");
    assert_eq!(room.page(), "playlists");
    assert_eq!(room.read(|app| app.keeps.own_lists().count()), 2);
}

fn a_playlist_is_put_in_order_from_a_menu() {
    let mut room = Room::at("later");
    room.stage
        .click("More actions: Crossing the high desert by night train");
    room.stage.click("Move down");
    let first = room.read(|app| app.keeps.later().map(|list| list.videos[0].clone()));
    assert_eq!(first.as_deref(), Some("spring-tide"));
}

fn what_is_kept_comes_back() {
    let mut room = Room::at("watch/glacier");
    room.wait(5_000);
    let app = room.app.clone();
    put(&mut room.stage, &app, |app| app.prefs.captions.on = false);
    let kept = room.read(|app| app.kept());
    let written = serde_json::to_string(&kept).expect("JSON");
    let read = serde_json::from_str(&written).expect("what was kept");
    let mut later = Room::at("");
    let app = later.app.clone();
    later.stage.update(|window, cx| {
        app.update(cx, |app, cx| app.restore(read, window, cx));
    });
    assert!(later.read(|app| app.keeps.history.get("glacier").is_some()));
    assert!(!later.read(|app| app.prefs.captions.on));
}

fn main() {
    run(&[
        (
            "a_video_plays_by_the_clock_and_its_keys",
            a_video_plays_by_the_clock_and_its_keys,
        ),
        (
            "speed_moves_the_playhead_faster_and_is_kept",
            speed_moves_the_playhead_faster_and_is_kept,
        ),
        ("a_video_picks_up_where_it_was_left", a_video_picks_up_where_it_was_left),
        (
            "the_next_video_plays_after_a_countdown",
            the_next_video_plays_after_a_countdown,
        ),
        ("staying_keeps_the_ended_video", staying_keeps_the_ended_video),
        ("a_paused_history_remembers_nothing", a_paused_history_remembers_nothing),
        ("the_history_is_cleared_once_asked", the_history_is_cleared_once_asked),
        ("a_download_arrives_and_goes", a_download_arrives_and_goes),
        (
            "a_comment_is_said_answered_and_deleted",
            a_comment_is_said_answered_and_deleted,
        ),
        ("a_search_is_asked_from_the_top_bar", a_search_is_asked_from_the_top_bar),
        ("a_playlist_is_made_and_deleted", a_playlist_is_made_and_deleted),
        (
            "a_playlist_is_put_in_order_from_a_menu",
            a_playlist_is_put_in_order_from_a_menu,
        ),
        ("what_is_kept_comes_back", what_is_kept_comes_back),
    ]);
}
