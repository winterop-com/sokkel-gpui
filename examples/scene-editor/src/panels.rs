//! What stands in the panes around the documents: the objects as a tree, the chat, the inspector,
//! the project's assets and the console.

use std::rc::Rc;

use gpui::{Hsla, IntoElement, SharedString, prelude::*};
use sokkel_gpui::{
    Asset, AssetGrid, AssistantReply, Bubble, BubbleTone, Button, Composer, ComposerContext, ControlSize, Conversation,
    Empty, FileKind, Icon, Inspector, LogLevel, LogView, MenuItem, Reference, SchemaForm, SchemaFormLayout,
    SearchSource, Tokens, Tree, TreeNode, TreeRename, TreeRowToggle, TreeToggled, icons,
};
use sokkel_gpui_dock::DockPanel;

use crate::app::{Hand, SCENE, SceneEditor, Turn};
use crate::model::PrefabId;

fn icon(prefab: PrefabId) -> Icon {
    match prefab {
        PrefabId::Lighthouse => icons::LAMP,
        PrefabId::Pier => icons::WAYPOINTS,
        PrefabId::Buoy => icons::ANCHOR,
        PrefabId::Trawler => icons::SHIP,
        PrefabId::Skiff => icons::SAILBOAT,
        PrefabId::Rock => icons::MOUNTAIN,
    }
}

/// The scene's objects under the scene, the selected one picked; F2 or a double click renames, the
/// eye hides.
fn hierarchy(app: &SceneEditor, hand: &Hand) -> impl IntoElement {
    let things = app.history.things();
    let rows = things.iter().map(|thing| {
        let row = TreeNode::new(thing.id.clone(), thing.name.clone()).icon(icon(thing.prefab));
        match &thing.script {
            Some(script) => row.mark(icons::FILE_CODE, script.clone()),
            None => row,
        }
    });
    let scene = TreeNode::new(SCENE, app.scene.name.clone())
        .icon(icons::BOXES)
        .children(rows);
    let mut hidden: Vec<String> = things
        .iter()
        .filter(|thing| !thing.visible)
        .map(|thing| thing.id.clone())
        .collect();
    if !things.is_empty() && hidden.len() == things.len() {
        hidden.push(SCENE.to_owned());
    }
    let hide = TreeRowToggle::new("hidden", icons::EYE_OFF, "Hide", move |node| {
        hidden.iter().any(|id| *id == *node.id)
    })
    .icon_off(icons::EYE)
    .on_change(hand.hear(|app, to: &TreeToggled, _, cx| {
        if to.id == SCENE {
            app.show_all(!to.on, cx);
        } else {
            let visible = !to.on;
            app.patch(&to.id, None, |thing| thing.visible = visible, cx);
        }
    }));
    let rename = hand.hear(|app, to: &TreeRename, _, cx| app.rename(&to.id, &to.name, cx));
    let acts = hand.clone();
    Tree::new("hierarchy", "Hierarchy", vec![scene])
        .selected(app.selected.clone())
        .on_select(hand.hear(|app, ids: &[SharedString], _, _| {
            app.selected = ids.first().filter(|id| *id != SCENE).map(ToString::to_string);
        }))
        .default_open([SCENE])
        .on_rename(move |to, window, cx| {
            rename(to, window, cx);
            None
        })
        .toggle(hide)
        .actions(move |node, _| row_actions(node, &acts))
}

fn row_actions(node: &TreeNode, hand: &Hand) -> Vec<MenuItem> {
    if node.id == SCENE {
        return Vec::new();
    }
    let id = || node.id.to_string();
    let (framed, copied, removed) = (id(), id(), id());
    vec![
        MenuItem::action(
            "Frame in view",
            hand.press(move |app, window, cx| app.frame_on(&framed, window, cx)),
        )
        .icon(icons::FOCUS)
        .into(),
        MenuItem::action("Duplicate", hand.press(move |app, _, cx| app.duplicate(&copied, cx)))
            .icon(icons::COPY)
            .into(),
        MenuItem::Separator,
        MenuItem::action(
            "Delete",
            hand.press(move |app, window, cx| app.remove(&removed, window, cx)),
        )
        .icon(icons::TRASH_2)
        .destructive()
        .into(),
    ]
}

