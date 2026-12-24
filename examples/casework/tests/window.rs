//! What an analyst does at the workbench, pressed and typed in a window.

use std::time::Duration;

use casework::Casework;
use gpui::{Bounds, Entity, Pixels, point};
use sokkel_gpui_testkit::run;
use tidevann_shared::Demo as _;
use tidevann_shared::shots::{NOW, Stage, put, stage};

struct Room {
    stage: Stage,
    app: Entity<Casework>,
}

impl Room {
    fn at(path: &str) -> Self {
        Self::sized((1280.0, 1400.0), path)
    }

    fn sized(size: (f32, f32), path: &str) -> Self {
        let (mut stage, app) = stage::<Casework>(size, false, false, NOW, path);
        stage.activate();
        Self { stage, app }
    }

    fn read<R>(&mut self, read: impl FnOnce(&Casework) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    fn page(&mut self) -> String {
        self.read(|app| app.frame.path.join("/"))
    }

    fn wait(&mut self, millis: u64) {
        self.stage.advance(Duration::from_millis(millis));
    }

    /// The last part of this name: what opened last lies over the rest.
    fn last(&mut self, name: &str) -> Bounds<Pixels> {
        let names = self.stage.names();
        let at = names.iter().rfind(|(one, _)| one == name);
        at.unwrap_or_else(|| panic!("no {name} among {names:?}")).1
    }
}

fn a_case_is_opened_once_it_has_a_name() {
    let mut room = Room::at("");
    room.stage.click("New");
    room.stage.click("Open case");
    assert!(room.read(|app| app.asked.is_some()), "refused without a name");
    room.stage.click("Name");
    room.stage.type_text("Quiet ferry");
    room.stage.click("Open case");
    let id = room.page();
    let id = id.strip_prefix("cases/").expect("the new case is shown").to_owned();
    assert_eq!(room.read(|app| app.desk.lines()[0].row.name.clone()), "Quiet ferry");
    let events = room.read(|app| app.desk.view(&id).unwrap().events.len());
    assert_eq!(events, 1, "the timeline says it was opened");
}

fn a_link_joins_two_entities() {
    let mut room = Room::at("cases/harbor/entities/silver-tern");
    let before = room.read(|app| app.desk.links.rows().len());
    room.stage.click("Link");
    room.stage.click("Relation");
    room.stage.type_text("sails with");
    let confirm = room.last("Link").center();
    room.stage.press_at(confirm, 1);
    room.read(|app| {
        assert_eq!(app.desk.links.rows().len(), before + 1);
        let link = app.desk.links.rows().iter().find(|link| link.relation == "sails with");
        assert!(link.is_some_and(|link| link.from == "silver-tern" && link.case == "harbor"));
    });
}

fn an_entity_goes_with_its_links() {
    let mut room = Room::at("cases/harbor/entities/silver-tern");
    room.stage.click("Remove the entity");
    room.stage.click("Remove");
    assert_eq!(room.page(), "cases/harbor/entities");
    room.read(|app| {
        assert!(app.desk.entities.get("silver-tern").is_none());
        assert!(app.desk.links.rows().iter().all(|link| !link.touches("silver-tern")));
        let told = app.desk.events.rows()[0].title.clone();
        assert_eq!(told, "Silver Tern removed");
    });
}

fn a_capture_is_checked_reviewed_and_cited() {
    let mut room = Room::at("cases/harbor/evidence/harbor-ais-3");
    room.stage.click("Check the hash");
    assert_eq!(room.read(|app| app.beside.checked), Some(true));
    room.stage.click("Mark reviewed");
    assert!(room.read(|app| app.desk.captures.get("harbor-ais-3").unwrap().reviewed));
    let cites = |room: &mut Room| {
        room.read(|app| {
            let finding = app.desk.findings.get("finding-1").unwrap();
            finding.evidence.iter().any(|id| id == "harbor-ais-3")
        })
    };
    let before = cites(&mut room);
    let statement = room.read(|app| app.desk.findings.get("finding-1").unwrap().statement.clone());
    room.stage.click(&statement);
    assert_eq!(cites(&mut room), !before);
}

fn a_mark_is_drawn_and_named() {
    let mut room = Room::at("cases/harbor/evidence/harbor-imagery-3");
    let marks = |room: &mut Room| room.read(|app| app.desk.captures.get("harbor-imagery-3").unwrap().marks.clone());
    let before = marks(&mut room).len();
    room.stage.click(&format!("Marks {before}"));
    room.wait(1000);
    let name = room.read(|app| app.desk.captures.get("harbor-imagery-3").unwrap().name.clone());
    let picture = room.last(&name);
    let at = |x: f32, y: f32| {
        let (size, from) = (picture.size, picture.origin);
        from + point(size.width * x, size.height * y)
    };
    room.stage.drag(at(0.02, 0.9), at(0.12, 0.98));
    room.stage.type_text("Fender");
    room.stage.keys("enter");
    let after = marks(&mut room);
    assert_eq!(after.len(), before + 1);
    let drawn = after.last().unwrap();
    assert_eq!(drawn.label.as_deref(), Some("Fender"));
    assert!((drawn.w - 0.1).abs() < 0.01 && drawn.confidence.is_none());
}

fn a_note_is_kept_once_typing_rests_and_as_it_is_left() {
    let mut room = Room::at("cases/harbor/notes/harbor-ownership");
    let body = |room: &mut Room| room.read(|app| app.desk.notes.get("harbor-ownership").unwrap().body.to_string());
    room.stage.click("Ownership chain as markdown");
    room.stage.keys("cmd-down");
    room.stage.type_text("Ask the port.");
    assert!(!body(&mut room).ends_with("Ask the port."));
    room.wait(650);
    assert!(body(&mut room).ends_with("Ask the port."));
    room.stage.type_text(" Twice.");
    room.stage.click("Search");
    assert!(body(&mut room).ends_with("Ask the port. Twice."));
    assert_eq!(room.page(), "search");
}

fn the_collectors_run_and_rest() {
    let mut room = Room::at("cases/harbor/sources");
    let runs = |room: &mut Room| room.read(|app| app.desk.sources.rows().iter().map(|one| one.runs).sum::<usize>());
    // the clock of a test stands still until it is set
    let tick = |room: &mut Room, second: i64| {
        let app = room.app.clone();
        room.stage.update(|window, cx| {
            sokkel_gpui::set_now(Some(NOW + second * 1000), cx);
            app.update(cx, |app, cx| app.tick(window, cx));
        });
    };
    let before = runs(&mut room);
    for second in 0..=70 {
        tick(&mut room, second);
    }
    assert_eq!(runs(&mut room), before + 3, "at 5, 35 and 65 seconds");
    put(&mut room.stage, &room.app, |app| app.prefs.collecting = false);
    tick(&mut room, 200);
    assert_eq!(runs(&mut room), before + 3);
}

fn the_address_follows_the_words_searched() {
    let mut room = Room::at("search");
    room.stage.click("Search every case");
    room.stage.type_text("tern");
    assert_eq!(room.page(), "search/tern");
    room.wait(1000);
    room.stage.click("Silver Tern");
    assert_eq!(room.page(), "cases/harbor/entities/silver-tern");
}

fn a_place_that_is_not_there_says_so() {
    for path in ["cases/none", "cases/harbor/none", "cases/harbor/graph/extra", "none"] {
        let mut room = Room::sized((1280.0, 800.0), path);
        room.stage.click("Go home");
        assert_eq!(room.page(), "cases");
    }
}

fn main() {
    run(&[
        (
            "a case is opened once it has a name",
            a_case_is_opened_once_it_has_a_name,
        ),
        ("a link joins two entities", a_link_joins_two_entities),
        ("an entity goes with its links", an_entity_goes_with_its_links),
        (
            "a capture is checked reviewed and cited",
            a_capture_is_checked_reviewed_and_cited,
        ),
        ("a mark is drawn and named", a_mark_is_drawn_and_named),
        (
            "a note is kept once typing rests and as it is left",
            a_note_is_kept_once_typing_rests_and_as_it_is_left,
        ),
        ("the collectors run and rest", the_collectors_run_and_rest),
        (
            "the address follows the words searched",
            the_address_follows_the_words_searched,
        ),
        ("a place that is not there says so", a_place_that_is_not_there_says_so),
    ]);
}
