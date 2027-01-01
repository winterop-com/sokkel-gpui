//! The editor's state and what a person does to it.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, Context, Entity, SharedString, Subscription, Task, Window, prelude::*};
use serde::{Deserialize, Serialize};
use sokkel_gpui::plugins::register_plugins;
use sokkel_gpui::{
    CodeEditorEvent, CodeEditorState, ComposerState, LogLevel, LogLine, SchemaFormEvent, SchemaFormState, Toast, now,
    zone,
};
use sokkel_gpui_dock::{DockLayoutInput, DockPaneInput};
use sokkel_gpui_scene::{SceneHandle, SceneTool, SceneTransform};
use tidevann_shared::backend::Collection;
use tidevann_shared::{Demo, Frame};

use crate::assistant::{Answer, answer_all};
use crate::console::{line, stamp};
use crate::history::{SceneHistory, Sources, patch_thing};
use crate::inspector::{patched, thing_schema, value_of};
use crate::lua_language::lua_plugin;
use crate::model::{Ids, PrefabId, Prefs, Scene, Script, Thing, copy_of, round_vector, thing_of};
use crate::play::{PlayState, Player};
use crate::seed::{seed_scenes, seed_scripts};

pub type Hand = tidevann_shared::Hand<SceneEditor>;

/// The id of the scene's own tab, and of its row in the hierarchy.
pub const SCENE: &str = "scene";

/// How long the scene waits after the last change before it is saved.
const SAVE_AFTER: Duration = Duration::from_millis(600);

/// How many lines the console holds.
const LINES: usize = 2000;

const NEW_SCRIPT: &str = "-- Runs on every object that has this script while the scene plays.
local speed = 30 -- degrees a second

function update(dt)
  self.rotation.y = self.rotation.y + speed * dt
end
";

/// One turn of the chat.
#[derive(Clone, Debug, PartialEq)]
pub enum Turn {
    Person(SharedString),
    /// What the assistant said, and when.
    Assistant(SharedString, SharedString),
}

/// What stays between starts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    scene: Option<Scene>,
    scripts: Option<Vec<Script>>,
    prefs: Prefs,
    layout: Option<DockLayoutInput>,
}

/// The selected object's fields, while they are shown.
pub struct ThingForm {
    id: String,
    pub state: Entity<SchemaFormState>,
    _heard: Subscription,
}

/// The script shown in the editor.
pub struct OpenScript {
    id: String,
    pub state: Entity<CodeEditorState>,
    _heard: Subscription,
}

pub struct SceneEditor {
    pub frame: Frame,
    /// The scene as it was saved last; its objects as they are now are the history's.
    pub scene: Scene,
    pub scripts: Collection<Script>,
    pub prefs: Prefs,
    pub history: SceneHistory,
    pub player: Player,
    pub canvas: SceneHandle,
    pub selected: Option<String>,
    pub tool: SceneTool,
    pub snap: bool,
    /// Whether the scene has a tab.
    pub scene_open: bool,
    /// The scripts with a tab, in the order they were opened.
    pub open: Vec<String>,
    /// The tab shown: [`SCENE`], a script's id, or none.
    pub active: Option<String>,
    pub layout: DockLayoutInput,
    pub lines: Rc<Vec<LogLine>>,
    pub hidden_levels: Vec<LogLevel>,
    pub collapse: bool,
    pub turns: Vec<Turn>,
    pub composer: Entity<ComposerState>,
    /// The object taken out of the chat's context, until another is selected.
    pub dropped: Option<String>,
    pub form: Option<ThingForm>,
    pub editor: Option<OpenScript>,
    ids: Ids,
    began: Instant,
    saving: Option<Task<()>>,
}

/// The panels around the documents.
pub const PANELS: [&str; 5] = ["hierarchy", "chat", "inspector", "project", "console"];