/// The scene's assistant, asked about the selected object, which stands in the composer as its
/// context.
fn chat(app: &SceneEditor, hand: &Hand) -> impl IntoElement {
    let about = app.context();
    let note = match about {
        Some(thing) => format!("Changes apply to {}; undo takes them back.", thing.name),
        None => "Select an object to ask about it.".to_owned(),
    };
    let context = about.map(|thing| ComposerContext::new(thing.id.clone(), thing.name.clone()).icon(icons::BOX));
    let composer = Composer::new(&app.composer)
        .context(context)
        .on_remove_context(hand.hear(|app, id: &SharedString, _, _| app.dropped = Some(id.to_string())))
        .note(note)
        .on_send(hand.hear(|app, text: &SharedString, window, cx| {
            app.ask(text, cx);
            app.composer.update(cx, |composer, cx| composer.clear(window, cx));
        }));
    let empty = app.turns.is_empty().then(|| {
        Empty::new("ask", "Ask for a change")
            .description("Try \u{201c}move it up 2\u{201d}, \u{201c}turn 45\u{201d}, \u{201c}make it red\u{201d} or \u{201c}add a buoy\u{201d}.")
    });
    let turns = app.turns.iter().enumerate().map(|(at, turn)| match turn {
        Turn::Person(text) => Bubble::new(BubbleTone::Secondary)
            .end()
            .child(text.clone())
            .into_any_element(),
        Turn::Assistant(text, time) => AssistantReply::new(("reply", at), text.clone())
            .mark(icons::BOT)
            .name("Scene assistant")
            .time(time.clone())
            .into_any_element(),
    });
    Conversation::new("chat")
        .composer(composer)
        .children(empty)
        .children(turns)
}

/// The selected object's fields, each change one step of undo; put away while the scene plays.
fn inspector(app: &SceneEditor, ink: Hsla) -> impl IntoElement + use<> {
    let Some(thing) = app.selected_thing() else {
        return Empty::new("nothing", "Nothing selected")
            .description("Pick an object in the viewport or the hierarchy to see its fields here.")
            .into_any_element();
    };
    let scripts = app.scripts.rows().iter().map(|script| {
        Reference::new(script.id.clone(), script.name.clone())
            .kind("script")
            .icon(FileKind::Script.icon())
            .ink(ink)
    });
    let playing = app.player.playing().then(|| {
        Empty::new("playing", "Playing").description(format!(
            "Stop the scene to edit {}; what play moved goes back as it was.",
            thing.name
        ))
    });
    let fields = app.form.as_ref().map(|form| {
        SchemaForm::new(&form.state)
            .layout(SchemaFormLayout::Inline)
            .references(SearchSource::held(scripts.collect::<Vec<_>>()))
    });
    Inspector::new("inspector", thing.name.clone())
        .code(thing.prefab.prefab().name)
        .full(true)
        .children(playing)
        .children(fields)
        .into_any_element()
}

/// The project's assets: the scene, the prefabs to add to it and the scripts. A double click or
/// Enter opens one.
fn assets(app: &SceneEditor, hand: &Hand) -> impl IntoElement {
    let scene = Asset::new("scene:pier-scene", app.scene.name.clone(), FileKind::Scene);
    let prefabs = PrefabId::ALL
        .iter()
        .map(|id| Asset::new(format!("prefab:{}", id.id()), id.prefab().name, FileKind::Prefab));
    let scripts = app.scripts.rows().iter();
    let scripts =
        scripts.map(|script| Asset::new(format!("script:{}", script.id), script.name.clone(), FileKind::Script));
    let items: Vec<Asset> = [scene].into_iter().chain(prefabs).chain(scripts).collect();
    let new = Button::new("new-script", "New script")
        .icon(icons::PLUS)
        .outline()
        .size(ControlSize::Xs)
        .on_click(hand.press(|app, _, cx| app.new_script(cx)));
    AssetGrid::new("assets", "Assets", items)
        .toolbar(new)
        .on_open(hand.hear(|app, asset: &Asset, _, cx| match asset.id.split_once(':') {
            Some(("prefab", id)) => {
                if let Some(prefab) = PrefabId::of(id) {
                    app.add(prefab, cx);
                }
            }
            Some(("script", id)) => app.open_script(id),
            _ => app.open_scene(),
        }))
}

/// What the scene, its scripts and the editor said, the levels to show picked and repeats folded.
fn console(app: &SceneEditor, hand: &Hand) -> impl IntoElement {
    let clear = hand.act(|app, _, _| app.lines = Rc::default());
    LogView::new("console", app.lines.clone())
        .follow(true)
        .hidden(app.hidden_levels.iter().copied())
        .on_levels(hand.hear(|app, hidden: &Vec<LogLevel>, _, _| app.hidden_levels.clone_from(hidden)))
        .collapse(app.collapse)
        .on_collapse(hand.hear(|app, on: &bool, _, _| app.collapse = *on))
        .on_clear(clear)
        .unnumbered()
        .unframed()
        .empty("Play the scene to see what its scripts print.")
}

pub fn panels(app: &SceneEditor, hand: &Hand, t: &Tokens) -> [DockPanel; 5] {
    [
        DockPanel::new("hierarchy", "Hierarchy")
            .icon(icons::LIST_TREE)
            .content(hierarchy(app, hand)),
        DockPanel::new("chat", "Chat")
            .icon(icons::MESSAGE_SQUARE)
            .content(chat(app, hand))
            .fill(),
        DockPanel::new("inspector", "Inspector")
            .icon(icons::SQUARE_STACK)
            .content(inspector(app, FileKind::Script.ink(t))),
        DockPanel::new("project", "Project")
            .icon(icons::FOLDER_OPEN)
            .content(assets(app, hand)),
        DockPanel::new("console", "Console")
            .icon(icons::SCROLL_TEXT)
            .content(console(app, hand))
            .fill(),
    ]
}
