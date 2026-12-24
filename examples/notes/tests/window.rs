//! What a reader does with their notes, pressed and typed in a window.

use std::ops::Range;
use std::time::Duration;

use gpui::{Bounds, Entity, Modifiers, Pixels, point, px};
use notes::Notes;
use notes::backend::{Asking, SAVE_AFTER};
use notes::model::Order;
use sokkel_gpui_testkit::run;
use tidevann_shared::shots::{NOW, Stage, put, stage};

/// Where the window's parts stand, from left to right: the same name may stand in each.
const TREE: Range<f32> = 0.0..235.0;
const PAGE: Range<f32> = 236.0..925.0;
const PANEL: Range<f32> = 926.0..1280.0;

struct Vault {
    stage: Stage,
    app: Entity<Notes>,
}

impl Vault {
    fn at(path: &str) -> Self {
        let (mut stage, app) = stage::<Notes>((1280.0, 800.0), false, false, NOW, path);
        stage.activate();
        Self { stage, app }
    }

    fn read<R>(&mut self, read: impl FnOnce(&Notes) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    fn body(&mut self, id: &str) -> String {
        self.read(|app| app.backend.body_of(id))
    }

    fn page(&mut self) -> String {
        self.read(|app| app.frame.path.join("/"))
    }

    /// Where the first part of this name stands in one part of the window.
    fn find(&mut self, name: &str, within: Range<f32>) -> Bounds<Pixels> {
        let names = self.stage.names();
        let named = names
            .iter()
            .find(|(one, at)| one == name && within.contains(&f32::from(at.origin.x)));
        named.unwrap_or_else(|| panic!("no {name} there among {names:?}")).1
    }

    fn press(&mut self, name: &str, within: Range<f32>) {
        let at = self.find(name, within).center();
        self.stage.press_at(at, 1);
    }

    /// Puts the caret on a line of its own at the end of the note shown.
    fn write_in(&mut self, title: &str) {
        self.stage.click(&format!("{title} as markdown"));
        self.stage.keys("cmd-down enter");
    }
}

fn typing_is_saved_once_it_stops() {
    let mut vault = Vault::at("note/nightly-export");
    vault.write_in("nightly-export");
    vault.stage.type_text("Blåbær på øya");
    assert!(vault.body("nightly-export").ends_with("Blåbær på øya"));
    assert!(vault.read(|app| app.backend.is_drafted()));
    vault.stage.advance(Duration::from_millis(SAVE_AFTER + 50));
    assert!(!vault.read(|app| app.backend.is_drafted()));

    vault.stage.type_text("!");
    vault.stage.keys("cmd-s");
    assert!(!vault.read(|app| app.backend.is_drafted()), "saved at once");
}

fn each_tab_keeps_its_undo() {
    let mut vault = Vault::at("note/nightly-export");
    let before = vault.body("nightly-export");
    vault.write_in("nightly-export");
    vault.stage.type_text("Ærlig talt");
    vault.stage.keys("cmd-s");
    vault.press("Retry a run", PAGE);
    assert_eq!(vault.page(), "note/retry");
    vault.press("nightly-export", PAGE);
    assert_eq!(vault.page(), "note/nightly-export");
    vault.stage.click("nightly-export as markdown");
    vault.stage.keys("cmd-z cmd-z cmd-z cmd-z");
    assert_eq!(vault.body("nightly-export"), before);
    vault.stage.keys("cmd-shift-z cmd-shift-z cmd-shift-z cmd-shift-z");
    assert!(vault.body("nightly-export").ends_with("Ærlig talt"));
}

fn a_link_is_offered_written_and_followed() {
    let mut vault = Vault::at("note/nightly-export");
    vault.write_in("nightly-export");
    vault.stage.type_text("Se [[harb");
    vault.stage.keys("enter");
    vault.stage.type_text("]] nå");
    assert!(vault.body("nightly-export").ends_with("Se [[harbor]] nå"));
    vault.press("harbor", PAGE);
    assert_eq!(vault.page(), "note/harbor");
}

fn a_link_in_the_editor_is_followed_with_the_key_held() {
    let mut vault = Vault::at("note/nightly-export");
    // `[[worker]]` begins the fourth line
    let editor = vault.stage.find("nightly-export as markdown").origin;
    let at = editor + point(px(50.0), px(92.0));
    vault.stage.press_at(at, 1);
    assert_eq!(vault.page(), "note/nightly-export");
    let held = vault.stage.update(|_, cx| Modifiers::secondary_key(cx));
    vault.stage.press_with(at, held);
    assert_eq!(vault.page(), "note/worker");
}

fn a_note_not_made_yet_is_asked_for_and_made() {
    let mut vault = Vault::at("note/restore");
    vault.press("Export retention", PAGE);
    assert_eq!(vault.page(), "note/restore");
    vault.stage.click("Make note");
    assert_eq!(vault.read(|app| app.note().unwrap().title.clone()), "Export retention");
    assert_eq!(vault.read(|app| app.beside()), Some("runbooks".to_owned()));
}

fn a_new_name_goes_into_every_link() {
    let mut vault = Vault::at("note/nightly-export");
    vault.stage.click("Edit Name");
    vault.stage.keys("cmd-a");
    vault.stage.type_text("send-digest");
    vault.stage.keys("enter");
    let title = |app: &Notes| app.vault().note("nightly-export").unwrap().title.clone();
    assert_eq!(vault.read(title), "nightly-export", "another note has the name");
    vault.stage.keys("cmd-a");
    vault.stage.type_text("Nattens eksport");
    vault.stage.keys("enter");
    assert_eq!(vault.read(title), "Nattens eksport");
    assert!(vault.body("larkspur").contains("[[Nattens eksport]]"));
}

fn a_name_the_vault_refuses_stays_in_the_tree() {
    let mut vault = Vault::at("notes");
    vault.press("sync-inventory", TREE);
    vault.stage.keys("f2 cmd-a");
    vault.stage.type_text("send-digest");
    vault.stage.keys("enter");
    let title = |app: &Notes| app.vault().note("sync-inventory").unwrap().title.clone();
    assert_eq!(vault.read(title), "sync-inventory");
    vault.stage.type_text("-2");
    vault.stage.keys("enter");
    assert_eq!(vault.read(title), "send-digest-2");
}

fn a_mention_is_made_a_link() {
    let mut vault = Vault::at("note/nightly-export");
    vault.press("Link", PANEL);
    assert!(
        vault
            .body("daily-2026-11-17")
            .contains("the failed [[nightly-export]] from")
    );
}

fn the_outline_goes_to_a_heading_as_often_as_it_is_pressed() {
    let mut vault = Vault::at("note/nightly-export");
    let long = format!(
        "# Top\n\n{}## Fjæra\n\n[[harbor]]\n\n{}",
        "En linje.\n\n".repeat(60),
        "Mer.\n\n".repeat(60)
    );
    put(&mut vault.stage, &vault.app.clone(), |app| {
        app.backend.edit("nightly-export", &long);
        app.panel_tab = "outline".into();
    });
    let scrolled = |vault: &mut Vault| {
        vault.press("Fjæra", PANEL);
        vault.stage.advance(Duration::from_secs(1));
        f32::from(vault.find("harbor", PAGE).origin.y)
    };
    let first = scrolled(&mut vault);
    assert!((123.0..300.0).contains(&first), "{first}");
    vault.stage.scroll(
        point(px(750.0), px(400.0)),
        point(px(0.0), px(900.0)),
        Modifiers::default(),
    );
    assert_eq!(scrolled(&mut vault), first);
}

fn a_note_deleted_shows_the_tab_beside_it() {
    let mut vault = Vault::at("note/nightly-export");
    vault.stage.click("More");
    vault.stage.click("Delete");
    vault.stage.click("Delete");
    assert!(vault.read(|app| app.vault().note("nightly-export").is_none()));
    assert_eq!(vault.page(), "note/retry");
}

fn a_day_is_started_from_its_template_and_opened_again() {
    let mut vault = Vault::at("daily");
    vault.stage.click("Start today's note");
    let page = vault.page();
    let id = page.strip_prefix("note/").unwrap().to_owned();
    assert!(vault.body(&id).starts_with("# 2026-11-18\n\n## Plan"));
    vault.stage.keys("cmd-shift-d");
    assert_eq!(vault.page(), page);
}

fn a_note_goes_into_the_folder_it_is_dropped_on() {
    let mut vault = Vault::at("notes");
    let from = vault.find("Move import-orders", PAGE).center();
    let to = vault.find("Meetings", TREE).center();
    vault.stage.drag(from, to);
    let folder = |app: &Notes| app.vault().note("import-orders").unwrap().folder.clone();
    assert_eq!(vault.read(folder), Some("meetings".to_owned()));
}

fn a_row_is_put_in_order_by_its_keys() {
    let mut vault = Vault::at("folder/jobs");
    let first = |app: &Notes| {
        let (vault, prefs) = (app.vault(), &app.backend.prefs);
        assert_eq!(prefs.order, Order::Manual);
        let inside = notes::vault::notes_in_order(vault, Some("jobs"), prefs.order, None);
        inside[0].id.clone()
    };
    assert_eq!(vault.read(first), "import-orders");
    let from = vault.find("Move nightly-export", PAGE).center();
    let to = vault.find("Move import-orders", PAGE).center();
    vault.stage.drag(from, point(to.x, to.y - px(10.0)));
    assert_eq!(vault.read(first), "nightly-export");
}

fn a_note_is_made_by_a_name_no_note_has() {
    let mut vault = Vault::at("note/nightly-export");
    vault.stage.keys("cmd-o");
    vault.stage.type_text("Brønnøysund");
    vault.stage.advance(Duration::from_secs(1));
    vault.stage.keys("enter");
    assert_eq!(vault.read(|app| app.note().unwrap().title.clone()), "Brønnøysund");
    assert_eq!(vault.read(|app| app.beside()), Some("jobs".to_owned()));
    assert!(!vault.read(|app| app.switching));
}

fn what_is_searched_for_stands_in_the_address() {
    let mut vault = Vault::at("search");
    vault.stage.click("Search the vault");
    vault.stage.type_text("retry");
    assert_eq!(vault.page(), "search/retry");
    vault.press("Retry a run", PAGE);
    assert_eq!(vault.page(), "note/retry");
}

fn enter_answers_a_name_asked_for() {
    let mut vault = Vault::at("notes");
    vault.stage.click("New folder");
    vault.stage.keys("cmd-a");
    vault.stage.type_text("Årsmøter");
    vault.stage.keys("enter");
    assert!(vault.read(|app| app.question.is_none()));
    assert!(vault.read(|app| app.vault().folders.iter().any(|folder| folder.name == "Årsmøter")));
    let app = vault.app.clone();
    vault.stage.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.ask(Asking::MoveFolder { id: "jobs".into() }, window, cx)
        });
    });
    assert!(vault.stage.has("Move"));
}

pub fn main() {
    run(&[
        ("typing is saved", typing_is_saved_once_it_stops),
        ("each tab keeps its undo", each_tab_keeps_its_undo),
        ("a link is offered", a_link_is_offered_written_and_followed),
        (
            "a link in the editor",
            a_link_in_the_editor_is_followed_with_the_key_held,
        ),
        ("a note not made yet", a_note_not_made_yet_is_asked_for_and_made),
        ("a new name", a_new_name_goes_into_every_link),
        ("a refused name", a_name_the_vault_refuses_stays_in_the_tree),
        ("a mention", a_mention_is_made_a_link),
        ("the outline", the_outline_goes_to_a_heading_as_often_as_it_is_pressed),
        ("a deleted note", a_note_deleted_shows_the_tab_beside_it),
        ("a day", a_day_is_started_from_its_template_and_opened_again),
        ("a dropped note", a_note_goes_into_the_folder_it_is_dropped_on),
        ("a moved row", a_row_is_put_in_order_by_its_keys),
        ("a made note", a_note_is_made_by_a_name_no_note_has),
        ("a search", what_is_searched_for_stands_in_the_address),
        ("enter answers", enter_answers_a_name_asked_for),
    ]);
}
