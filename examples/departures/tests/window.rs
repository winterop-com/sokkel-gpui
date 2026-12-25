//! What the app does in a window, with no picture taken.

use departures::Departures;
use gpui::Entity;
use sokkel_gpui_testkit::{Test, run};
use tidevann_shared::shots::{NOW, Stage, stage};

const TESTS: &[Test] = &[
    ("a board moves on with the clock", moves_on),
    ("a station is shown on its wall, and left again", walled),
    ("a wall's keys scroll it once it is opened", wall_keys),
    ("a line opens its first station", line_opened),
    ("the words searched for narrow the notices", searched),
    ("the settings change the board, and are put back", set),
    ("an address that leads nowhere says so", missing),
];

fn main() {
    run(TESTS);
}

fn open(path: &str) -> (Stage, Entity<Departures>) {
    let (mut stage, app) = stage::<Departures>((1280.0, 800.0), false, false, NOW, path);
    stage.activate();
    (stage, app)
}

fn at(stage: &mut Stage, app: &Entity<Departures>) -> String {
    stage.update(|_, cx| app.read(cx).frame.path.join("/"))
}

fn pass(stage: &mut Stage, app: &Entity<Departures>, now: i64) {
    stage.update(|_, cx| {
        sokkel_gpui::set_now(Some(now), cx);
        app.update(cx, |_, cx| cx.notify());
    });
}

/// Whether something drawn is named with these words in it.
fn says(stage: &mut Stage, words: &str) -> bool {
    stage.names().iter().any(|(name, _)| name.contains(words))
}

fn moves_on() {
    let (mut stage, app) = open("");
    assert!(says(&mut stage, "09:02"), "{:?}", stage.names());
    pass(&mut stage, &app, NOW + 4 * 60_000);
    assert!(!says(&mut stage, "09:02"));
    assert!(says(&mut stage, "09:10"));
}

fn walled() {
    let (mut stage, app) = open("stations/juniper");
    stage.click("Show on a wall");
    assert_eq!(at(&mut stage, &app), "stations/juniper/wall");
    assert!(!stage.has("Traffic"), "the shell is gone");
    stage.click("Leave the wall");
    assert_eq!(at(&mut stage, &app), "stations/juniper");
    assert!(stage.has("Traffic"));
}

fn wall_keys() {
    let (mut stage, _) = stage::<Departures>((390.0, 300.0), true, false, NOW, "stations/harbor");
    stage.activate();
    stage.click("Show on a wall");
    let top = stage.find("Leave the wall").top();
    stage.keys("end");
    assert!(stage.find("Leave the wall").top() < top);
}

fn line_opened() {
    let (mut stage, app) = open("lines");
    let row = stage.find("Larkspur – Riverside");
    stage.press_at(row.center(), 1);
    assert_eq!(at(&mut stage, &app), "stations/larkspur");
}

fn searched() {
    let (mut stage, _) = open("traffic");
    assert!(stage.has("Juniper – Airport") && stage.has("Larkspur – Riverside"));
    stage.click("Station or line");
    stage.type_text("Mill r10");
    assert!(!stage.has("Juniper – Airport") && stage.has("Larkspur – Riverside"));
    stage.type_text(" harbor");
    assert!(!stage.has("Larkspur – Riverside"));
}

fn set() {
    let (mut stage, app) = open("settings");
    stage.click("Stops");
    stage.click("8");
    let held = |stage: &mut Stage| stage.update(|_, cx| app.read(cx).settings.clone());
    let now = held(&mut stage);
    assert_eq!((now.via, now.two_languages, now.rows), (false, true, 8));
    stage.click("Reset to defaults");
    stage.click("Reset");
    assert!(held(&mut stage) == departures::Settings::default());
}

fn missing() {
    for path in [
        "platforms",
        "stations/nowhere",
        "stations/harbor/platforms",
        "lines/h1/more",
    ] {
        let (mut stage, app) = open(path);
        assert!(!stage.has("Show on a wall"), "{path}");
        stage.click("Go home");
        assert_eq!(at(&mut stage, &app), "stations/harbor");
    }
}
