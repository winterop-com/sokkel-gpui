//! What a person does with their dashboards, pressed and typed in a window.

use dashboard::Dashboards;
use dashboard::model::{Metric, WidgetKind};
use gpui::Entity;
use sokkel_gpui_testkit::run;
use tidevann_shared::shots::{NOW, Stage, put, stage};

struct Home {
    stage: Stage,
    app: Entity<Dashboards>,
}

impl Home {
    fn at(path: &str) -> Self {
        let (mut stage, app) = stage::<Dashboards>((1440.0, 1500.0), false, false, NOW, path);
        stage.activate();
        Self { stage, app }
    }

    fn read<R>(&mut self, read: impl FnOnce(&Dashboards) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    fn path(&mut self) -> String {
        self.read(|app| app.frame.path.join("/"))
    }

    /// The names of the dashboards, as the rail lists them.
    fn names(&mut self) -> Vec<String> {
        self.read(|app| app.in_order().iter().map(|board| board.name.clone()).collect())
    }

    /// How many widgets the dashboard shown keeps.
    fn held(&mut self) -> usize {
        self.read(|app| app.board().map_or(0, |board| board.widgets.len()))
    }

    fn press_all(&mut self, names: &[&str]) {
        for name in names {
            self.stage.click(name);
        }
    }
}

fn a_widget_set_up_and_kept() {
    let mut home = Home::at("d/overview");
    home.press_all(&["Edit", "Configure Runs"]);
    home.stage.type_text("Waiting");
    home.stage.click("Reads");
    home.stage.keys("down down down enter");
    home.press_all(&["Apply", "Done"]);
    let first = home.read(|app| app.board().map(|board| board.widgets[0].clone()));
    let first = first.expect("the overview");
    assert_eq!(first.options.metric, Metric::Queue);
    assert_eq!(first.title(), "Waiting");
    assert!(!home.read(|app| app.edit.editing()));
}

fn a_dashboard_made_copied_and_deleted() {
    let mut home = Home::at("d/team");
    home.stage.click("New dashboard");
    home.stage.type_text("Night shift");
    home.stage.keys("enter");
    assert_eq!(home.names().last().map(String::as_str), Some("Night shift"));
    assert_eq!(home.held(), 0);
    let made = home.path();

    put(&mut home.stage, &home.app, |app| {
        tidevann_shared::Demo::go(app, "d/team")
    });
    home.press_all(&["More", "Duplicate"]);
    assert_eq!(
        home.names(),
        ["Overview", "Operations", "Team", "Team copy", "Night shift"]
    );
    assert_ne!(home.path(), made);
    let (lists, todos) = home.read(|app| {
        let widgets = app.board().map(|board| board.widgets.clone()).unwrap_or_default();
        let list = widgets.into_iter().find(|widget| widget.kind == WidgetKind::Todo);
        let list = list.expect("the copy's to-do list").id;
        let todos = app.todos.rows();
        (todos.iter().filter(|todo| todo.widget == list).count(), todos.len())
    });
    assert_eq!((lists, todos), (4, 8), "its to-dos are copied with it");

    home.press_all(&["More", "Delete", "Delete"]);
    assert_eq!(home.names(), ["Overview", "Operations", "Team", "Night shift"]);
    assert_eq!(home.read(|app| app.todos.rows().len()), 4);
    assert_eq!(home.path(), "d/overview");
}

fn a_name_in_use_is_refused() {
    let mut home = Home::at("d/overview");
    home.stage.click("New dashboard");
    home.stage.type_text("team");
    home.stage.keys("enter");
    assert!(home.read(|app| app.naming.is_some()));
    assert_eq!(home.names().len(), 3);
}

fn cancel_asks_before_it_throws_edits_away() {
    let mut home = Home::at("d/overview");
    home.press_all(&["Edit", "Cancel"]);
    assert!(!home.read(|app| app.edit.editing()), "nothing had changed");
    home.press_all(&["Edit", "Remove Runs", "Cancel"]);
    assert!(home.read(|app| app.leaving && app.edit.editing()));
    home.stage.click("Throw away");
    assert!(!home.read(|app| app.leaving || app.edit.editing()));
    assert_eq!(home.held(), 13);

    put(&mut home.stage, &home.app, |app| app.prefs.confirm_cancel = false);
    home.press_all(&["Edit", "Remove Runs", "Cancel"]);
    assert!(!home.read(|app| app.leaving || app.edit.editing()));
    home.press_all(&["Edit", "Remove Runs", "Done"]);
    assert_eq!(home.held(), 12);
    home.press_all(&["Edit", "Reset", "Done"]);
    assert_eq!(home.held(), 13);
}

fn to_dos_are_added_ticked_and_cleared() {
    let mut home = Home::at("d/team");
    home.stage.click("Add a to-do");
    home.stage.type_text("Water the ferns");
    home.stage.keys("enter");
    home.press_all(&["Water the ferns", "Clear done"]);
    let left = home.read(|app| {
        let todos = app.todos.rows().iter().map(|todo| todo.text.clone());
        todos.collect::<Vec<_>>()
    });
    assert_eq!(left.len(), 3, "the one ticked and the one done before are gone");
    assert!(!left.iter().any(|text| text == "Water the ferns"));
}

fn a_to_do_list_taken_off_takes_its_to_dos() {
    let mut home = Home::at("d/team");
    home.press_all(&["Edit", "Remove This week", "Done"]);
    assert_eq!(home.read(|app| app.todos.rows().len()), 0);
}

fn the_palette_and_the_settings() {
    let mut home = Home::at("d/overview");
    home.stage.keys("cmd-k");
    home.stage.type_text("pause live");
    home.stage.keys("enter");
    assert!(!home.read(|app| app.prefs.live));
    home.press_all(&["Settings", "12-hour"]);
    assert!(home.read(|app| app.prefs.twelve_hour));
    assert_eq!(home.path(), "d/overview", "the settings stand over the page");
}

fn main() {
    run(&[
        ("a_widget_set_up_and_kept", a_widget_set_up_and_kept),
        (
            "a_dashboard_made_copied_and_deleted",
            a_dashboard_made_copied_and_deleted,
        ),
        ("a_name_in_use_is_refused", a_name_in_use_is_refused),
        (
            "cancel_asks_before_it_throws_edits_away",
            cancel_asks_before_it_throws_edits_away,
        ),
        (
            "to_dos_are_added_ticked_and_cleared",
            to_dos_are_added_ticked_and_cleared,
        ),
        (
            "a_to_do_list_taken_off_takes_its_to_dos",
            a_to_do_list_taken_off_takes_its_to_dos,
        ),
        ("the_palette_and_the_settings", the_palette_and_the_settings),
    ]);
}
