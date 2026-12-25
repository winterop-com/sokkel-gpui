//! What a listener does, pressed, typed and dragged in a window.

use std::time::Duration;

use gpui::{Context, Entity, Window, point, px};
use podcast::Podcast;
use podcast::backend::Download;
use podcast::script::length_of;
use podcast::state::Podcasts;
use sokkel_gpui::{now, set_now};
use sokkel_gpui_media::SleepTimer;
use sokkel_gpui_testkit::run;
use tidevann_shared::Demo as _;
use tidevann_shared::shots::{NOW, Stage, put, stage};

const WRECK: &str = "low-tide-hours-3";

struct Room {
    stage: Stage,
    app: Entity<Podcast>,
}

impl Room {
    fn at(path: &str) -> Self {
        let (mut stage, app) = stage::<Podcast>((1280.0, 900.0), false, false, NOW, path);
        stage.activate();
        Self { stage, app }
    }

    fn have(&mut self, act: impl FnOnce(&mut Podcast, &mut Window, &mut Context<Podcast>)) {
        let app = self.app.clone();
        self.stage.update(|window, cx| {
            app.update(cx, |app, cx| {
                act(app, window, cx);
                cx.notify();
            })
        });
        self.stage.settle();
    }

    /// Has the podcasts do something, as a press does.
    fn does(&mut self, act: impl FnOnce(&mut Podcasts)) {
        self.have(|app, window, cx| app.act(window, cx, act));
    }

