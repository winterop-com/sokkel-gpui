//! The app's pictures, at 2026-11-18 09:00 UTC.

use std::time::Duration;

use gpui::{point, px};
use scene_editor::SceneEditor;
use sokkel_gpui_scene::SceneTool;
use tidevann_shared::shots::{Act, NOW, Stage, put, saved, shot, take};

/// Lets the scene play this many frames of a sixtieth of a second.
fn frames(stage: &mut Stage, count: usize) {
    for _ in 0..count {
        stage.advance(Duration::from_millis(16));
    }
}

fn ask(stage: &mut Stage, text: &str) {
    // the text stands over the button, beside it
    let send = stage.find("Send").center();
    stage.press_at(send - point(px(120.0), px(40.0)), 1);
    stage.type_text(text);
    stage.keys("enter");
}

fn main() {
    let played: Act<SceneEditor> = |stage, _| {
        stage.click("Play");
        frames(stage, 60);
    };
    let stepped: Act<SceneEditor> = |stage, _| {
        stage.click("Step");
        stage.click("Step");
    };
    let turned: Act<SceneEditor> = |stage, app| {
        put(stage, app, |app| {
            app.selected = Some("trawler".into());
            app.tool = SceneTool::Rotate;
            app.snap = true;
            app.prefs.grid = false;
        });
    };
    let scaled: Act<SceneEditor> = |stage, app| {
        put(stage, app, |app| {
            app.selected = Some("skiff".into());
            app.tool = SceneTool::Scale;
        });
    };
    let hidden: Act<SceneEditor> = |stage, app| {
        stage.update(|_, cx| {
            app.update(cx, |app, cx| {
                app.patch("pier", None, |thing| thing.visible = false, cx);
                app.selected = None;
            });
        });
        stage.advance(Duration::from_millis(700));
        saved(stage);
        stage.click("Project");
    };
    let framed: Act<SceneEditor> = |stage, app| {
        put(stage, app, |app| app.selected = Some("buoy-green".into()));
        stage.click("Frame selection");
        frames(stage, 40);
    };
    let script: Act<SceneEditor> = |stage, app| {
        put(stage, app, |app| app.open_script("beam.lua"));
        stage.click("Project");
    };
    let broken: Act<SceneEditor> = |stage, app| {
        stage.activate();
        put(stage, app, |app| app.open_script("buoy_bob.lua"));
        let names = stage.names();
        let editor = names
            .iter()
            .filter(|(name, _)| name == "buoy_bob.lua")
            .map(|(_, at)| *at);
        let editor = editor.max_by(|a, b| f32::from(a.size.width).total_cmp(&f32::from(b.size.width)));
        stage.press_at(editor.expect("the editor is shown").center(), 1);
        stage.keys("cmd-down");
        stage.type_text("if time > 3 then");
        stage.click("Play");
        frames(stage, 5);
        put(stage, app, |app| app.open_script("buoy_bob.lua"));
    };
    let picking: Act<SceneEditor> = |stage, _| {
        stage.activate();
        stage.click("Pick");
    };
    let answered: Act<SceneEditor> = |stage, _| {
        stage.activate();
        stage.click("Chat");
        ask(stage, "make it blue and turn 45");
        ask(stage, "faster");
        stage.advance(Duration::from_millis(700));
        saved(stage);
    };
    let shots = vec![
        shot("scene", ""),
        shot("scene_dark", "").dark(),
        shot("playing", "").act(played),
        shot("playing_dark", "").dark().act(played),
        shot("paused", "").act(stepped),
        shot("rotate", "").act(turned),
        shot("scale_dark", "").dark().act(scaled),
        shot("framed", "").act(framed),
        shot("scripts", "").act(picking),
        shot("nothing_selected", "").act(hidden),
        shot("script", "").act(script),
        shot("script_problem_dark", "").dark().act(broken),
        shot("chat", "").act(|stage, _| stage.click("Chat")),
        shot("chat_answers", "").act(answered),
        shot("nothing_open", "").act(|stage, _| stage.click("Close Pier scene")),
        shot("palette_dark", "").dark().act(|stage, _| {
            stage.activate();
            stage.keys("cmd-k");
        }),
        shot("settings", "settings"),
        shot("settings_play_dark", "settings/play").dark(),
        shot("phone", "").phone(),
        shot("phone_inspector_dark", "")
            .phone()
            .dark()
            .act(|stage, _| stage.click("Inspector")),
    ];
    take::<SceneEditor>(NOW, shots);
}
