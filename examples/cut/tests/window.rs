//! What someone does who cuts an edit, pressed and typed in a window. The sound is played to
//! nobody, and no save dialog is opened.

use std::time::Duration;

use cut::model::{ExportSize, TrackKind};
use cut::{Asking, Cut};
use gpui::{Bounds, Entity, Pixels, Point, point, px};
use serde_json::{Value, json};
use sokkel_gpui_media::TrackChange;
use sokkel_gpui_testkit::{Stage, run};
use tidevann_shared::Demo as _;
use tidevann_shared::backend::Saving;
use tidevann_shared::shots::{NOW, put, stage};

struct Room {
    stage: Stage,
    app: Entity<Cut>,
}

/// A clip as a test asks after it: its id, its track, its start and its length.
type Laid = (String, String, f64, f64);

impl Room {
    fn at(path: &str) -> Self {
        let (mut stage, app) = stage::<Cut>((1440.0, 1900.0), false, false, NOW, path);
        stage.activate();
        Self { stage, app }
    }

    fn read<R>(&mut self, read: impl FnOnce(&Cut) -> R) -> R {
        let app = self.app.clone();
        self.stage.update(|_, cx| read(app.read(cx)))
    }

    fn go(&mut self, path: &str) {
        put(&mut self.stage, &self.app, |app| app.go(path));
    }

    fn page(&mut self) -> String {
        self.read(|app| app.frame.path.join("/"))
    }

    /// Lets the clock run on: the timers, the playhead and the moment it is.
    fn wait(&mut self, millis: u64) {
        self.stage
            .update(|_, cx| sokkel_gpui::set_now(Some(sokkel_gpui::now(cx) + millis as i64), cx));
        self.stage.advance(Duration::from_millis(millis));
    }

    fn clips(&mut self) -> Vec<Laid> {
        self.read(|app| {
            let clips = app.editor.as_ref().expect("a project is open").edit().clips.iter();
            let laid = clips.map(|clip| (clip.id.to_string(), clip.track.to_string(), clip.start, clip.duration));
            laid.collect()
        })
    }

    fn clip(&mut self, id: &str) -> Option<Laid> {
        self.clips().into_iter().find(|clip| clip.0 == id)
    }

    fn selected(&mut self) -> Vec<String> {
        self.read(|app| {
            let editor = app.editor.as_ref().expect("a project is open");
            editor.selected.iter().map(ToString::to_string).collect()
        })
    }

    fn playhead(&mut self) -> f64 {
        self.read(|app| app.editor.as_ref().expect("a project is open").playback.playhead)
    }

    fn rate(&mut self) -> f64 {
        self.read(|app| app.editor.as_ref().expect("a project is open").playback.rate)
    }

    /// How fast it plays, as it is written beside the transport.
    fn speed(&mut self) -> Option<String> {
        self.read(|app| app.editor.as_ref().expect("a project is open").playback.speed())
    }

    /// How many frames the export under way has painted.
    fn frames(&mut self) -> Option<usize> {
        self.read(|app| {
            let export = app.editor.as_ref().and_then(|editor| editor.export.as_ref());
            export
                .and_then(|export| export.progress())
                .map(|progress| progress.frames)
        })
    }

    /// Whether a note was told since this was last asked.
    fn heard(&mut self, note: &str) -> bool {
        self.stage.heard().iter().any(|heard| heard.contains(note))
    }

    fn seek(&mut self, to: f64) {
        put(&mut self.stage, &self.app, |app| {
            let editor = app.editor.as_mut().expect("a project is open");
            editor.playback.seek(to, 0.0);
        });
    }

    /// The place of the last part of this name, which lies over the rest. A clip on the timeline is
    /// named with its times, after a comma.
    fn last(&mut self, name: &str) -> Bounds<Pixels> {
        let names = self.stage.names();
        let named = |one: &str| one == name || name.ends_with(',') && one.starts_with(name);
        let found = names.iter().rfind(|(one, _)| named(one));
        found.unwrap_or_else(|| panic!("no {name} among {names:?}")).1
    }

