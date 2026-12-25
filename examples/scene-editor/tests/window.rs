//! What someone does with the scene, pressed and typed in a window.

use std::time::Duration;

use gpui::{Entity, Modifiers, Pixels, Point, point, px};
use scene_editor::SceneEditor;
use scene_editor::app::Turn;
use scene_editor::model::Thing;
use scene_editor::play::PlayState;
use sokkel_gpui::LogLevel;
use sokkel_gpui_testkit::run;
use tidevann_shared::Demo as _;
use tidevann_shared::backend::Saving;
use tidevann_shared::shots::{NOW, Stage, stage};

struct Work {
    stage: Stage,
    app: Entity<SceneEditor>,
}

impl Work {
    fn new() -> Self {
        let (mut stage, app) = stage::<SceneEditor>((1280.0, 800.0), false, false, NOW, "");
        stage.activate();
        Self { stage, app }
    }

    fn read<R>(&mut self, read: impl FnOnce(&SceneEditor) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    fn thing(&mut self, id: &str) -> Thing {
        self.read(|app| {
            let things = app.history.things().iter();
            things
                .clone()
                .find(|thing| thing.id == id)
                .cloned()
                .expect("the object is there")
        })
    }

    fn names(&mut self) -> Vec<String> {
        self.read(|app| app.history.things().iter().map(|thing| thing.name.clone()).collect())
    }

    fn selected(&mut self) -> Option<String> {
        self.read(|app| app.selected.clone())
    }

    /// How many steps back undo reaches.
    fn steps(&mut self) -> usize {
        self.read(|app| app.history.state.past.len())
    }

    fn source(&mut self, id: &str) -> String {
        self.read(|app| app.script(id).expect("the script is there").source.clone())
    }

    /// The last line of the console.
    fn said(&mut self) -> (LogLevel, String) {
        self.read(|app| {
            let line = app.lines.last().expect("the console holds a line");
            (line.level.expect("it has a level"), line.text.to_string())
        })
    }

    fn wait(&mut self, ms: u64) {
        self.stage.advance(Duration::from_millis(ms));
    }

    /// Lets the scene play `count` frames of a sixtieth of a second.
    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.wait(16);
        }
    }

    /// The middle of the part of this name in the pane that `x` falls in.
    fn within(&mut self, name: &str, from: f32, to: f32) -> Point<Pixels> {
        let names = self.stage.names();
        let mut named = names.iter().filter(|(one, _)| one == name).map(|(_, at)| at.center());
        named
            .find(|at| (from..to).contains(&f32::from(at.x)))
            .unwrap_or_else(|| panic!("no {name} there"))
    }

    /// The row of an object in the hierarchy, which stands on the left.
    fn row(&mut self, name: &str) -> Point<Pixels> {
        self.within(name, 0.0, 280.0)
    }

    fn choose(&mut self, name: &str) {
        let row = self.row(name);
        self.stage.press_at(row, 1);
    }

    fn open_asset(&mut self, name: &str) {
        self.stage.click("Project");
        let names = self.stage.names();
        let tile = names.iter().filter(|(one, _)| one == name).map(|(_, at)| at.center());
        let tile = tile.max_by(|a, b| f32::from(a.y).total_cmp(&f32::from(b.y)));
        let tile = tile.expect("the asset is there");
        self.stage.press_at(tile, 1);
        self.stage.press_at(tile, 2);
    }

    fn ask(&mut self, text: &str) -> String {
        if !self.stage.has("Send") {
            self.stage.click("Chat");
        }
        // the text stands over the button, beside it
        let send = self.stage.find("Send").center();
        self.stage.press_at(send - point(px(120.0), px(40.0)), 1);
        self.stage.type_text(text);
        self.stage.keys("enter");
        self.read(|app| match app.turns.last() {
            Some(Turn::Assistant(said, _)) => said.to_string(),
            _ => panic!("nothing was answered"),
        })
    }
}

fn an_object_is_picked_in_the_hierarchy() {
    let mut work = Work::new();
    assert_eq!(work.selected().as_deref(), Some("lighthouse"));
    work.choose("Buoy red");
    assert_eq!(work.selected().as_deref(), Some("buoy-red"));
    work.choose("Pier scene");
    assert_eq!(work.selected(), None);
    assert!(!work.stage.has("Position X"));
}

fn an_object_is_renamed_in_its_row() {
    let mut work = Work::new();
    work.choose("Skiff");
    work.stage.keys("f2");
    work.stage.keys("cmd-a");
    work.stage.type_text("  Dinghy ");
    work.stage.keys("enter");
    assert_eq!(work.thing("skiff").name, "Dinghy");
    work.stage.keys("f2");
    work.stage.keys("cmd-a");
    work.stage.keys("backspace");
    work.stage.keys("enter");
    assert_eq!(work.thing("skiff").name, "Dinghy");
    assert_eq!(work.steps(), 1);
}

