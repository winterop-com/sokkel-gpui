//! What the keyboard reaches: the command palette's groups and the editor's shortcuts.

use gpui::{App, Context, Window};
use sokkel_gpui::{Icon, PaletteCommand, PaletteGroup, Shortcut, icons};
use tidevann_shared::demo_commands;

use crate::app::{Hand, SceneEditor};
use crate::model::PrefabId;
use crate::play::PlayState;

type Do = fn(&mut SceneEditor, &mut Window, &mut Context<SceneEditor>);

pub fn commands(app: &SceneEditor, hand: &Hand, cx: &App) -> Vec<PaletteGroup> {
    let command = |id: &'static str, label: &'static str, icon: Icon, act: Do| {
        PaletteCommand::new(id, label, hand.act(act)).icon(icon)
    };
    let play = match app.player.state {
        PlayState::Playing => command("play", "Pause", icons::PAUSE, |app, _, cx| app.play_or_pause(cx)),
        _ => command("play", "Play", icons::PLAY, |app, _, cx| app.play(cx)),
    };
    let stop = command("stop", "Stop", icons::SQUARE, |app, _, cx| app.stop(cx));
    let adds = PrefabId::ALL.into_iter().map(|prefab| {
        let label = format!("Add {}", prefab.prefab().name.to_lowercase());
        let add = hand.act(move |app, _, cx| app.add(prefab, cx));
        PaletteCommand::new(format!("add-{}", prefab.id()), label, add).icon(icons::PLUS)
    });
    let own: Vec<PaletteCommand> = [play]
        .into_iter()
        .chain(app.player.playing().then_some(stop))
        .chain([
            command("undo", "Undo", icons::UNDO_2, |app, _, cx| app.undo(cx)),
            command("redo", "Redo", icons::REDO_2, |app, _, cx| app.redo(cx)),
            command("new-script", "New script", icons::FILE_CODE, |app, _, cx| {
                app.new_script(cx);
            }),
        ])
        .chain(adds)
        .chain([PaletteCommand::new("settings", "Settings", hand.go("settings")).icon(icons::SETTINGS_2)])
        .collect();
    [PaletteGroup::new("Scene", own).rank(5)]
        .into_iter()
        .chain(demo_commands(hand, cx))
        .collect()
}

pub fn shortcuts(hand: &Hand) -> Vec<Shortcut> {
    let key = |keys: &str, label: &'static str, group: &'static str, act: Do| {
        Shortcut::new(keys, hand.act(act)).label(label).group(group)
    };
    vec![
        key("mod-z", "Undo", "Edit", |app, _, cx| app.undo(cx)),
        key("mod-shift-z", "Redo", "Edit", |app, _, cx| app.redo(cx)),
        key("mod-d", "Duplicate the selection", "Edit", |app, _, cx| {
            if let Some(id) = app.selected.clone() {
                app.duplicate(&id, cx);
            }
        }),
        key("delete", "Delete the selection", "Edit", |app, window, cx| {
            if let Some(id) = app.selected.clone() {
                app.remove(&id, window, cx);
            }
        }),
        key("mod-p", "Play or pause", "Play", |app, _, cx| app.play_or_pause(cx)),
        key("mod-shift-p", "Stop", "Play", |app, _, cx| app.stop(cx)),
    ]
}
