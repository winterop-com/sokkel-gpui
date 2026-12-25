//! What a person does with the watch, pressed and typed in a window.

use std::time::Duration;

use gpui::{Context, Entity, SharedString, Window};
use harbor::Harbor;
use harbor::data::{Deed, Priority, Settings, TaskKind};
use sokkel_gpui::{TaskState, TrackAffiliation};
use sokkel_gpui_testkit::run;
use sokkel_gpui_tracking::simulate::COAST_EPOCH;
use tidevann_shared::Demo as _;
use tidevann_shared::shots::{NOW, Stage, put, stage};

const CARGO: &str = "257300512";

struct Desk {
    stage: Stage,
    app: Entity<Harbor>,
}

impl Desk {
    fn at(path: &str) -> Self {
        // wide enough for every column of the zones' table
        let (mut stage, app) = stage::<Harbor>((1680.0, 1000.0), false, false, NOW, path);
        stage.activate();
        Self { stage, app }
    }

    fn read<R>(&mut self, read: impl FnOnce(&Harbor) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    fn change(&mut self, change: impl FnOnce(&mut Harbor, &mut Window, &mut Context<Harbor>)) {
        let app = self.app.clone();
        self.stage.update(|window, cx| {
            app.update(cx, |app, cx| {
                change(app, window, cx);
                cx.notify();
            });
        });
    }

    fn path(&mut self) -> String {
        self.read(|app| app.frame.path.join("/"))
    }

    fn picked(&mut self) -> Option<SharedString> {
        self.read(|app| app.picked().cloned())
    }

    /// What was done last, as the log has it.
    fn said(&mut self) -> Option<String> {
        self.read(|app| match &app.entries.rows().first()?.deed {
            Deed::Task(words) | Deed::Zone(words) => Some(words.to_string()),
            Deed::Judged { affiliation, .. } => Some(format!("{affiliation:?}")),
        })
    }

    fn state(&mut self, task: &str) -> Option<TaskState> {
        self.read(|app| app.tasks.get(task).map(|task| task.state))
    }

    fn shows(&mut self, name: &str) -> bool {
        self.stage.names().iter().any(|(one, _)| one == name)
    }

    /// Presses the last drawn of the parts named `name`: the answer to a question, or a dialog's.
    fn click_last(&mut self, name: &str) {
        let last = self.stage.names().into_iter().rfind(|(one, _)| one == name);
        self.stage.press_at(last.expect("a part of that name").1.center(), 1);
    }
}

fn the_clock_runs_at_the_feeds_speed() {
    let mut desk = Desk::at("watch");
    desk.stage.advance(Duration::from_secs(4));
    assert_eq!(desk.read(|app| app.now()), COAST_EPOCH + 120_000, "thirty to one");
    desk.stage.click("Pause the feed");
    desk.stage.advance(Duration::from_secs(4));
    assert_eq!(desk.read(|app| app.now()), COAST_EPOCH + 120_000, "held");
    desk.stage.click("Resume the feed");
    desk.change(|app, _, cx| app.set(|settings| settings.speed = 10, cx));
    desk.stage.advance(Duration::from_secs(2));
    assert_eq!(desk.read(|app| app.now()), COAST_EPOCH + 140_000);
}

fn a_picked_track_opens_its_panel() {
    let mut desk = Desk::at("watch");
    assert!(!desk.shows("Follow"));
    desk.change(|app, _, _| app.pick(Some(CARGO.into())));
    desk.stage.click("Follow");
    let followed = desk.read(|app| app.followed.clone());
    assert_eq!(followed.as_deref(), Some(CARGO));
    desk.stage.click("Stop following");
    assert_eq!(desk.read(|app| app.followed.clone()), None);
    desk.stage.click("Hide the track");
    assert_eq!(desk.read(|app| app.desk.panel), Some(false));
    desk.change(|app, _, _| app.pick(Some("4b8e12".into())));
    assert_eq!(desk.read(|app| app.desk.panel), Some(true), "opened by the next pick");
}

fn a_judgment_holds_and_is_logged() {
    let mut desk = Desk::at("watch");
    desk.change(|app, window, cx| app.judge(&CARGO.into(), TrackAffiliation::Hostile, window, cx));
    let affiliation = |app: &Harbor| {
        let track = app.live().tracks.iter().find(|track| track.id == CARGO);
        track.map(|track| track.affiliation)
    };
    assert_eq!(desk.read(affiliation), Some(TrackAffiliation::Hostile));
    assert_eq!(desk.said().as_deref(), Some("Hostile"));
    desk.change(|app, window, cx| app.judge(&CARGO.into(), TrackAffiliation::Hostile, window, cx));
    assert_eq!(desk.read(|app| app.entries.rows().len()), 1, "nothing to change");
    desk.change(|app, window, cx| app.judge(&CARGO.into(), TrackAffiliation::Friend, window, cx));
    assert_eq!(
        desk.read(affiliation),
        Some(TrackAffiliation::Friend),
        "the later of two at one moment"
    );
}

fn a_hostile_track_is_told_of_and_shown() {
    let mut desk = Desk::at("zones");
    desk.change(|app, window, cx| {
        app.show(Some(app.now() - 60_000));
        app.judge(&CARGO.into(), TrackAffiliation::Hostile, window, cx);
    });
    desk.stage.advance(Duration::from_secs(1));
    // the zones' rows have an action of the name too
    desk.click_last("Show");
    let (followed, back) = desk.read(|app| (app.followed.clone(), app.shown_at()));
    assert_eq!((followed.as_deref(), back), (Some(CARGO), None));
    assert_eq!((desk.path().as_str(), desk.picked().as_deref()), ("watch", Some(CARGO)));
}

fn a_task_is_set_and_moved() {
    let mut desk = Desk::at("tasks");
    desk.stage.click("New");
    desk.stage.click("Set task");
    assert_eq!(desk.read(|app| app.tasks.rows().len()), 5, "no unit is picked");
    desk.stage.click("Follow");
    desk.stage.click("Unit");
    desk.stage.type_text("PATROL");
    desk.stage.keys("enter");
    desk.stage.click("Target");
    desk.stage.type_text("CARGO");
    desk.stage.keys("enter");
    desk.click_last("High");
    desk.stage.click("Set task");
    let made = desk.read(|app| app.tasks.rows()[0].clone());
    assert_eq!(
        (made.code.as_ref(), made.kind, made.priority),
        ("TSK-43", TaskKind::Follow, Priority::High)
    );
    assert_eq!((made.from.name.as_ref(), made.to.track.as_ref()), ("PATROL 7", CARGO));
    assert_eq!(desk.said().as_deref(), Some("Set follow TSK-43, by PATROL 7"));
    assert_eq!(made.state, TaskState::Pending);
    desk.stage.click("Start");
    assert_eq!(desk.state(&made.id), Some(TaskState::Executing));
    assert_eq!(desk.read(|app| app.tasks.rows()[0].started_at), Some(COAST_EPOCH));
}

fn a_task_is_resumed_and_completed() {
    let mut desk = Desk::at("tasks");
    put(&mut desk.stage, &desk.app, |app| app.pick(Some(CARGO.into())));
    desk.change(|app, _, cx| app.move_task("task-42", TaskState::Paused, cx));
    desk.stage.click("Resume");
    assert_eq!(desk.said().as_deref(), Some("Started investigate TSK-42, by TDV01"));
    desk.stage.click("Complete");
    let (state, ended) = desk.read(|app| {
        let task = app.tasks.get("task-42").expect("the task");
        (task.state, task.ended_at)
    });
    assert_eq!((state, ended), (TaskState::Done, Some(COAST_EPOCH)));
}

fn a_zone_is_edited_and_hidden() {
    let mut desk = Desk::at("zones");
    desk.stage.click("Show Pilot boarding");
    assert_eq!(desk.said().as_deref(), Some("Showed the zone Pilot boarding"));
    desk.stage.click("Edit");
    desk.stage.keys("cmd-a");
    desk.stage.type_text("Roadstead");
    desk.stage.click("Shown on the maps");
    desk.stage.click("Save");
    let zone = desk.read(|app| app.zones.rows()[0].clone());
    assert_eq!((zone.label.as_ref(), zone.visible), ("Roadstead", false));
    assert_eq!(desk.said().as_deref(), Some("Edited the zone Roadstead"));
}

fn the_log_leads_to_its_track() {
    let mut desk = Desk::at("log");
    desk.change(|app, _, _| app.followed = Some(CARGO.into()));
    desk.stage.click("New contact: 257527698");
    assert_eq!(
        (desk.path().as_str(), desk.picked().as_deref()),
        ("watch", Some("257527698"))
    );
    assert_eq!(desk.read(|app| app.followed.clone()), None);
}

fn a_seed_starts_the_waters_again() {
    let mut desk = Desk::at("settings/feed");
    let before = desk.read(|app| app.live().tracks.len());
    desk.stage.click("Seed");
    desk.stage.keys("cmd-a");
    desk.stage.type_text("0");
    desk.stage.click("Use");
    assert_eq!(desk.read(|app| app.settings().seed), 1, "not a seed");
    desk.stage.click("Seed");
    desk.stage.keys("cmd-a");
    desk.stage.type_text("7");
    desk.stage.click("Use");
    assert_eq!(desk.read(|app| app.settings().seed), 7);
    let after = desk.read(|app| app.live().tracks.len());
    assert!(before > 0 && after > 0);
    desk.stage.click("Reset to defaults");
    desk.click_last("Reset");
    assert_eq!(desk.read(|app| app.settings().clone()), Settings::default());
}

fn a_night_is_a_look() {
    let mut desk = Desk::at("settings/appearance");
    desk.stage.click("Night watch");
    let look = |desk: &mut Desk| {
        desk.stage.update(|_, cx| {
            let look = sokkel_gpui::appearance(cx);
            (look.theme.clone(), look.scheme)
        })
    };
    assert_eq!(look(&mut desk), ("darkroom".to_owned(), sokkel_gpui::Scheme::Dark));
    desk.stage.click("Night watch");
    let base = sokkel_gpui::Appearance::default().theme;
    assert_eq!(look(&mut desk), (base, sokkel_gpui::Scheme::System));
}

fn what_is_kept_comes_back() {
    let mut desk = Desk::at("watch");
    desk.change(|app, window, cx| {
        app.set(|settings| settings.paused = true, cx);
        app.show_zone("anchorage", false, cx);
        app.judge(&CARGO.into(), TrackAffiliation::Friend, window, cx);
        app.move_task("task-42", TaskState::Executing, cx);
    });
    let kept = desk.read(|app| app.kept());
    let mut next = Desk::at("watch");
    next.change(|app, window, cx| app.restore(kept.clone(), window, cx));
    next.stage.advance(Duration::from_secs(3));
    assert_eq!(next.read(|app| app.kept()), kept, "and holds still, as it was paused");
    let friend = next.read(|app| {
        let track = app.live().tracks.iter().find(|track| track.id == CARGO);
        track.map(|track| track.affiliation)
    });
    assert_eq!(friend, Some(TrackAffiliation::Friend));
}

fn main() {
    run(&[
        ("the clock runs at the feed's speed", the_clock_runs_at_the_feeds_speed),
        ("a picked track opens its panel", a_picked_track_opens_its_panel),
        ("a judgment holds and is logged", a_judgment_holds_and_is_logged),
        (
            "a hostile track is told of and shown",
            a_hostile_track_is_told_of_and_shown,
        ),
        ("a task is set and moved", a_task_is_set_and_moved),
        ("a task is resumed and completed", a_task_is_resumed_and_completed),
        ("a zone is edited and hidden", a_zone_is_edited_and_hidden),
        ("the log leads to its track", the_log_leads_to_its_track),
        ("a seed starts the waters again", a_seed_starts_the_waters_again),
        ("a night is a look", a_night_is_a_look),
        ("what is kept comes back", what_is_kept_comes_back),
    ]);
}
