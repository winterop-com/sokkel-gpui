//! What the tabs open: the scene's viewport and the scripts in their editor.

use std::time::Duration;

use gpui::{AnyElement, IntoElement, SharedString, div, prelude::*};
use sokkel_gpui::{
    Button, CodeEditor, CodeLanguage, CodeMark, CodeVariant, ControlSize, DocumentTab, DocumentTabs, Empty, IconButton,
    MarkPlace, MarkTone, col, icons,
};
use sokkel_gpui_scene::{
    AxisGizmo, SceneCamera, SceneCanvas, SceneObject, SceneSnap, SceneTool, TransformSpace, TransformTools,
    Transformed, ViewportOverlay, ViewportPlacement,
};

use crate::app::{Hand, SCENE, SceneEditor};
use crate::lua::problem_of;
use crate::lua_language::LUA;
use crate::model::{Script, scene_objects};
use crate::play::PlayState;

/// The scene's viewport: the handles' tools, the axes, and a bar for the space, snapping, the grid
/// and framing.
fn viewport(app: &SceneEditor, hand: &Hand) -> SceneCanvas {
    // while the scene plays the handles are put away: what play moves goes back on Stop
    let locked = app.player.playing();
    let objects: Vec<SceneObject> = scene_objects(app.shown());
    let moved = || hand.hear(|app, moved: &Transformed, _, cx| app.transform(&moved.id, &moved.to, cx));
    let steps = SceneSnap {
        move_by: app.prefs.snap_move as f32,
        rotate_by: app.prefs.snap_rotate as f32,
        scale_by: app.prefs.snap_scale as f32,
    };
    let tools = TransformTools::new("tools");
    let tools = if locked {
        tools.tools([SceneTool::Select])
    } else {
        tools
    };
    let canvas = app.canvas.clone();
    let view = ViewportOverlay::new("view", ViewportPlacement::Bottom)
        .bar()
        .label("View")
        .child(TransformSpace::new("space"))
        .child(
            IconButton::new("snap", icons::MAGNET, "Snap")
                .pressed(app.snap)
                .on_click(hand.press(|app, _, _| app.snap = !app.snap)),
        )
        .child(
            IconButton::new("grid", icons::GRID_3X3, "Grid")
                .pressed(app.prefs.grid)
                .on_click(hand.press(|app, _, cx| app.set_prefs(cx, |prefs| prefs.grid = !prefs.grid))),
        )
        .child(
            IconButton::new("frame", icons::FOCUS, "Frame selection")
                .shortcut("F")
                .on_click(move |_, _, cx| canvas.frame(cx)),
        );
    SceneCanvas::new("viewport", objects)
        .handle(&app.canvas)
        // over the harbor from the south east
        .default_camera(SceneCamera::new([16.0, 11.0, 18.0], [1.5, 1.0, 0.0]))
        .selected(app.selected.clone().map(SharedString::from))
        .on_select(hand.hear(|app, id: &Option<SharedString>, _, _| {
            app.selected = id.as_ref().map(ToString::to_string);
        }))
        .tool(if locked { SceneTool::Select } else { app.tool })
        .on_tool(hand.hear(|app, tool: &SceneTool, _, _| app.tool = *tool))
        .snap(app.snap)
        .snap_steps(steps)
        .grid(app.prefs.grid)
        .playing(app.player.state == PlayState::Playing)
        .on_frame(hand.hear(|app, passed: &Duration, _, cx| app.play_on(*passed, cx)))
        .on_transform(moved())
        .on_transform_commit(moved())
        .child(
            ViewportOverlay::new("tools", ViewportPlacement::TopLeft)
                .bar()
                .child(tools),
        )
        .child(ViewportOverlay::new("axes", ViewportPlacement::TopRight).child(AxisGizmo::new("gizmo")))
        .child(view)
}

/// A script in the editor, its first problem marked where it is as it is typed.
fn script(app: &SceneEditor, script: &Script) -> Option<CodeEditor> {
    let lines = script.source.split('\n').count();
    let marks = problem_of(&script.source).map(|problem| {
        let line = problem.line.clamp(1, lines);
        CodeMark::new(MarkPlace::Line(line), MarkTone::Error).message(problem.message)
    });
    let editor = app.editor.as_ref()?;
    Some(
        CodeEditor::new(&editor.state, script.name.clone())
            .language(CodeLanguage::Plugin(LUA))
            .variant(CodeVariant::Pane)
            .marks(marks.into_iter().collect()),
    )
}

/// The tabs with what the one shown opens.
pub fn documents(app: &SceneEditor, hand: &Hand) -> impl IntoElement + use<> {
    let ids = app.tabs();
    let tabs = ids.iter().filter_map(|id| {
        if id == SCENE {
            return Some(DocumentTab::new(SCENE, app.scene.name.clone()).icon(icons::BOXES));
        }
        let script = app.script(id)?;
        Some(DocumentTab::new(script.id.clone(), script.name.clone()).icon(icons::FILE_CODE))
    });
    let strip = DocumentTabs::new("documents", tabs.collect::<Vec<_>>())
        .active(app.active.clone().map(SharedString::from))
        .on_active_change(hand.hear(|app, id: &SharedString, _, _| app.active = Some(id.to_string())))
        .on_remove(hand.hear(|app, id: &SharedString, _, cx| app.close(id, cx)));
    let script = app.active_script().and_then(|shown| script(app, shown));
    // the scene stays there under a script with its camera, and goes on playing
    let scene = app.scene_open.then(|| {
        let scene = div().size_full().child(viewport(app, hand));
        if script.is_some() { scene.hidden() } else { scene }
    });
    let shown: Option<AnyElement> = if ids.is_empty() {
        Some(nothing_open(app, hand).into_any_element())
    } else {
        script.map(IntoElement::into_any_element)
    };
    col()
        .size_full()
        .child(strip)
        .child(col().flex_1().min_h_0().children(scene).children(shown))
}

fn nothing_open(app: &SceneEditor, hand: &Hand) -> Empty {
    let open = Button::new("open-scene", format!("Open {}", app.scene.name))
        .icon(icons::BOXES)
        .outline()
        .size(ControlSize::Sm)
        .on_click(hand.press(|app, _, _| app.open_scene()));
    Empty::new("nothing-open", "Nothing open")
        .description("Open the scene, or a script from the project.")
        .action(open)
}
