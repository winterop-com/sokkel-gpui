//! What a person does with the watch, pressed and typed in a window.

use gpui::Entity;
use network::Network;
use network::model::{ColorBy, Prefs, Showing};
use sokkel_gpui::set_now;
use sokkel_gpui_testkit::run;
use tidevann_shared::Demo as _;
use tidevann_shared::shots::{NOW, Stage, put, stage};

struct Desk {
    stage: Stage,
    app: Entity<Network>,
}

impl Desk {
    fn at(path: &str) -> Self {
        let (mut stage, app) = stage::<Network>((1440.0, 1000.0), false, false, NOW, path);
        stage.activate();
        Self { stage, app }
    }

    fn read<R>(&mut self, read: impl FnOnce(&Network) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    /// The clock at `seconds` after the start, and the app told of it.
    fn later(&mut self, seconds: i64) {
        let app = self.app.clone();
        self.stage.update(|window, cx| {
            set_now(Some(NOW + seconds * 1000), cx);
            app.update(cx, |app, cx| app.tick(window, cx));
        });
    }

    fn path(&mut self) -> String {
        self.read(|app| app.frame.path.join("/"))
    }

    fn open(&mut self) -> usize {
        self.read(Network::open_alerts)
    }

    /// Presses the part named `part` on the line of the row named `row`.
    fn press_on(&mut self, row: &str, part: &str) {
        let line = self.stage.find(row).center().y;
        let parts = self.stage.names().into_iter().filter(|(name, _)| name == part);
        let near = parts.min_by_key(|(_, at)| f32::from((at.center().y - line).abs()).round() as i32);
        self.stage.press_at(near.expect("a part of the row").1.center(), 1);
    }

    /// Presses the last drawn of the parts named `name`: the answer to a question, or the page's own search.
    fn click_last(&mut self, name: &str) {
        let last = self.stage.names().into_iter().rfind(|(one, _)| one == name);
        self.stage.press_at(last.expect("a part of that name").1.center(), 1);
    }

    fn press_all(&mut self, names: &[&str]) {
        for name in names {
            self.stage.click(name);
        }
    }
}

fn a_pause_holds_and_leaves_no_gap() {
    let mut desk = Desk::at("connections");
    desk.press_all(&["Pause the watch"]);
    desk.later(75);
    assert_eq!(desk.read(|app| app.watch.at()), NOW, "held");
    assert_eq!(desk.open(), 0);
    desk.press_all(&["Follow live"]);
    assert_eq!(desk.read(|app| app.watch.at()), NOW + 75_000, "read at once");
    assert_eq!(desk.read(|app| app.watch.window(NOW + 75_000, 75).len()), 75);
    assert_eq!(desk.open(), 2, "a process and a country, raised as they were read");
}

fn an_alert_leads_to_its_host() {
    let mut desk = Desk::at("alerts");
    desk.later(75);
    put(&mut desk.stage, &desk.app, |app| app.shown_at = Some(NOW - 60_000));
    desk.press_on("First connection to Iceland", "Actions");
    desk.press_all(&["Show on the map"]);
    assert_eq!(desk.path(), "map");
    let (picked, shown_at) = desk.read(|app| (app.picked.clone(), app.shown_at));
    assert_eq!((picked.as_deref(), shown_at), (Some("192.0.2.200"), None), "and to now");
    desk.press_all(&["All hosts"]);
    assert_eq!(desk.read(|app| app.picked.clone()), None);
}

fn alerts_are_acknowledged_reopened_and_cleared() {
    let mut desk = Desk::at("alerts");
    desk.later(900);
    assert_eq!(desk.open(), 8);
    desk.press_on("First connection to Kenya", "Select row");
    desk.press_on("First connection to Iceland", "Select row");
    desk.stage.click("Acknowledge");
    assert_eq!(desk.open(), 6);
    assert!(desk.read(|app| app.checked.is_empty()));
    desk.press_all(&["Acknowledge all"]);
    assert_eq!(desk.open(), 0);
    put(&mut desk.stage, &desk.app, |app| app.showing = Showing::Acknowledged);
    desk.press_on("First connection to Kenya", "Actions");
    desk.press_all(&["Reopen"]);
    assert_eq!(desk.open(), 1);
    desk.press_all(&["Clear acknowledged", "Clear"]);
    assert_eq!(desk.read(|app| app.alerts.rows().len()), 1);
    put(&mut desk.stage, &desk.app, |app| app.showing = Showing::Open);
    desk.press_on("First connection to Kenya", "Actions");
    desk.press_all(&["Delete"]);
    assert_eq!(desk.read(|app| app.alerts.rows().len()), 0);
}

fn a_connection_opens_its_host() {
    let mut desk = Desk::at("connections");
    desk.click_last("Search");
    desk.stage.type_text("198.51.100.48");
    desk.press_all(&["browser"]);
    assert_eq!(desk.path(), "map");
    assert_eq!(desk.read(|app| app.picked.clone()).as_deref(), Some("198.51.100.48"));
}

fn what_is_forgotten_is_raised_again() {
    let mut desk = Desk::at("settings/alerts");
    desk.press_all(&["Forget"]);
    desk.click_last("Forget");
    assert_eq!(desk.read(|app| app.asked), None);
    desk.later(1);
    assert_eq!(
        desk.open(),
        17,
        "every process and country it then reaches, as the web's"
    );
}

fn a_reset_starts_over_on_the_map() {
    let mut desk = Desk::at("traffic");
    put(&mut desk.stage, &desk.app, |app| {
        app.prefs.span = 900;
        app.go("settings/data");
    });
    desk.later(900);
    desk.press_all(&["Reset"]);
    desk.click_last("Reset");
    let (prefs, open, path) = desk.read(|app| (app.prefs.clone(), app.open_alerts(), app.frame.path.clone()));
    assert_eq!((prefs, open, path), (Prefs::default(), 0, Vec::new()));
    assert_eq!(desk.read(|app| app.watch.at()), NOW + 900_000);
}

fn a_section_goes_back_alone() {
    let mut desk = Desk::at("settings/watch");
    put(&mut desk.stage, &desk.app, |app| {
        app.prefs.color_by = ColorBy::Process;
        app.prefs.spike_in = 9.0;
    });
    desk.press_all(&["Reset to defaults"]);
    desk.click_last("Reset");
    let (by, limit) = desk.read(|app| (app.prefs.color_by, app.prefs.spike_in));
    assert_eq!((by, limit), (ColorBy::State, 9.0));
}

fn what_is_kept_comes_back() {
    let mut desk = Desk::at("alerts");
    desk.later(75);
    put(&mut desk.stage, &desk.app, |app| app.prefs.span = 60);
    let kept = desk.read(|app| app.kept());
    let mut next = Desk::at("alerts");
    let app = next.app.clone();
    next.stage.update(|window, cx| {
        app.update(cx, |app, cx| app.restore(kept, window, cx));
    });
    assert_eq!(next.read(|app| (app.prefs.span, app.open_alerts())), (60, 2));
    next.later(75);
    assert_eq!(next.open(), 2, "what was known raises nothing again");
}

fn main() {
    run(&[
        ("a pause holds and leaves no gap", a_pause_holds_and_leaves_no_gap),
        ("an alert leads to its host", an_alert_leads_to_its_host),
        (
            "alerts are acknowledged, reopened and cleared",
            alerts_are_acknowledged_reopened_and_cleared,
        ),
        ("a connection opens its host", a_connection_opens_its_host),
        ("what is forgotten is raised again", what_is_forgotten_is_raised_again),
        ("a reset starts over on the map", a_reset_starts_over_on_the_map),
        ("a section goes back alone", a_section_goes_back_alone),
        ("what is kept comes back", what_is_kept_comes_back),
    ]);
}