    fn click_last(&mut self, start: &str) {
        let at = self.last(start).center();
        self.stage.press_at(at, 1);
    }
}

fn a_project_is_made_renamed_copied_and_deleted() {
    let mut room = Room::at("projects");
    room.stage.click("New");
    room.stage.type_text("harbor MORNING");
    room.stage.keys("enter");
    assert!(
        room.read(|app| app.asking == Some(Asking::New)),
        "a name in use is refused"
    );
    room.stage.keys("cmd-a");
    room.stage.type_text("Ferry crossing");
    room.stage.keys("enter");
    assert_eq!(room.page(), "p/projects-new-1");
    assert!(room.heard("Ferry crossing made"));
    assert!(room.clips().is_empty());

    room.stage.click("Rename");
    room.stage.keys("cmd-a");
    room.stage.type_text("Night ferry");
    room.click_last("Rename");
    assert!(room.read(|app| app.projects.rows()[0].name == "Night ferry"));

    room.stage.click("Duplicate");
    assert_eq!(room.page(), "p/projects-new-1", "a copy is not opened by itself");
    room.stage.click("Open");
    assert_eq!(room.page(), "p/projects-new-2");

    room.stage.click("Delete");
    let asked = Asking::Delete("projects-new-2".into());
    assert!(
        room.read(|app| app.asking == Some(asked)),
        "deleting is asked about first"
    );
    room.click_last("Delete");
    assert_eq!(room.page(), "projects");
    assert_eq!(room.read(|app| app.projects.rows().len()), 4);
}

/// The same things done as the web's answer has them, and the projects held against it after each.
fn the_projects_are_the_webs_after_each_thing_done() {
    let web: Value = serde_json::from_str(include_str!("web/data.json")).expect("JSON");
    let inputs: Value = serde_json::from_str(include_str!("web/inputs.json")).expect("JSON");
    let mut room = Room::at("projects");
    let steps = inputs["backend"].as_array().expect("steps");
    for (step, look) in steps.iter().zip(web["looks"].as_array().expect("looks")) {
        let words = |key: &str| step[key].as_str().unwrap_or_default().to_owned();
        let (what, name) = (words("do"), words("name"));
        // the web's answers come a moment after each is asked for
        let at = NOW + step["at"].as_i64().expect("at") + 150;
        let app = room.app.clone();
        room.stage.update(|window, cx| {
            sokkel_gpui::set_now(Some(at), cx);
            app.update(cx, |app, cx| {
                let rows = app.projects.rows();
                let id = rows.iter().find(|row| row.name == name).map(|row| row.id.clone());
                let typed = match what.as_str() {
                    "create" => Some((Asking::New, name)),
                    "rename" => id.clone().map(|id| (Asking::Rename(id), words("to"))),
                    _ => None,
                };
                if let Some((asking, typed)) = typed {
                    app.ask(asking, window, cx);
                    app.name.update(cx, |input, cx| input.set_value(typed, window, cx));
                    app.name_it(window, cx);
                }
                match (what.as_str(), id) {
                    ("duplicate", Some(id)) => app.duplicate(&id, window, cx),
                    ("delete", Some(id)) => app.delete(&id, window, cx),
                    ("save", Some(id)) => app.go(&format!("p/{id}")),
                    ("prefs", _) => {
                        (app.prefs.snap, app.prefs.export_size) = (false, ExportSize::P720);
                        app.prefs_changed(cx);
                    }
                    _ => {}
                }
            });
        });
        if what == "save" {
            put(&mut room.stage, &room.app, |app| app.select(vec!["larkspur-v1".into()]));
            room.stage.click("Ripple delete");
            room.go("projects");
        }
        room.stage.settle();
        let (ours, prefs) = room.read(|app| {
            let rows = serde_json::to_value(app.projects.rows()).expect("JSON");
            (rows, serde_json::to_value(&app.prefs).expect("JSON"))
        });
        if !look["projects"].is_null() {
            assert_eq!(plain(&ours), plain(&look["projects"]), "after {step}");
        }
        if let Some(web) = look["prefs"].get(0) {
            for (key, value) in prefs.as_object().expect("preferences") {
                assert_eq!(value.as_f64(), web[key].as_f64(), "{key}");
                assert_eq!(value.as_str(), web[key].as_str(), "{key}");
                assert_eq!(value.as_bool(), web[key].as_bool(), "{key}");
            }
        }
    }
}

