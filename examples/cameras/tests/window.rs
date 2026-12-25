//! What someone on watch does, pressed and typed in a window.

use std::time::Duration;

use cameras::Cameras;
use gpui::{Entity, Pixels, Point, point, px};
use sokkel_gpui_testkit::run;
use tidevann_shared::Demo as _;
use tidevann_shared::shots::{NOW, Stage, put, stage};

/// Seconds after someone walked in at the harbor gate.
const WATCHED: i64 = NOW + 4_590_000;

struct Room {
    stage: Stage,
    app: Entity<Cameras>,
}

impl Room {
    /// The page at an address, once the tour is closed.
    fn at(path: &str) -> Self {
        Self::at_time(path, WATCHED)
    }

    fn at_time(path: &str, now: i64) -> Self {
        let mut room = Self::first("wall", now);
        room.stage.keys("escape");
        room.go(path);
        room
    }

    /// The same as the watch opens for the first time.
    fn first(path: &str, now: i64) -> Self {
        let (mut stage, app) = stage::<Cameras>((1280.0, 1200.0), false, false, now, path);
        stage.activate();
        Self { stage, app }
    }

    fn go(&mut self, path: &str) {
        put(&mut self.stage, &self.app, |app| app.go(path));
    }

    fn read<R>(&mut self, read: impl FnOnce(&Cameras) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    fn page(&mut self) -> String {
        self.read(|app| app.frame.path.join("/"))
    }

    fn wait(&mut self, millis: u64) {
        self.stage.advance(Duration::from_millis(millis));
    }

    /// Lets the clock of the page itself go on, which is held.
    fn later(&mut self, millis: i64) {
        self.stage
            .update(|_, cx| sokkel_gpui::set_now(Some(sokkel_gpui::now(cx) + millis), cx));
        self.stage.settle();
    }

    fn state(&mut self, camera: &str) -> &'static str {
        self.read(|app| app.watch.state_of(camera).expect("a camera").word())
    }

    /// The names of a camera's zones.
    fn zones(&mut self, camera: &str) -> Vec<String> {
        self.read(|app| app.watch.zones_on(camera).map(|zone| zone.name.clone()).collect())
    }

    /// The last part of this name: what opened last lies over the rest.
    fn click_last(&mut self, name: &str) {
        let names = self.stage.names();
        let at = names.iter().rfind(|(one, _)| one == name);
        let at = at.unwrap_or_else(|| panic!("no {name} among {names:?}")).1.center();
        self.stage.press_at(at, 1);
    }
}

/// A place on the picture of a camera's page, by shares of its sides.
fn on_picture(x: f32, y: f32) -> Point<Pixels> {
    point(px(272.0 + 624.0 * x), px(124.0 + 351.0 * y))
}

fn a_camera_sleeps_wakes_and_rests_again() {
    let mut room = Room::at("cameras/juniper-yard");
    assert_eq!(room.state("juniper-yard"), "Asleep");
    room.stage.click("Wake");
    assert_eq!(room.state("juniper-yard"), "Connecting");
    room.wait(2_000);
    assert_eq!(room.state("juniper-yard"), "Live");
    room.wait(120_000);
    assert_eq!(room.state("juniper-yard"), "Asleep");

    room.stage.click("Wake");
    room.wait(2_000);
    room.stage.click("Record");
    room.wait(120_000);
    assert_eq!(room.state("juniper-yard"), "Recording", "one that records stays on");
}

fn a_camera_goes_off_and_comes_back() {
    let mut room = Room::at("cameras/harbor-quay");
    room.stage.click("Stop recording");
    assert_eq!(room.state("harbor-quay"), "Live");
    assert!(!room.stage.has("Review"), "nothing is recorded to look back at");
    room.stage.click("Take offline");
    assert_eq!(room.state("harbor-quay"), "Offline");
    room.stage.click("Reconnect");
    room.wait(3_000);
    assert_eq!(room.state("harbor-quay"), "Recording");
}

fn a_box_is_followed_until_it_is_let_go() {
    let mut room = Room::at("cameras/harbor-gate");
    let car = |room: &mut Room| {
        let names = room.stage.names();
        names
            .into_iter()
            .map(|(name, _)| name)
            .rfind(|name| name.starts_with("vehicle"))
    };
    while car(&mut room).is_none() {
        room.later(1_000);
    }
    let car = car(&mut room).expect("a car");
    room.stage.click(&car);
    let followed = room.read(|app| app.on_camera.followed.clone());
    let (camera, thing) = followed.expect("the car");
    assert_eq!((camera, format!("vehicle {thing}")), ("harbor-gate", car));
    room.go("cameras/harbor-quay");
    assert!(!room.stage.has("Stop following"), "another camera follows nothing");
    room.go("cameras/harbor-gate");
    room.stage.click("Stop following");
    assert_eq!(room.read(|app| app.on_camera.followed.clone()), None);
}

