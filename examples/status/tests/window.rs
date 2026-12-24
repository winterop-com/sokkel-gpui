//! What the board does in a window, with no picture taken.

use gpui::Entity;
use sokkel_gpui_testkit::{Test, run};
use status::Board;
use status::data::State;
use status::live::{Health, ScenarioKind};
use tidevann_shared::shots::{NOW, Stage, put, saved, stage};

const TESTS: &[Test] = &[
    ("trouble opens an incident the responder sees through", trouble),
    ("a person's update takes the incident over", posted),
    ("a dialog says what is missing, then opens the incident", reported),
    ("the pager is handed over with its incident", handed_over),
    ("a deploy runs, then is the version running", deployed),
    ("maintenance is started, seen and ended", maintained),
    ("a region narrows the sites and a site opens its card", regions),
    ("the words searched for narrow the incidents", searched),
    ("an address is checked, then subscribed", subscribed),
    ("a reset keeps the settings and the arrangement", reset),
];

fn main() {
    run(TESTS);
}

fn open(path: &str) -> (Stage, Entity<Board>) {
    let (mut stage, app) = stage::<Board>((1280.0, 1400.0), false, false, NOW, path);
    stage.activate();
    (stage, app)
}

/// Moves the clock on, a reading every two seconds.
fn pass(stage: &mut Stage, app: &Entity<Board>, from: i64, seconds: i64) -> i64 {
    let to = from + seconds * 1000;
    stage.update(|window, cx| {
        app.update(cx, |board, cx| {
            for at in (from + 2000..=to).step_by(2000) {
                sokkel_gpui::set_now(Some(at), cx);
                board.read(at, window, cx);
            }
            cx.notify();
        });
    });
    saved(stage);
    to
}

fn look<R>(stage: &mut Stage, app: &Entity<Board>, read: impl FnOnce(&Board) -> R) -> R {
    stage.update(|_, cx| read(app.read(cx)))
}

/// Presses the last drawn of some named alike, as in a dialog over the button that opened it.
fn press_last(stage: &mut Stage, words: &str) {
    let named = stage.names();
    let button = named.iter().rfind(|(name, _)| name == words).expect("it is drawn");
    stage.press_at(button.1.center(), 1);
}

fn trouble() {
    let (mut stage, app) = open("");
    // mail is in no open incident
    put(&mut stage, &app, |board| {
        board.live.trigger(ScenarioKind::Spike, Some(4), NOW);
        board.live.scenarios[0].length = 120_000;
    });
    let mut at = pass(&mut stage, &app, NOW, 24);
    let id = look(&mut stage, &app, |board| {
        let made = board.open().find(|row| row.code == "INC-42");
        let made = made.expect("an incident is opened");
        assert_eq!(made.assignee, "grace");
        made.id.clone()
    });
    let state = |stage: &mut Stage| look(stage, &app, |board| board.incident(&id).map(|row| row.state));
    at = pass(&mut stage, &app, at, 16);
    assert_eq!(state(&mut stage), Some(State::Identified));
    put(&mut stage, &app, |board| board.live.calm_down());
    at = pass(&mut stage, &app, at, 20);
    assert_eq!(state(&mut stage), Some(State::Monitoring));
    pass(&mut stage, &app, at, 40);
    assert_eq!(state(&mut stage), Some(State::Resolved));
    let calm = |board: &Board| board.live.health.iter().all(|one| *one == Health::Operational);
    assert!(look(&mut stage, &app, calm));
}

fn posted() {
    let (mut stage, app) = open("incidents/incident-41");
    stage.click("Update");
    stage.type_text("The disk is replaced.");
    stage.click("Post");
    saved(&mut stage);
    let row = look(&mut stage, &app, |board| board.incident("incident-41").cloned());
    let row = row.expect("it is still there");
    assert_eq!((row.state, row.updates.len()), (State::Resolved, 4));
    assert_eq!(row.updates[0].message, "The disk is replaced.");
    stage.click("Reopen");
    saved(&mut stage);
    assert!(look(&mut stage, &app, |board| board
        .incident("incident-41")
        .unwrap()
        .open()));
}