fn starting_layout() -> DockLayoutInput {
    DockLayoutInput {
        left: Some(DockPaneInput::with(["hierarchy", "chat"]).active("hierarchy")),
        right: Some(DockPaneInput::with(["inspector"]).size(340.0)),
        bottom: Some(DockPaneInput::with(["project", "console"]).active("console")),
        ..Default::default()
    }
}

impl Demo for SceneEditor {
    const NAME: &'static str = "scene-editor";
    const THEMES: &'static [&'static str] = &["tidevann", "paper", "contrast", "ocean"];
    type Kept = Kept;

    fn init(cx: &mut App) {
        register_plugins(cx, [lua_plugin()]);
    }

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut app = Self {
            frame: Frame::new("editing", window, cx),
            scene: seed_scenes().remove(0),
            scripts: Collection::new("scripts", seed_scripts()),
            prefs: Prefs::default(),
            history: SceneHistory::new(Vec::new()),
            player: Player::default(),
            canvas: SceneHandle::default(),
            selected: Some("lighthouse".to_owned()),
            tool: SceneTool::Move,
            snap: false,
            scene_open: true,
            open: Vec::new(),
            active: Some(SCENE.to_owned()),
            layout: starting_layout(),
            lines: Rc::default(),
            hidden_levels: vec![LogLevel::Debug],
            collapse: true,
            turns: Vec::new(),
            composer: cx.new(|cx| ComposerState::new(window, cx)),
            dropped: None,
            form: None,
            editor: None,
            ids: Ids::new(now(cx)),
            began: cx.background_executor().now(),
            saving: None,
        };
        app.load(cx);
        app
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn kept(&self) -> Kept {
        let scene = Scene {
            things: self.history.things().to_vec(),
            ..self.scene.clone()
        };
        Kept {
            scene: (scene != seed_scenes()[0]).then_some(scene),
            scripts: self.scripts.kept(),
            prefs: self.prefs.clone(),
            layout: (self.layout != starting_layout()).then(|| self.layout.clone()),
        }
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, cx: &mut Context<Self>) {
        self.scripts.restore(kept.scripts);
        self.prefs = kept.prefs;
        self.layout = kept.layout.unwrap_or_else(starting_layout);
        if let Some(scene) = kept.scene {
            self.scene = scene;
        }
        self.load(cx);
    }

    fn reset_section(&mut self, section: &str, cx: &mut Context<Self>) {
        let first = Prefs::default();
        let prefs = match section {
            "editing" => Prefs {
                time_scale: self.prefs.time_scale,
                ..first
            },
            "play" => Prefs {
                time_scale: first.time_scale,
                ..self.prefs.clone()
            },
            _ => return,
        };
        self.set_prefs(cx, |now| *now = prefs);
    }
}

impl SceneEditor {
    /// Starts the history and the console anew with the scene.
    fn load(&mut self, cx: &App) {
        self.history = SceneHistory::new(self.scene.things.clone());
        let loaded = format!("Loaded {} with {} objects", self.scene.name, self.scene.things.len());
        self.lines = Rc::new(vec![line(LogLevel::Info, "scene", loaded, &self.stamp(cx))]);
    }

    fn stamp(&self, cx: &App) -> String {
        stamp(now(cx), &zone(cx))
    }

    /// Milliseconds since the editor started, for what counts as one step of undo.
    fn clock(&self, cx: &App) -> i64 {
        (cx.background_executor().now() - self.began).as_millis() as i64
    }

    pub fn log(&mut self, more: Vec<LogLine>) {
        if more.is_empty() {
            return;
        }
        let lines = Rc::make_mut(&mut self.lines);
        lines.extend(more);
        lines.drain(..lines.len().saturating_sub(LINES));
    }

    /// The objects as they show: as play has moved them, or as edited.
    pub fn shown(&self) -> &[Thing] {
        self.player.posed.as_deref().unwrap_or(self.history.things())
    }

    pub fn selected_thing(&self) -> Option<&Thing> {
        let id = self.selected.as_ref()?;
        self.shown().iter().find(|thing| &thing.id == id)
    }