fn a_camera_turns_while_it_is_held() {
    let mut room = Room::at("cameras/harbor-gate");
    let start = room.read(|app| app.watch.view_of("harbor-gate"));
    let right = room.stage.find("Pan right").center();
    room.stage.drag_and_hold(right, right);
    room.wait(400);
    let turned = room.read(|app| app.watch.view_of("harbor-gate"));
    assert!(turned.x > start.x + 0.2, "it turned while it was held");
    assert_eq!(kept(&mut room), (start.x, None), "a turn is kept once it ends");
    room.stage.let_go();
    room.wait(400);
    assert_eq!(
        room.read(|app| app.watch.view_of("harbor-gate")),
        turned,
        "it stands still"
    );
    assert_eq!(kept(&mut room), (turned.x, None));

    room.stage.click("Road");
    let there = room.read(|app| app.watch.view_of("harbor-gate"));
    assert_eq!(kept(&mut room), (there.x, Some("road".to_owned())));
    room.stage.click("Home");
    assert_eq!(kept(&mut room), (start.x, None));
}

/// Where the harbor gate's row says it looks, and by which preset.
fn kept(room: &mut Room) -> (f64, Option<String>) {
    room.read(|app| {
        let row = app.watch.cameras.get("harbor-gate").expect("a camera");
        (row.view.x, row.preset.clone())
    })
}

fn a_zone_is_drawn_and_changed() {
    let mut room = Room::at("cameras/harbor-gate");
    room.click_last("Zones");
    room.stage.click("Draw a zone");
    assert!(!room.stage.has("Fullscreen"), "the whole picture can be drawn on");
    for (x, y) in [(0.1, 0.1), (0.3, 0.1), (0.3, 0.3)] {
        room.stage.press_at(on_picture(x, y), 1);
        room.wait(600);
    }
    room.stage.keys("enter");
    assert_eq!(room.zones("harbor-gate"), ["Zone 3", "Gate", "Gate line"]);

    // the one drawn is chosen: its name and its tone are in the panel
    room.stage.click("Name");
    room.stage.keys("cmd-a");
    room.stage.type_text("Lawn");
    assert_eq!(room.zones("harbor-gate"), ["Lawn", "Gate", "Gate line"]);
    room.stage.click("Alert");
    room.stage.click("Vessel");
    let zone = |room: &mut Room| room.read(|app| app.watch.zones_on("harbor-gate").next().cloned().expect("a zone"));
    let drawn = zone(&mut room);
    assert_eq!((drawn.tone.key(), drawn.labels.len()), ("critical", 2));

    room.stage.drag(on_picture(0.1, 0.1), on_picture(0.2, 0.2));
    let moved = zone(&mut room);
    assert!(moved.points[0][0] > drawn.points[0][0] + 0.05);
    assert_eq!(moved.points[1..], drawn.points[1..], "the other corners stay");

    room.stage.click("Remove");
    assert_eq!(room.zones("harbor-gate"), ["Gate", "Gate line"]);
    assert!(room.stage.has("Draw a zone"));
}

fn a_drawing_is_given_up() {
    let mut room = Room::at("cameras/harbor-gate");
    room.click_last("Zones");
    room.stage.click("Draw a line");
    room.stage.press_at(on_picture(0.2, 0.2), 1);
    room.stage.keys("escape");
    assert!(room.stage.has("Draw a line"));
    assert_eq!(room.zones("harbor-gate").len(), 2);
}

fn the_wall_takes_a_camera_large() {
    let mut room = Room::at("wall");
    room.stage.click("Show Harbor quay large");
    room.stage.click("Open Harbor quay");
    assert_eq!(room.page(), "cameras/harbor-quay");
    room.go("wall");
    room.stage.click("Juniper");
    assert!(!room.stage.has("Show Larkspur road large"));
    room.stage.click("View Juniper yard live");
    assert_eq!(room.state("juniper-yard"), "Connecting");
}

fn an_alert_is_taken_and_reviewed() {
    let mut room = Room::at("alerts");
    let open = room.read(|app| app.watch.open_alerts());
    let row = room.stage.find("Person in Gate");
    room.stage.press_at(point(row.origin.x + px(200.0), row.center().y), 1);
    assert_eq!(room.page(), "cameras/harbor-gate/review");
    assert_eq!(room.read(|app| app.watch.open_alerts()), open - 1);
    room.go("alerts");
    room.stage.click("Take all");
    assert_eq!(room.read(|app| app.watch.open_alerts()), 0);
    assert!(!room.stage.has("Take all"));
}