/// Projects without what differs by design: the ids made here, and a switch the web writes as off.
fn plain(projects: &Value) -> Vec<Value> {
    let number = |value: &Value| json!(value.as_f64());
    let project = |project: &Value| {
        let made = project["id"].as_str().is_some_and(|id| id.starts_with("projects-"));
        let clips = project["clips"].as_array().expect("clips").iter().map(|clip| {
            let times = ["start", "duration", "inPoint", "volume"].map(|key| number(&clip[key]));
            let id = if made { &Value::Null } else { &clip["id"] };
            json!([id, clip["track"], clip["source"], clip["text"], clip["name"], times])
        });
        json!({
            "id": if made { &Value::Null } else { &project["id"] },
            "name": project["name"],
            "owner": project["owner"],
            "created": number(&project["created"]),
            "updated": number(&project["updated"]),
            "tracks": project["tracks"].as_array().map(Vec::len),
            "clips": clips.collect::<Vec<_>>(),
        })
    };
    projects.as_array().expect("projects").iter().map(project).collect()
}

fn clips_are_cut_deleted_and_brought_back_by_the_keys() {
    let mut room = Room::at("p/harbor");
    let first = room.clips();
    room.seek(3.0);
    room.stage.keys("s");
    // the title, the picture and the sound under the playhead
    assert_eq!(room.clips().len(), first.len() + 3);
    room.stage.keys("cmd-z");
    assert_eq!(room.clips(), first);
    room.stage.keys("cmd-shift-z");
    assert_eq!(room.clips().len(), first.len() + 3);
    room.stage.keys("cmd-z");

    room.click_last("Lighthouse beam,");
    assert_eq!(room.selected(), ["harbor-v2"]);
    room.stage.keys("delete");
    assert_eq!(room.clip("harbor-v2"), None);
    assert_eq!(room.clip("harbor-v3").expect("the next").2, 14.0, "a gap is left");
    assert!(room.selected().is_empty());
    room.stage.keys("cmd-z");

    room.click_last("Lighthouse beam,");
    room.stage.keys("shift-delete");
    assert_eq!(room.clip("harbor-v3").expect("the next").2, 8.0, "the gap is closed");
    room.stage.click("Undo");
    put(&mut room.stage, &room.app, |app| app.prefs.ripple_by_default = true);
    room.click_last("Lighthouse beam,");
    room.stage.keys("backspace");
    assert_eq!(room.clip("harbor-v3").expect("the next").2, 8.0);
    room.stage.click("Undo");
    assert_eq!(room.clips(), first);

    room.click_last("Lighthouse beam,");
    room.stage.keys("escape");
    assert!(room.selected().is_empty());
}

fn a_title_goes_where_there_is_room() {
    let mut room = Room::at("p/harbor");
    room.seek(2.0);
    room.stage.keys("t");
    let title = room.clips().pop().expect("a title");
    assert_eq!(
        (title.1.as_str(), title.2, title.3),
        ("T1", 4.0, 4.0),
        "after the one there"
    );
    assert_eq!(room.selected(), [title.0]);
    assert!(room.stage.has("Text"));
}