fn the_eye_hides_one_object_or_all() {
    let mut work = Work::new();
    let row = work.row("Pier");
    work.stage.move_to(row);
    let eye = work
        .stage
        .names()
        .into_iter()
        .filter(|(name, _)| name.starts_with("Hide"));
    let eye = eye.map(|(_, at)| at.center()).find(|at| (at.y - row.y).abs() < px(8.0));
    work.stage.press_at(eye.expect("the row has an eye"), 1);
    assert!(!work.thing("pier").visible);
    let scene = work.row("Pier scene");
    let all = work
        .stage
        .names()
        .into_iter()
        .filter(|(name, _)| name.starts_with("Hide"));
    let all = all
        .map(|(_, at)| at.center())
        .find(|at| (at.y - scene.y).abs() < px(8.0));
    work.stage.press_at(all.expect("the scene has an eye"), 1);
    assert!(work.read(|app| app.history.things().iter().all(|thing| !thing.visible)));
    work.stage.click("Undo");
    assert!(work.thing("rock").visible && !work.thing("pier").visible);
}

fn objects_are_added_copied_and_deleted() {
    let mut work = Work::new();
    work.open_asset("Buoy");
    assert_eq!(work.names().last().map(String::as_str), Some("Buoy"));
    assert_eq!(work.said(), (LogLevel::Info, "Added Buoy".to_owned()));
    work.stage.keys("cmd-d");
    assert_eq!(work.names().last().map(String::as_str), Some("Buoy 2"));
    let copy = work.selected().expect("the copy is picked");
    assert_eq!(work.thing(&copy).position, [1.5, 0.0, 1.5]);
    work.stage.keys("delete");
    assert_eq!(work.names().len(), 8);
    assert_eq!(work.selected(), None);
    assert!(work.stage.has("Deleted Buoy 2"));
    work.stage.keys("cmd-z");
    assert_eq!(work.names().len(), 9);
    work.stage.keys("cmd-shift-z");
    assert_eq!(work.names().len(), 8);
}

/// Where the lighthouse's own handle along X is, at the camera the scene opens with.
fn handle(work: &mut Work) -> Point<Pixels> {
    let canvas = work.stage.find("3D viewport");
    // looks along the red axis from the object's foot until the pointer takes hold of something
    let foot = canvas.center();
    for x in (0..240).step_by(4) {
        for y in (-40..120).step_by(6) {
            let at = point(foot.x + px(x as f32), foot.y + px(y as f32));
            work.stage.drag(at, point(at.x + px(30.0), at.y + px(10.0)));
            if work.steps() > 0 {
                return at;
            }
        }
    }
    panic!("no handle was found");
}

fn a_drag_on_a_handle_is_one_step() {
    let mut work = Work::new();
    let was = work.thing("lighthouse");
    handle(&mut work);
    assert_ne!(work.thing("lighthouse").position, was.position);
    assert_eq!(work.steps(), 1);
    work.stage.click("Undo");
    assert_eq!(work.thing("lighthouse"), was);
}

fn a_field_changes_the_object() {
    let mut work = Work::new();
    work.stage.click("Position X");
    work.stage.keys("cmd-a");
    work.stage.type_text("12.5");
    work.stage.keys("enter");
    assert_eq!(work.thing("lighthouse").position, [12.5, 0.0, -3.0]);
    assert_eq!(work.steps(), 1);
    work.stage.click("Name");
    work.stage.keys("cmd-a");
    work.stage.type_text("Beacon");
    assert_eq!(work.thing("lighthouse").name, "Beacon");
    // what was typed in quick turn is one step, and so with the field before it
    assert_eq!(work.steps(), 1);
    work.stage.click("Undo");
    let back = work.thing("lighthouse");
    assert_eq!((back.name.as_str(), back.position[0]), ("Lighthouse", 5.0));
    work.stage.click("Visible");
    assert!(!work.thing("lighthouse").visible);
}