    fn thing(&self, id: &str) -> Option<&Thing> {
        self.history.things().iter().find(|thing| thing.id == id)
    }

    pub fn script(&self, id: &str) -> Option<&Script> {
        self.scripts.get(id)
    }

    /// The script whose tab is shown.
    pub fn active_script(&self) -> Option<&Script> {
        self.active.as_deref().and_then(|id| self.script(id))
    }

    pub fn set_prefs(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Prefs)) {
        change(&mut self.prefs);
        self.frame.follow(Ok(()), cx);
    }

    /// What follows a change, an undo or a redo: the scripts it changed are saved, a selection whose
    /// object went is dropped, and the scene is saved a moment after its last change.
    fn changed(&mut self, sources: Sources, cx: &mut Context<Self>) {
        for (id, source) in sources {
            let saved = self.scripts.update(&id, |script| script.source = source);
            self.frame.follow(saved, cx);
        }
        if self.selected.as_ref().is_some_and(|id| self.thing(id).is_none()) {
            self.selected = None;
        }
        self.saving = (self.history.things() != self.scene.things).then(|| {
            cx.spawn(async move |app, cx| {
                cx.background_executor().timer(SAVE_AFTER).await;
                app.update(cx, |app, cx| {
                    app.scene.things = app.history.things().to_vec();
                    app.frame.follow(Ok(()), cx);
                    cx.notify();
                })
                .ok();
            })
        });
        cx.notify();
    }

    /// Changes the objects, unless the scene plays; changes made in quick turn under one `merge` are
    /// one step of undo.
    fn apply(&mut self, next: Vec<Thing>, merge: Option<&str>, cx: &mut Context<Self>) {
        if self.player.playing() {
            return;
        }
        let at = self.clock(cx);
        let changed = self.history.apply(Some(next), merge, at);
        self.changed(changed, cx);
    }

    pub fn patch(&mut self, id: &str, merge: Option<&str>, change: impl Fn(&mut Thing), cx: &mut Context<Self>) {
        let next = patch_thing(self.history.things(), id, change);
        self.apply(next, merge, cx);
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) {
        let changed = self.history.undo();
        self.changed(changed, cx);
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) {
        let changed = self.history.redo();
        self.changed(changed, cx);
    }

    fn with(&mut self, thing: Thing, cx: &mut Context<Self>) {
        self.selected = Some(thing.id.clone());
        let mut next = self.history.things().to_vec();
        next.push(thing);
        self.apply(next, None, cx);
    }

    pub fn add(&mut self, prefab: PrefabId, cx: &mut Context<Self>) {
        if self.player.playing() {
            return;
        }
        self.ids.now = now(cx);
        let made = thing_of(prefab, self.history.things(), [0.0; 3], &mut self.ids);
        let said = format!("Added {}", made.name);
        self.with(made, cx);
        self.open_scene();
        self.log(vec![line(LogLevel::Info, "editor", said, &self.stamp(cx))]);
    }

    pub fn duplicate(&mut self, id: &str, cx: &mut Context<Self>) {
        self.ids.now = now(cx);
        let Some(thing) = self.thing(id).cloned().filter(|_| !self.player.playing()) else {
            return;
        };
        let copy = copy_of(&thing, self.history.things(), &mut self.ids);
        self.with(copy, cx);
    }

    pub fn remove(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(thing) = self.thing(id).cloned().filter(|_| !self.player.playing()) else {
            return;
        };
        let next = self.history.things().iter().filter(|one| one.id != id);
        self.apply(next.cloned().collect(), None, cx);
        Toast::new(format!("Deleted {}", thing.name))
            .description("Undo brings it back.")
            .show(window, cx);
    }

    /// Selects an object and turns the camera to it.
    pub fn frame_on(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = Some(id.to_owned());
        let canvas = self.canvas.clone();
        window.on_next_frame(move |_, cx| canvas.frame(cx));
        cx.notify();
    }

    pub fn show_all(&mut self, visible: bool, cx: &mut Context<Self>) {
        let mut next = self.history.things().to_vec();
        for thing in &mut next {
            thing.visible = visible;
        }
        self.apply(next, None, cx);
    }

    /// An object as a handle has it: a drag's frames and its end are one step of undo.
    pub fn transform(&mut self, id: &str, to: &SceneTransform, cx: &mut Context<Self>) {
        let vector = |vector: [f32; 3]| round_vector(vector.map(f64::from));
        let to = (vector(to.position), vector(to.rotation), vector(to.scale));
        let change = move |thing: &mut Thing| (thing.position, thing.rotation, thing.scale) = to;
        self.patch(id, Some(&format!("drag:{id}")), change, cx);
    }

    /// The new name, trimmed; a blank one leaves the old.
    pub fn rename(&mut self, id: &str, name: &str, cx: &mut Context<Self>) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if id == SCENE {
            self.scene.name = name.to_owned();
            self.frame.follow(Ok(()), cx);
        } else {
            self.patch(id, None, |thing| thing.name = name.to_owned(), cx);
        }
    }

    pub fn open_scene(&mut self) {
        self.scene_open = true;
        self.active = Some(SCENE.to_owned());
    }

    pub fn open_script(&mut self, id: &str) {
        if !self.open.iter().any(|one| one == id) {
            self.open.push(id.to_owned());
        }
        self.active = Some(id.to_owned());
    }

    pub fn new_script(&mut self, cx: &mut Context<Self>) {
        let taken = |name: &str| self.scripts.rows().iter().any(|script| script.name == name);
        let mut n = 1;
        while taken(&format!("script_{n}.lua")) {
            n += 1;
        }
        let name = format!("script_{n}.lua");
        let made = self.scripts.insert([Script {
            id: name.clone(),
            name: name.clone(),
            source: NEW_SCRIPT.to_owned(),
        }]);
        self.frame.follow(made, cx);
        self.open_script(&name);
    }

    /// The tabs, the scene's first.
    pub fn tabs(&self) -> Vec<String> {
        let scene = self.scene_open.then(|| SCENE.to_owned());
        let open = self.open.iter().filter(|id| self.script(id).is_some());
        scene.into_iter().chain(open.cloned()).collect()
    }

    pub fn close(&mut self, id: &str, cx: &mut Context<Self>) {
        if id == SCENE {
            self.stop(cx);
            self.scene_open = false;
        } else {
            self.open.retain(|one| one != id);
        }
        if self.active.as_deref() == Some(id) {
            self.active = self.tabs().pop();
        }
    }

    // Play and step show the scene, so what they move is seen.
    pub fn play(&mut self, cx: &App) {
        self.open_scene();
        let stamp = self.stamp(cx);
        let said = self.player.play(self.history.things(), self.scripts.rows(), &stamp);
        self.log(said);
    }

    pub fn step(&mut self, cx: &App) {
        self.open_scene();
        let stamp = self.stamp(cx);
        let scale = self.prefs.time_scale;
        let said = self
            .player
            .step(self.history.things(), self.scripts.rows(), scale, &stamp);
        self.log(said);
    }

    pub fn play_or_pause(&mut self, cx: &App) {
        match self.player.state {
            PlayState::Playing => self.player.pause(),
            _ => self.play(cx),
        }
    }

    pub fn stop(&mut self, cx: &App) {
        let said = self.player.stop(&self.stamp(cx));
        self.log(said);
    }

    /// The scene moved on by what passed since the frame before.
    pub fn play_on(&mut self, passed: Duration, cx: &App) {
        // a frame asked for before the scene was paused or stopped
        if self.player.state != PlayState::Playing {
            return;
        }
        let stamp = self.stamp(cx);
        let said = self.player.frame(passed.as_secs_f64(), self.prefs.time_scale, &stamp);
        self.log(said);
    }

    fn write_script(&mut self, id: &str, source: &str, merge: Option<&str>, cx: &mut Context<Self>) {
        let Some(before) = self.script(id).map(|script| script.source.clone()) else {
            return;
        };
        let at = self.clock(cx);
        let changed = self.history.apply_source(id, &before, source, merge, at);
        self.changed(changed, cx);
    }

    /// The object the chat is about: the selected one, unless it was taken out.
    pub fn context(&self) -> Option<&Thing> {
        self.selected_thing()
            .filter(|thing| self.dropped.as_ref() != Some(&thing.id))
    }

    pub fn ask(&mut self, text: &str, cx: &mut Context<Self>) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let reply = if self.player.playing() {
            Answer::says("The scene is playing. Stop it first, so the change stays.")
        } else {
            self.ids.now = now(cx);
            let about = self.context().cloned();
            let (things, scripts) = (self.history.things(), self.scripts.rows());
            answer_all(text, about.as_ref(), things, scripts, &mut self.ids)
        };
        if let Some(select) = reply.select {
            self.selected = select;
        }
        if let Some(things) = reply.things {
            self.apply(things, None, cx);
        }
        if let Some(script) = reply.script {
            self.write_script(&script.id, &script.source, None, cx);
        }
        let at = self.stamp(cx)[..5].to_owned();
        self.turns.push(Turn::Person(text.to_owned().into()));
        self.turns.push(Turn::Assistant(reply.text.into(), at.into()));
    }

    /// Holds the fields of the selected object and the text of the script shown, each as it is now.
    pub fn sit_down(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let thing = self.selected_thing().filter(|_| !self.player.playing()).cloned();
        if self.form.as_ref().map(|form| &form.id) != thing.as_ref().map(|thing| &thing.id) {
            self.form = thing.as_ref().map(|thing| self.fields(thing, cx));
        }
        if let Some((form, thing)) = self.form.as_ref().zip(thing) {
            form.state.update(cx, |form, cx| form.set_value(value_of(&thing), cx));
        }

        let script = self.active_script().cloned();
        if self.editor.as_ref().map(|editor| &editor.id) != script.as_ref().map(|script| &script.id) {
            self.editor = script.as_ref().map(|script| self.text(script, window, cx));
        }
        if let Some((editor, script)) = self.editor.as_ref().zip(script)
            && editor.state.read(cx).text(cx) != script.source
        {
            editor
                .state
                .update(cx, |editor, cx| editor.set_text(script.source, window, cx));
        }
    }

    fn fields(&self, thing: &Thing, cx: &mut Context<Self>) -> ThingForm {
        let state = cx.new(|cx| SchemaFormState::new(thing_schema(), cx).default_value(value_of(thing)));
        let id = thing.id.clone();
        let heard = cx.subscribe(&state, move |app, form, event: &SchemaFormEvent, cx| {
            if matches!(event, SchemaFormEvent::Change) {
                let value = form.read(cx).value().clone();
                let merge = format!("inspector:{id}");
                app.patch(&id, Some(&merge), |thing| patched(thing, &value), cx);
            }
        });
        ThingForm {
            id: thing.id.clone(),
            state,
            _heard: heard,
        }
    }

    fn text(&self, script: &Script, window: &mut Window, cx: &mut Context<Self>) -> OpenScript {
        let state = cx.new(|cx| CodeEditorState::new(script.source.clone(), window, cx));
        let id = script.id.clone();
        let heard = cx.subscribe(&state, move |app, editor, event: &CodeEditorEvent, cx| {
            let text = editor.read(cx).text(cx);
            // a text an undo put in is no change of the person's
            let typed = app.script(&id).is_some_and(|script| script.source != text.as_ref());
            if matches!(event, CodeEditorEvent::Change) && typed {
                // typing in a script is one step of undo until it pauses, as a field typed into is
                app.write_script(&id, &text, Some(&format!("script:{id}")), cx);
            }
        });
        OpenScript {
            id: script.id.clone(),
            state,
            _heard: heard,
        }
    }
}