fn a_source_is_placed_by_a_press_its_menu_or_a_drag() {
    let mut room = Room::at("p/harbor");
    let known = room.clips().len();
    room.seek(21.0);
    room.stage.click("Aurora over the fjord");
    let placed = room.clips().pop().expect("a clip");
    assert_eq!((placed.1.as_str(), placed.2, placed.3), ("V1", 26.0, 8.0));

    room.stage.click("More actions: Wheels on the rails");
    room.stage.click("Add at the end");
    let placed = room.clips().pop().expect("a clip");
    assert_eq!((placed.1.as_str(), placed.2), ("A1", 26.0));
    assert_eq!(room.clips().len(), known + 2);

    // onto the second track of sound, which is empty, under what the first one starts with
    let above = room.last("Surf on the breakwater,");
    let tall = room.last("High water at 06:40,").size.height + px(9.0);
    let over = point(above.origin.x + px(120.0), above.center().y + tall);
    let card = room.stage.find("Rain on the roof").center();
    room.stage.drag(card, over);
    let placed = room.clips().pop().expect("a clip");
    assert_eq!(placed.1, "A2");
    assert_eq!(room.clips().len(), known + 3);
    // a picture does not go there
    let card = room.stage.find("Tide chart").center();
    room.stage.drag(card, over);
    assert_eq!(room.clips().len(), known + 3);
}

fn nothing_lands_on_a_locked_track() {
    let mut room = Room::at("p/harbor");
    let known = room.clips();
    // the two tracks of sound are the last
    let locks = room.stage.names().into_iter().filter(|(name, _)| name == "Lock");
    let locks: Vec<_> = locks.map(|(_, at)| at.center()).collect();
    for lock in locks.into_iter().rev().take(2) {
        room.stage.press_at(lock, 1);
    }
    room.stage.click("Wheels on the rails");
    assert!(room.heard("No unlocked sound track to place it on"));
    assert_eq!(room.clips(), known);
    room.click_last("Surf on the breakwater,");
    room.stage.keys("delete");
    assert_eq!(room.clips(), known, "what is on it stays");
}

fn the_inspector_changes_the_clip_chosen() {
    let mut room = Room::at("p/harbor");
    room.click_last("Harbor morning,");
    room.stage.click("Text");
    room.stage.keys("cmd-a");
    room.stage.type_text("First light");
    let words = |app: &Cut| {
        app.editor
            .as_ref()
            .unwrap()
            .edit()
            .clip("harbor-t1")
            .unwrap()
            .text
            .clone()
    };
    assert_eq!(room.read(words).as_deref(), Some("First light"));
    room.stage.click("Undo");
    assert_eq!(
        room.read(words).as_deref(),
        Some("Harbor morning"),
        "the letters are one step"
    );
    room.stage.click("Redo");
    assert_eq!(room.read(words).as_deref(), Some("First light"));

    room.click_last("Lighthouse beam,");
    room.stage.click("Duration");
    room.stage.keys("cmd-a");
    room.stage.type_text("0:04");
    room.stage.keys("tab");
    assert_eq!(room.clip("harbor-v2").expect("the clip").3, 4.0);
    room.stage.click("In point");
    room.stage.keys("cmd-a");
    room.stage.type_text("5.5");
    room.stage.keys("tab");
    let clip = room.clip("harbor-v2").expect("the clip");
    assert_eq!((clip.2, clip.3), (8.0, 2.5), "it ends where it did in its source");
}

fn the_playhead_plays_by_the_clock() {
    let mut room = Room::at("p/harbor");
    // once for a press, however long
    room.stage.hold_key("space", 3);
    room.wait(1_500);
    assert!((room.playhead() - 1.5).abs() < 1e-3, "{}", room.playhead());
    room.stage.keys("l");
    assert_eq!(room.rate(), 2.0);
    assert_eq!(room.speed().as_deref(), Some("2x"));
    room.wait(1_000);
    assert!((room.playhead() - 3.5).abs() < 1e-3, "{}", room.playhead());
    room.stage.keys("k");
    assert_eq!(room.rate(), 0.0);
    room.stage.keys("j j");
    assert_eq!(room.speed().as_deref(), Some("-2x"));
    room.wait(5_000);
    assert_eq!((room.playhead(), room.rate()), (0.0, 0.0), "it stops at the start");

    room.stage.keys("shift-right right");
    assert!((room.playhead() - 31.0 / 30.0).abs() < 1e-9);
    room.stage.keys("end");
    assert_eq!(room.playhead(), 26.0);
    room.stage.keys("home");
    assert_eq!(room.playhead(), 0.0);

    put(&mut room.stage, &room.app, |app| app.prefs.looping = true);
    room.seek(25.5);
    room.stage.keys("space");
    room.wait(600);
    room.wait(400);
    assert!((room.playhead() - 0.4).abs() < 1e-3, "{}", room.playhead());
    room.stage.click("Pause");
    assert_eq!(room.rate(), 0.0);
    room.stage.click("Play");
    assert_eq!(room.rate(), 1.0);
}