fn the_scene_plays_pauses_steps_and_stops() {
    let mut work = Work::new();
    work.stage.click("Play");
    assert!(!work.stage.has("Position X"));
    work.frames(30);
    let (time, turned) = work.read(|app| (app.player.time, app.shown()[0].rotation[1]));
    assert!(time > 0.3 && (turned - 40.0 * time).abs() < 0.01);
    assert_eq!(work.thing("lighthouse").rotation[1], 0.0);
    // nothing is edited while it plays
    work.stage.keys("delete");
    work.stage.keys("cmd-d");
    assert_eq!(work.names().len(), 7);
    assert_eq!(
        work.ask("move it up 2"),
        "The scene is playing. Stop it first, so the change stays."
    );
    work.stage.click("Pause");
    let paused = work.read(|app| app.player.time);
    work.frames(5);
    assert_eq!(work.read(|app| app.player.time), paused);
    work.stage.click("Step");
    let stepped = work.read(|app| app.player.time);
    assert!((stepped - paused - 1.0 / 30.0).abs() < 1e-9);
    work.stage.click("Stop");
    assert_eq!(work.read(|app| app.player.state), PlayState::Stopped);
    assert_eq!(work.said().1, "Stopped after 0.5 s; the scene is back as edited");
}

fn the_scene_plays_on_under_a_script() {
    let mut work = Work::new();
    work.open_asset("beam.lua");
    work.stage.keys("cmd-p");
    assert_eq!(work.read(|app| app.active.clone()).as_deref(), Some("scene"));
    work.open_asset("beam.lua");
    let time = work.read(|app| app.player.time);
    work.frames(10);
    assert!(work.read(|app| app.player.time) > time + 0.1);
    work.stage.keys("cmd-shift-p");
    assert_eq!(work.read(|app| app.player.state), PlayState::Stopped);
}

/// Writes at the end of the script shown.
fn write(work: &mut Work, name: &str, text: &str) {
    let area = |at: &gpui::Bounds<Pixels>| f32::from(at.size.width) * f32::from(at.size.height);
    let names = work.stage.names();
    let editor = names.iter().filter(|(one, _)| one == name).map(|(_, at)| *at);
    let editor = editor.max_by(|a, b| area(a).total_cmp(&area(b)));
    work.stage.press_at(editor.expect("the editor is shown").center(), 1);
    work.stage.keys("cmd-down");
    work.stage.type_text(text);
}

fn a_script_is_written_and_undone_as_one_step() {
    let mut work = Work::new();
    let was = work.source("beam.lua");
    work.open_asset("beam.lua");
    write(&mut work, "beam.lua", "print(1)\n");
    assert_eq!(work.source("beam.lua"), format!("{was}print(1)\n"));
    assert_eq!(work.steps(), 1);
    work.stage.click("Undo");
    assert_eq!(work.source("beam.lua"), was);
    work.stage.click("Redo");
    assert_eq!(work.source("beam.lua"), format!("{was}print(1)\n"));
    // written on after the redo, it is a step of its own
    write(&mut work, "beam.lua", "print(2)\n");
    assert_eq!(work.steps(), 2);
}

fn a_new_script_is_opened_and_named() {
    let mut work = Work::new();
    work.stage.click("Project");
    work.stage.click("New script");
    work.stage.click("New script");
    assert_eq!(work.read(|app| app.open.clone()), ["script_1.lua", "script_2.lua"]);
    assert!(work.source("script_2.lua").contains("function update(dt)"));
}

fn a_script_without_end_stops_and_says_so() {
    let mut work = Work::new();
    work.open_asset("beam.lua");
    write(&mut work, "beam.lua", "function f(n)\nf(n + 1)\nend\nf(1)\n");
    work.stage.click("Play");
    work.frames(3);
    let said = "line 10: Functions call each other too deep; not started on Lighthouse";
    assert!(work.read(|app| app.lines.iter().any(|line| line.text == said)));
    assert_eq!(work.read(|app| app.player.state), PlayState::Playing);
}

fn the_chat_changes_the_object_in_its_context() {
    let mut work = Work::new();
    let said = work.ask("make it blue and move it up 2");
    assert_eq!(
        said,
        "Painted **Lighthouse** blue.\n\nMoved **Lighthouse** up by 2 m, to 5, 2, -3."
    );
    assert_eq!(work.thing("lighthouse").position, [5.0, 2.0, -3.0]);
    assert_eq!(work.steps(), 1);
    work.stage.click("Remove Lighthouse");
    assert!(work.ask("turn 45").starts_with("Select an object"));
    assert_eq!(work.ask("add a buoy"), "Added **Buoy** at 0, 0, 0, and selected it.");
    assert!(work.read(|app| app.context().is_some_and(|thing| thing.name == "Buoy")));
}

fn the_tabs_close_and_open_again() {
    let mut work = Work::new();
    work.open_asset("sail.lua");
    work.stage.click("Play");
    work.stage.click("Close Pier scene");
    assert_eq!(
        work.read(|app| (app.player.state, app.active.clone())),
        (PlayState::Stopped, Some("sail.lua".to_owned()))
    );
    work.stage.click("Close sail.lua");
    assert!(work.stage.has("Open Pier scene"));
    work.stage.click("Open Pier scene");
    assert!(work.stage.has("3D viewport"));
}