    fn read<R>(&mut self, read: impl FnOnce(&Podcast) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    fn go(&mut self, path: &str) {
        put(&mut self.stage, &self.app, |app| app.go(path));
    }

    fn page(&mut self) -> String {
        self.read(|app| app.frame.path.join("/"))
    }

    fn current(&mut self) -> String {
        self.read(|app| app.podcasts.current().expect("an episode").to_string())
    }

    fn playing(&mut self) -> bool {
        self.read(|app| app.podcasts.playing)
    }

    fn position(&mut self) -> f64 {
        self.read(|app| app.podcasts.position())
    }

    fn queue(&mut self) -> Vec<String> {
        self.read(|app| app.podcasts.player.queue.iter().map(ToString::to_string).collect())
    }

    fn download(&mut self, id: &str) -> Download {
        self.read(|app| app.podcasts.episode(id).expect("an episode").download)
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

    /// Carries an episode's row onto a place in the rail.
    fn carry(&mut self, title: &str, place: &str) {
        let from = self.stage.find(title).center();
        let to = self.stage.names();
        let to = to
            .iter()
            .find(|(name, _)| name.starts_with(place))
            .expect(place)
            .1
            .center();
        self.stage.drag(from, to);
    }
}

fn an_episode_plays_from_where_it_was_left_and_pauses() {
    let mut room = Room::at("");
    assert_eq!((room.current().as_str(), room.position()), (WRECK, 48.0));
    room.stage.keys("space");
    assert!(room.playing());
    room.wait(2_000);
    let at = room.position();
    assert!((49.8..50.2).contains(&at), "{at}");
    room.stage.keys("space");
    room.wait(2_000);
    assert!(!room.playing());
    assert!(room.position() - at < 0.2);
    room.stage.keys("right right left");
    let after = room.position();
    assert!((after - at - 15.0).abs() < 0.2, "{after}");
}

fn the_speed_moves_the_playhead_and_a_new_episode_has_its_own() {
    let mut room = Room::at("");
    room.does(|podcasts| {
        podcasts.set_rate(2.0);
        podcasts.set_playing(true);
    });
    room.wait(3_000);
    let at = room.position();
    assert!((53.8..54.2).contains(&at), "{at}");
    room.stage.keys("n");
    assert_eq!(room.current(), "tidevann-weekly-3");
    assert!((room.read(|app| app.podcasts.player.rate) - 1.0).abs() < 1e-9);
}

fn an_episode_ends_in_the_queues_next() {
    let mut room = Room::at("queue");
    assert_eq!(room.queue().len(), 3);
    room.does(|podcasts| {
        podcasts.set_playing(true);
        podcasts.seek(length_of(WRECK) - 1.0);
    });
    room.wait(2_000);
    assert_eq!(room.current(), "tidevann-weekly-3");
    assert!(room.playing());
    assert_eq!(room.queue().len(), 2);
    let (played, inbox) = room.read(|app| {
        let row = app.podcasts.episode(WRECK).unwrap();
        (row.played, row.inbox)
    });
    assert!(played && !inbox);

    room.does(|podcasts| {
        podcasts.prefs.continue_queue = false;
        podcasts.seek(length_of("tidevann-weekly-3") - 1.0);
    });
    room.wait(2_000);
    assert!(!room.playing());
    assert_eq!(room.queue().len(), 2);
}

fn the_sleep_timer_runs_out() {
    let mut room = Room::at("");
    room.stage.click("Sleep timer");
    room.stage.click("5 minutes");
    let timer = |app: &Podcast| (app.podcasts.sleep().timer(), app.podcasts.sleep().remaining());
    assert_eq!(room.read(timer), (Some(SleepTimer::Minutes(5)), Some(300.0)));
    room.wait(2_000);
    assert_eq!(room.read(timer).1, Some(300.0), "a pause holds it");
    room.does(|podcasts| podcasts.play(&"tidevann-weekly-1".into(), Some(0.0)));
    room.wait(3_000);
    assert_eq!(room.read(timer).1, Some(297.0));

    // the end of the chapter playing
    let second = room.read(|app| app.podcasts.script().unwrap().chapters[1].start);
    room.does(|podcasts| {
        podcasts.set_sleep(Some(SleepTimer::Chapter));
        podcasts.seek(second - 1.0);
    });
    room.wait(3_000);
    assert!(!room.playing());
    assert_eq!(room.read(timer).0, None);
    let past = room.position() - second;
    assert!((0.0..0.3).contains(&past), "{past}");
}

fn the_queue_is_put_in_order_and_cleared() {
    let mut room = Room::at("queue");
    let before = room.queue();
    let grip = |room: &mut Room, title: &str| room.stage.find(&format!("Move {title}")).center();
    // by the keys
    let first = grip(&mut room, "A new scheduler for larkspur");
    room.stage.press_at(first, 1);
    room.stage.keys("down");
    let after = room.queue();
    assert_eq!(after, [before[1].clone(), before[0].clone(), before[2].clone()]);
    // and dragged past the next one
    let from = grip(&mut room, "A new scheduler for larkspur");
    room.stage.drag(from, point(from.x, from.y - px(60.0)));
    assert_eq!(room.queue(), before);

    room.stage.click("Remove A new scheduler for larkspur from the queue");
    assert_eq!(room.queue(), before[1..]);
    room.stage.click("Clear");
    room.click_last("Clear");
    assert!(room.queue().is_empty());
    assert!(room.stage.has("New episodes"));
}

fn a_row_dropped_on_the_rail_is_queued_starred_or_downloaded() {
    let mut room = Room::at("show/islands-one-by-one");
    let titles = room.read(|app| {
        let show = podcast::catalog::show_by_id("islands-one-by-one").unwrap();
        let out = show.episodes().into_iter().filter(|one| app.podcasts.is_out(&one.id));
        out.map(|one| (one.id.to_string(), one.title)).collect::<Vec<_>>()
    });
    let (id, title) = titles[0].clone();
    room.carry(title, "Queue");
    assert_eq!(room.queue().last(), Some(&id));
    room.carry(title, "Queue");
    assert_eq!(room.queue().iter().filter(|one| **one == id).count(), 1);
    room.carry(title, "Starred");
    assert!(room.read(|app| app.podcasts.episode(&id).unwrap().starred));
    room.carry(title, "Downloads");
    assert_eq!(room.download(&id), Download::Running);
    room.wait(12_000);
    assert_eq!(room.download(&id), Download::Kept);
}

fn new_episodes_come_and_are_archived() {
    let mut room = Room::at("inbox");
    let waiting = |app: &Podcast| app.podcasts.episodes.iter().filter(|row| row.inbox).count();
    let before = room.read(waiting);
    room.stage.click("Check for new");
    assert!(room.stage.has("Checking"));
    room.wait(1_000);
    let came = room.read(waiting) - before;
    assert!(came > 0);
    assert!(room.read(|app| {
        app.podcasts
            .episodes
            .iter()
            .any(|row| row.download == Download::Running)
    }));
    room.wait(14_000);
    assert!(!room.read(|app| {
        app.podcasts
            .episodes
            .iter()
            .any(|row| row.download == Download::Running)
    }));
    room.stage.click("Archive all");
    assert_eq!(room.read(waiting), 0);
}

fn a_show_is_followed_and_left() {
    let mut room = Room::at("show/lighthouse-stories");
    room.stage.click("Follow");
    assert!(room.read(|app| app.podcasts.follows("lighthouse-stories")));
    assert!(room.read(|app| {
        app.podcasts
            .episodes
            .iter()
            .any(|row| row.id.starts_with("lighthouse") && row.inbox)
    }));
    room.stage.click("Following");
    room.stage.click("Unfollow");
    assert!(!room.read(|app| app.podcasts.follows("lighthouse-stories")));
    room.stage.click("Mark all played");
    room.stage.click("Unplayed");
    room.stage.click("Show all");
    assert!(room.stage.has("Unplayed"));
    // a row opens its page there
    let title = podcast::catalog::show_by_id("lighthouse-stories").unwrap().episodes();
    let title = title.iter().find(|one| one.age.is_some()).unwrap();
    room.stage.click(title.title);
    assert_eq!(room.page(), format!("episode/{}", title.id));
}

fn downloads_are_removed_at_once() {
    let mut room = Room::at("downloads");
    room.stage.click("Remove all");
    room.click_last("Remove all");
    assert!(!room.read(|app| app.podcasts.episodes.iter().any(|row| row.download != Download::Idle)));
    room.click_last("Settings");
    assert_eq!(room.read(|app| app.frame.settings.clone()).as_deref(), Some("playback"));
}

fn a_search_finds_shows_and_episodes() {
    for finds in ["search", "palette"] {
        let mut room = Room::at("stats");
        match finds {
            "search" => room.stage.click("Search podcasts"),
            _ => room.stage.keys("cmd-k"),
        }
        room.stage.type_text("a wreck at the river");
        room.wait(500);
        room.stage.keys("enter");
        assert_eq!(room.page(), format!("episode/{WRECK}"), "by the {finds}");
    }
    let mut room = Room::at("discover");
    room.stage.click("Search podcasts");
    room.stage.keys("escape");
    let field = room.stage.find("Search shows and episodes").center();
    room.stage.press_at(field, 1);
    room.stage.type_text("tide ");
    assert_eq!(room.page(), "discover/all/tide");
    room.stage.type_text("tables");
    assert_eq!(room.page(), "discover/all/tide tables");
    room.stage.click("Work");
    assert_eq!(room.page(), "discover/work/tide tables");
    room.go("discover");
    let app = room.app.clone();
    let typed = room
        .stage
        .update(|_, cx| app.read(cx).query.read(cx).value().to_string());
    assert_eq!(typed, "", "a new address empties the field");
}

fn the_summary_is_heard_alone_and_stops_with_its_page() {
    let mut room = Room::at(&format!("episode/{WRECK}"));
    room.does(|podcasts| podcasts.set_playing(true));
    room.stage.click("Hear the summary");
    // made off the window's thread, then heard
    room.wait(200);
    assert!(!room.playing(), "one sound at a time");
    assert!(room.read(|app| app.speaking.as_ref().is_some_and(|speaking| speaking.heard())));
    room.does(|podcasts| podcasts.set_playing(true));
    assert!(room.read(|app| app.speaking.is_none()));
    room.stage.click("Hear the summary");
    room.wait(15_000);
    assert!(room.read(|app| app.speaking.is_none()), "it came to its end");
    room.stage.click("Hear the summary");
    room.go("home");
    assert!(room.read(|app| app.speaking.is_none()));
}

fn the_notes_and_the_transcript_seek() {
    let mut room = Room::at("episode/tidevann-weekly-1");
    let second = room.read(|_| podcast::script::script_of("tidevann-weekly-1").unwrap().chapters[1].clone());
    let time = sokkel_gpui_media::format_length(second.start);
    room.stage.click(&time);
    assert_eq!(room.current(), "tidevann-weekly-1");
    assert!(room.playing());
    assert!((room.position() - second.start).abs() < 0.2);
    room.stage.click("Tidevann Weekly");
    assert_eq!(room.page(), "show/tidevann-weekly");
}

fn the_player_leads_to_what_plays() {
    let mut room = Room::at("stats");
    room.stage.click("A wreck at the river mouth");
    assert_eq!(room.page(), format!("episode/{WRECK}"));
    room.go("stats");
    room.click_last("Low Tide Hours");
    assert_eq!(room.page(), "show/low-tide-hours");
    room.stage.click("Queue, 3 up next");
    assert_eq!(room.page(), "queue");
    room.stage.click("Queue, 3 up next");
    assert_eq!(room.page(), "home");
    room.stage.keys("f");
    assert!(room.read(|app| app.fullscreen));
    room.stage.click("Transcript");
    room.stage.keys("f");
    assert!(!room.read(|app| app.fullscreen));
}

fn the_podcasts_stand_as_they_were_left() {
    let mut room = Room::at("");
    room.stage.keys("space s");
    room.wait(12_000);
    let left = room.read(|app| app.kept());
    let kept = serde_json::from_str(&serde_json::to_string(&left).unwrap()).unwrap();
    assert_eq!(left, kept);
    let mut next = Room::at("");
    next.have(|app, window, cx| app.restore(kept, window, cx));
    assert!(next.read(|app| app.podcasts.episode(WRECK).unwrap().starred));
    assert!((57.0..60.1).contains(&next.position()), "kept every five seconds");
    assert!(!next.playing());
}

fn a_section_the_stats_and_the_demo_go_back() {
    let mut room = Room::at("settings");
    room.stage.click("30 s");
    room.stage.click("1.5x");
    room.does(|podcasts| podcasts.prefs.inbox = false);
    let prefs = |app: &Podcast| {
        let prefs = &app.podcasts.prefs;
        (prefs.skip, prefs.speed, prefs.inbox)
    };
    assert_eq!(room.read(prefs), (30, 1.5, false));
    room.stage.click("Reset to defaults");
    room.click_last("Reset");
    assert_eq!(room.read(prefs), (15, 1.0, false));

    room.go("settings/data");
    room.stage.click("Clear");
    room.click_last("Clear");
    room.wait(300);
    assert!(room.read(|app| app.podcasts.listens.is_empty() && app.asked.is_none()));

    room.stage.keys("escape");
    room.does(|podcasts| podcasts.set_playing(true));
    room.wait(300);
    assert!(room.playing());
    room.go("settings/data");
    room.stage.click("Reset");
    room.click_last("Reset");
    assert_eq!(room.read(prefs), (15, 1.0, true));
    assert!(!room.read(|app| app.podcasts.listens.is_empty()));
    room.wait(1_000);
    assert_eq!((room.playing(), room.position()), (false, 48.0), "nothing plays on");
}

fn main() {
    run(&[
        (
            "an episode plays from where it was left and pauses",
            an_episode_plays_from_where_it_was_left_and_pauses,
        ),
        (
            "the speed moves the playhead and a new episode has its own",
            the_speed_moves_the_playhead_and_a_new_episode_has_its_own,
        ),
        (
            "an episode ends in the queue's next",
            an_episode_ends_in_the_queues_next,
        ),
        ("the sleep timer runs out", the_sleep_timer_runs_out),
        (
            "the queue is put in order and cleared",
            the_queue_is_put_in_order_and_cleared,
        ),
        (
            "a row dropped on the rail is queued, starred or downloaded",
            a_row_dropped_on_the_rail_is_queued_starred_or_downloaded,
        ),
        ("new episodes come and are archived", new_episodes_come_and_are_archived),
        ("a show is followed and left", a_show_is_followed_and_left),
        ("downloads are removed at once", downloads_are_removed_at_once),
        ("a search finds shows and episodes", a_search_finds_shows_and_episodes),
        (
            "the summary is heard alone and stops with its page",
            the_summary_is_heard_alone_and_stops_with_its_page,
        ),
        ("the notes and the transcript seek", the_notes_and_the_transcript_seek),
        ("the player leads to what plays", the_player_leads_to_what_plays),
        (
            "the podcasts stand as they were left",
            the_podcasts_stand_as_they_were_left,
        ),
        (
            "a section, the stats and the demo go back",
            a_section_the_stats_and_the_demo_go_back,
        ),
    ]);
}