fn an_edit_is_heard_forward_at_its_own_speed() {
    let mut room = Room::at("p/harbor");
    let loudest = |room: &mut Room| {
        let heard = room.read(|app| {
            let editor = app.editor.as_ref().expect("a project is open");
            editor.sound.output.heard(Duration::ZERO)
        });
        heard.into_iter().fold(0.0, |most: f32, sample| most.max(sample.abs()))
    };
    room.stage.keys("space");
    room.wait(3_000);
    room.wait(100);
    let whole = loudest(&mut room);
    assert!(whole > 0.01, "{whole}");
    // a change while it plays: with its tracks of sound muted nothing is left of it
    let tracks: Vec<_> = room.read(|app| {
        let edit = app.editor.as_ref().expect("a project is open").edit();
        let heard = edit.tracks.iter().filter(|track| track.kind == TrackKind::Audio);
        heard.map(|track| track.id.clone()).collect()
    });
    let mute = |room: &mut Room, on: bool| {
        put(&mut room.stage, &room.app, |app| {
            let history = &mut app.editor.as_mut().expect("a project is open").history;
            let edit = tracks.iter().fold((**history.edit()).clone(), |edit, id| {
                edit.turn_track(id, TrackChange::Muted(on))
            });
            history.apply(Some(edit), None, NOW);
        });
    };
    mute(&mut room, true);
    let at = room.playhead();
    room.wait(300);
    assert_eq!(loudest(&mut room), 0.0);
    assert!((room.playhead() - at - 0.3).abs() < 0.02, "{}", room.playhead());
    mute(&mut room, false);
    room.wait(300);
    assert!(loudest(&mut room) > 0.01);
    room.stage.click("Mute");
    room.wait(100);
    assert_eq!(loudest(&mut room), 0.0);
    room.stage.click("Unmute");
    room.wait(100);
    assert!(loudest(&mut room) > 0.01);
    room.stage.keys("l");
    room.wait(500);
    assert_eq!(loudest(&mut room), 0.0, "silent at twice its speed");
}

fn an_edit_is_saved_once_it_rests_or_is_left() {
    let mut room = Room::at("p/harbor");
    let kept = |room: &mut Room| room.read(|app| app.projects.get("harbor").expect("it").edit.clips.len());
    let known = kept(&mut room);
    room.stage.keys("t");
    room.wait(500);
    assert_eq!(kept(&mut room), known);
    room.wait(100);
    assert_eq!(kept(&mut room), known + 1);
    assert!(room.read(|app| *app.frame.saving() == Saving::Saving));
    room.wait(200);
    assert!(room.read(|app| *app.frame.saving() == Saving::Saved));
    assert_eq!(room.read(|app| app.by_updated()[0].id.clone()), "harbor");

    room.stage.keys("t");
    room.go("projects");
    assert_eq!(kept(&mut room), known + 2, "leaving saves it at once");
}

fn an_export_counts_its_frames_and_can_be_stopped() {
    let mut room = Room::at("p/harbor");
    put(&mut room.stage, &room.app, |app| {
        app.prefs.title_length = 1.0;
        app.prefs.export_size = ExportSize::P360;
    });
    room.go("projects");
    room.stage.click("New");
    room.stage.type_text("Short title");
    room.stage.keys("enter t");
    room.stage.click("Export");
    room.click_last("Export");
    assert_eq!(room.frames(), Some(0));
    room.wait(1);
    assert_eq!(room.frames(), Some(10));
    room.stage.keys("escape");
    assert_eq!(room.frames(), None);
    assert!(room.heard("Export stopped"));
    room.wait(20);
    assert!(!room.stage.has("Download"));

    room.stage.click("Export");
    room.click_last("Export");
    for _ in 0..4 {
        room.wait(1);
    }
    assert!(room.heard("short-title.mov exported"));
    assert!(room.stage.has("Download"), "it is saved only once that is pressed");
}