fn reported() {
    let (mut stage, app) = open("services/storage");
    stage.click("Report incident");
    stage.click("Open incident");
    assert_eq!(look(&mut stage, &app, |board| board.incidents.rows().len()), 9);
    stage.click("What is wrong");
    stage.type_text("Uploads fail");
    stage.click("Open incident");
    saved(&mut stage);
    let made = look(&mut stage, &app, |board| {
        board.open().find(|row| row.title == "Uploads fail").cloned()
    });
    let made = made.expect("it is opened");
    assert_eq!(
        (made.code.as_str(), made.services.as_slice()),
        ("INC-42", &["storage".to_owned()][..])
    );
    assert!(stage.has("Resolve"), "its own page is shown");
}

fn handed_over() {
    let (mut stage, app) = open("");
    stage.update(|window, cx| app.update(cx, |board, cx| board.hand_over(window, cx)));
    stage.click("Note");
    stage.type_text("Watch the exports");
    stage.click("Hand over");
    saved(&mut stage);
    look(&mut stage, &app, |board| {
        assert_eq!(board.on_call_now(), "linus");
        assert_eq!(board.handovers.rows().len(), 3);
        assert_eq!(board.incident("incident-41").unwrap().assignee, "linus");
    });
}

fn deployed() {
    let (mut stage, app) = open("services/storage");
    stage.click("Deploy");
    press_last(&mut stage, "Deploy");
    saved(&mut stage);
    let running = |board: &Board| board.running(&status::data::SERVICES[6]);
    assert_eq!(look(&mut stage, &app, running), "v5.0.4", "it is still on its way");
    pass(&mut stage, &app, NOW, 20);
    assert_eq!(look(&mut stage, &app, running), "v5.0.5");
}

fn maintained() {
    let (mut stage, app) = open("services/storage");
    stage.click("Schedule maintenance");
    stage.type_text("Moving to larger disks");
    press_last(&mut stage, "Schedule");
    saved(&mut stage);
    let id = look(&mut stage, &app, |board| {
        let made = board.maintenance.rows().iter().find(|one| one.service == "storage");
        made.expect("it is scheduled").id.clone()
    });
    stage.update(|window, cx| {
        app.update(cx, |board, cx| {
            let answer = board
                .maintenance
                .update(&id, |one| (one.starts, one.ends) = (NOW, NOW + 60_000));
            board.saved(answer, window, cx);
        });
    });
    let at = pass(&mut stage, &app, NOW, 4);
    let health = |board: &Board| board.live.health[6];
    assert_eq!(look(&mut stage, &app, health), Health::Maintenance);
    pass(&mut stage, &app, at, 70);
    assert_eq!(look(&mut stage, &app, health), Health::Operational);
}

fn regions() {
    let (mut stage, _) = open("regions");
    assert!(stage.has("Oslo"));
    stage.click("Asia");
    assert!(!stage.has("Oslo"));
    stage.click("Singapore");
    assert!(stage.has("Close"), "its card is open");
}

fn searched() {
    let (mut stage, _) = open("incidents");
    stage.click("All");
    stage.keys("/");
    stage.type_text("inc-39");
    assert!(!stage.has("Slow exports from storage"));
}

fn subscribed() {
    let (mut stage, app) = open("public");
    stage.click("Subscribe");
    let subscribe = |stage: &mut Stage| {
        press_last(stage, "Subscribe");
        saved(stage);
    };
    let count = |stage: &mut Stage| look(stage, &app, |board| board.subscribers.rows().len());
    subscribe(&mut stage);
    assert_eq!(count(&mut stage), 2);
    stage.click("Email");
    stage.type_text("ops@example.org");
    subscribe(&mut stage);
    assert_eq!(count(&mut stage), 2, "it is subscribed already");
    stage.click("Email");
    stage.keys("cmd-a");
    stage.type_text("you@example.org");
    subscribe(&mut stage);
    assert_eq!(count(&mut stage), 3);
    stage.click("Unsubscribe");
    saved(&mut stage);
    assert_eq!(count(&mut stage), 2);
}

fn reset() {
    let (mut stage, app) = open("incidents/incident-41");
    put(&mut stage, &app, |board| board.prefs.twelve_hour = true);
    stage.click("Resolve");
    saved(&mut stage);
    stage.update(|window, cx| {
        app.update(cx, |board, cx| tidevann_shared::Demo::reset(board, window, cx));
    });
    look(&mut stage, &app, |board| {
        assert!(board.incident("incident-41").unwrap().open());
        assert!(board.prefs.twelve_hour);
    });
}