fn the_bell_opens_an_alert() {
    let mut room = Room::at("wall");
    let bell = |room: &mut Room| {
        let names = room.stage.names();
        names
            .into_iter()
            .map(|(name, _)| name)
            .find(|name| name.starts_with("Notifications"))
    };
    let unread = bell(&mut room).expect("a bell");
    room.stage.click(&unread);
    room.stage.click("Mark all as read");
    room.stage.keys("escape");
    assert_eq!(bell(&mut room).as_deref(), Some("Notifications"));
}

fn a_review_plays_and_stops() {
    let mut room = Room::at("cameras/harbor-gate/review");
    let shown = |room: &mut Room| room.read(|app| app.review.at("harbor-gate"));
    let start = shown(&mut room).expect("a moment");
    room.stage.click("Play");
    room.later(1_000);
    assert_eq!(shown(&mut room), Some(start + 4.0), "four times as fast");
    room.stage.click("16\u{d7}");
    room.later(1_000);
    assert_eq!(shown(&mut room), Some(start + 20.0));
    room.stage.click("Back 10 seconds");
    assert_eq!(shown(&mut room), Some(start + 10.0));
    room.go("alerts");
    room.later(1_000);
    room.go("cameras/harbor-gate/review");
    assert_eq!(shown(&mut room), Some(start + 10.0), "it does not play on unseen");
    assert!(room.stage.has("Play"));

    room.stage.click("Play");
    room.later(20_000);
    assert_eq!(
        shown(&mut room),
        Some(start + 300.0),
        "it ends with the last whole minute"
    );
    assert!(room.stage.has("Play"));
}

fn a_sighting_is_tagged() {
    let mut room = Room::at("sightings");
    let first = |room: &mut Room| {
        let names = room.stage.names();
        let tile = names.into_iter().find(|(name, _)| name.starts_with("Go to"));
        tile.expect("a sighting").1.center()
    };
    let at = first(&mut room);
    room.stage.press_at(at, 1);
    room.stage.click("Tags");
    room.stage.type_text("Known");
    room.stage.keys("enter");
    let tags = room.read(|app| {
        app.watch
            .marks
            .rows()
            .iter()
            .flat_map(|mark| mark.tags.clone())
            .collect::<Vec<_>>()
    });
    assert_eq!(tags, ["known"]);
    let at = first(&mut room);
    room.stage.press_at(at, 1);
    assert!(!room.stage.has("Tags"), "a second press closes it");
}

fn the_tour_is_shown_once() {
    let mut room = Room::first("wall", WATCHED);
    for _ in 0..3 {
        room.stage.click("Next");
    }
    room.stage.click("Done");
    assert!(room.read(|app| app.kept().toured && !app.touring));
    room.go("settings/alerts");
    room.click_last("Take the tour");
    assert!(room.stage.has("Skip tour"), "it is taken again from the settings");
    room.stage.keys("escape");
    assert!(!room.read(|app| app.touring));
}

fn a_critical_alert_is_told() {
    let told = |toasts: bool| {
        // a minute before someone walks in at the gate
        let mut room = Room::at_time("zones", WATCHED - 60_000);
        put(&mut room.stage, &room.app, |app| app.prefs.toasts = toasts);
        let mut told = false;
        for _ in 0..12 {
            room.later(5_000);
            let app = room.app.clone();
            room.stage
                .update(|window, cx| app.update(cx, |app, cx| app.tick(window, cx)));
            told |= room.stage.has("Review");
        }
        told
    };
    assert!(told(true));
    assert!(!told(false));
}

fn main() {
    run(&[
        (
            "a camera sleeps, wakes and rests again",
            a_camera_sleeps_wakes_and_rests_again,
        ),
        ("a camera goes off and comes back", a_camera_goes_off_and_comes_back),
        (
            "a box is followed until it is let go",
            a_box_is_followed_until_it_is_let_go,
        ),
        ("a camera turns while it is held", a_camera_turns_while_it_is_held),
        ("a zone is drawn and changed", a_zone_is_drawn_and_changed),
        ("a drawing is given up", a_drawing_is_given_up),
        ("the wall takes a camera large", the_wall_takes_a_camera_large),
        ("an alert is taken and reviewed", an_alert_is_taken_and_reviewed),
        ("the bell opens an alert", the_bell_opens_an_alert),
        ("a review plays and stops", a_review_plays_and_stops),
        ("a sighting is tagged", a_sighting_is_tagged),
        ("the tour is shown once", the_tour_is_shown_once),
        ("a critical alert is told", a_critical_alert_is_told),
    ]);
}