fn the_settings_and_a_reset() {
    let mut room = Room::at("settings/editing");
    room.stage.click("Snap");
    assert!(!room.read(|app| app.prefs.snap));
    room.go("p/harbor");
    room.stage.keys("t");
    room.go("settings/demo");
    room.stage.click("Reset");
    room.click_last("Reset");
    assert!(room.read(|app| app.prefs.snap));
    assert_eq!(room.page(), "p/harbor");
    assert_eq!(room.clips().len(), 7, "the open edit too");
    room.go("p/nowhere");
    assert!(room.read(|app| app.editor.is_none()));
}

/// The place of a clip's middle on the timeline follows a drag of it, by whole frames.
fn a_clip_is_moved_on_the_timeline() {
    let mut room = Room::at("p/harbor");
    let at: Point<Pixels> = room.last("High water at 06:40,").center();
    room.stage.drag(at, point(at.x - px(60.0), at.y));
    let clip = room.clip("harbor-t2").expect("the title");
    assert!(clip.2 < 20.0, "{clip:?}");
    assert!((clip.2 * 30.0).fract().abs() < 1e-6);
    room.stage.keys("cmd-z");
    assert_eq!(room.clip("harbor-t2").expect("the title").2, 20.0);
}

/// The editor has no rail beside it: the sidebar button folds the media. On a phone, the rail is the drawer behind the
/// menu button, and the way back to the projects.
fn the_editor_has_the_media_as_its_sidebar() {
    let mut room = Room::at("p/harbor");
    assert!(room.stage.has("Harbor morning page"), "the trail ends with the project");
    assert!(!room.stage.has("Open the navigation"));
    let folded = |room: &mut Room| room.read(|app| app.layout.left.as_ref().is_some_and(|pane| pane.folded));
    room.stage.click("Hide the sidebar");
    assert!(folded(&mut room));
    room.stage.click("Show the sidebar");
    assert!(!folded(&mut room));

    let (mut stage, app) = stage::<Cut>((390.0, 844.0), true, false, NOW, "p/harbor");
    stage.activate();
    let mut room = Room { stage, app };
    assert!(room.stage.has("Harbor morning page"));
    assert!(!room.stage.has("Hide the sidebar"));
    room.stage.click("Open the navigation");
    room.stage.click("Projects");
    assert_eq!(room.page(), "projects");
}

fn main() {
    run(&[
        (
            "a project is made, renamed, copied and deleted",
            a_project_is_made_renamed_copied_and_deleted,
        ),
        (
            "the projects are the web's after each thing done",
            the_projects_are_the_webs_after_each_thing_done,
        ),
        (
            "clips are cut, deleted and brought back by the keys",
            clips_are_cut_deleted_and_brought_back_by_the_keys,
        ),
        ("a title goes where there is room", a_title_goes_where_there_is_room),
        (
            "a source is placed by a press, its menu or a drag",
            a_source_is_placed_by_a_press_its_menu_or_a_drag,
        ),
        ("nothing lands on a locked track", nothing_lands_on_a_locked_track),
        (
            "the inspector changes the clip chosen",
            the_inspector_changes_the_clip_chosen,
        ),
        ("the playhead plays by the clock", the_playhead_plays_by_the_clock),
        (
            "an edit is heard forward at its own speed",
            an_edit_is_heard_forward_at_its_own_speed,
        ),
        (
            "an edit is saved once it rests or is left",
            an_edit_is_saved_once_it_rests_or_is_left,
        ),
        (
            "an export counts its frames and can be stopped",
            an_export_counts_its_frames_and_can_be_stopped,
        ),
        ("the settings and a reset", the_settings_and_a_reset),
        ("a clip is moved on the timeline", a_clip_is_moved_on_the_timeline),
        (
            "the editor has the media as its sidebar",
            the_editor_has_the_media_as_its_sidebar,
        ),
    ]);
}