fn the_scene_is_saved_after_a_moment() {
    let mut work = Work::new();
    work.stage.keys("delete");
    assert!(work.read(|app| app.scene.things.len() == 7));
    work.wait(650);
    assert!(work.read(|app| app.scene.things.len() == 6));
    assert!(work.read(|app| *app.frame.saving() == Saving::Saving));
    work.wait(200);
    assert!(work.read(|app| *app.frame.saving() == Saving::Saved));
}

fn what_was_changed_is_there_at_the_next_start() {
    let mut work = Work::new();
    work.stage.keys("delete");
    work.stage.click("Project");
    work.stage.click("New script");
    let kept = work.read(|app| app.kept());
    let mut next = Work::new();
    let app = next.app.clone();
    let given = kept.clone();
    next.stage
        .update(|window, cx| app.update(cx, |app, cx| app.restore(given, window, cx)));
    assert_eq!(next.names().len(), 6);
    assert!(next.read(|app| app.script("script_1.lua").is_some()));
    assert_eq!(next.said().1, "Loaded Pier scene with 6 objects");
    assert_eq!(next.steps(), 0);
    assert!(next.read(|app| app.kept() == kept));
}

fn the_settings_set_the_steps_and_the_time() {
    let mut work = Work::new();
    work.stage.click("Settings");
    work.stage.click("Move snap");
    work.stage.keys("cmd-a");
    work.stage.type_text("2");
    work.stage.keys("enter");
    assert_eq!(work.read(|app| app.prefs.snap_move), 2.0);
    work.stage.keys("cmd-a");
    // too small a step is not taken
    work.stage.type_text("0");
    work.stage.keys("enter");
    assert_eq!(work.read(|app| app.prefs.snap_move), 2.0);
    let play = work.stage.names().into_iter().filter(|(name, _)| name == "Play");
    let play = play
        .map(|(_, at)| at.center())
        .max_by(|a, b| f32::from(a.y).total_cmp(&f32::from(b.y)));
    work.stage.press_at(play.expect("the section is listed"), 1);
    work.stage.click("0.5\u{d7}");
    assert_eq!(work.read(|app| app.prefs.time_scale), 0.5);
    work.stage.keys("escape");
    work.stage.click("Step");
    assert!((work.read(|app| app.player.time) - 1.0 / 60.0).abs() < 1e-9);
}

fn an_object_is_picked_and_dropped_in_the_scene() {
    let mut work = Work::new();
    let canvas = work.stage.find("3D viewport");
    // the sky, above every object
    let sky = point(canvas.center().x - px(160.0), canvas.top() + px(20.0));
    work.stage.press_with(sky, Modifiers::default());
    assert_eq!(work.selected(), None);
    work.stage.keys("right");
    assert_eq!(work.selected().as_deref(), Some("lighthouse"));
    work.stage.keys("left");
    assert_eq!(work.selected().as_deref(), Some("rock"));
}

fn the_panes_keep_their_height() {
    let mut work = Work::new();
    for _ in 0..3 {
        work.ask("make it blue and turn 45");
    }
    // the answers scroll over the composer, which stays in its pane
    let (send, foot) = (work.stage.find("Send"), work.stage.find("Bottom pane"));
    assert!(send.bottom() < foot.top());
    let end = work.stage.find("Clear").bottom();
    for _ in 0..4 {
        work.stage.click("Step");
        work.stage.click("Stop");
    }
    assert_eq!(work.stage.find("Clear").bottom(), end);
}

fn main() {
    run(&[
        ("picked in the hierarchy", an_object_is_picked_in_the_hierarchy),
        ("renamed", an_object_is_renamed_in_its_row),
        ("hidden", the_eye_hides_one_object_or_all),
        ("added, copied, deleted", objects_are_added_copied_and_deleted),
        ("dragged", a_drag_on_a_handle_is_one_step),
        ("a field", a_field_changes_the_object),
        ("played", the_scene_plays_pauses_steps_and_stops),
        ("played under a script", the_scene_plays_on_under_a_script),
        ("a script", a_script_is_written_and_undone_as_one_step),
        ("a new script", a_new_script_is_opened_and_named),
        ("a runaway script", a_script_without_end_stops_and_says_so),
        ("the chat", the_chat_changes_the_object_in_its_context),
        ("the panes", the_panes_keep_their_height),
        ("the tabs", the_tabs_close_and_open_again),
        ("saved", the_scene_is_saved_after_a_moment),
        ("kept", what_was_changed_is_there_at_the_next_start),
        ("the settings", the_settings_set_the_steps_and_the_time),
        ("picked in the scene", an_object_is_picked_and_dropped_in_the_scene),
    ]);
}
