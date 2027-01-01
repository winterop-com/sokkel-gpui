//! What stands around the documents: the top bar with the scene's name and what plays it, the docked
//! panes and the status line.

use gpui::{App, Context, IntoElement, Render, Window, div, prelude::*, px};
use sokkel_gpui::numbers::to_fixed;
use sokkel_gpui::{
    Crumb, IconButton, RailMode, Shell, Side, StatusItem, StatusLine, TopBar, icons, listen, row, shortcut_label,
    tokens,
};
use sokkel_gpui_dock::{DockBottomSpan, DockLayout, DockLayoutValue, DockSide, dock_layout};
use tidevann_shared::{reset_question, saving_line};

use crate::app::{Hand, PANELS, SceneEditor};
use crate::play::PlayState;
use crate::{documents, palette, panels, settings};

fn play_controls(app: &SceneEditor, hand: &Hand, cx: &App) -> impl IntoElement {
    let running = app.player.state == PlayState::Playing;
    let (icon, label) = if running {
        (icons::PAUSE, "Pause")
    } else {
        (icons::PLAY, "Play")
    };
    let step_waits = running.then(|| "Pause first to step a frame".into());
    let stop_waits = (!app.player.playing()).then(|| "The scene is not playing".into());
    row()
        .gap(px(4.0))
        .child(
            IconButton::new("play", icon, label)
                .pressed(running)
                .side(Side::Bottom)
                .shortcut(shortcut_label("mod-p", cx))
                .on_click(hand.press(|app, _, cx| app.play_or_pause(cx))),
        )
        .child(
            IconButton::new("step", icons::STEP_FORWARD, "Step")
                .side(Side::Bottom)
                .reason(step_waits)
                .on_click(hand.press(|app, _, cx| app.step(cx))),
        )
        .child(
            IconButton::new("stop", icons::SQUARE, "Stop")
                .side(Side::Bottom)
                .reason(stop_waits)
                .on_click(hand.press(|app, _, cx| app.stop(cx))),
        )
}

fn top(app: &SceneEditor, hand: &Hand, cx: &App) -> TopBar {
    let (home, settings) = (hand.go(""), hand.go("settings"));
    let undo_waits = (!app.history.can_undo()).then(|| "Nothing to undo".into());
    let redo_waits = (!app.history.can_redo()).then(|| "Nothing to redo".into());
    let undone = shortcut_label("mod-z", cx);
    let actions = row()
        .gap(px(4.0))
        .child(
            IconButton::new("undo", icons::UNDO_2, "Undo")
                .side(Side::Bottom)
                .shortcut(undone.clone())
                .reason(undo_waits)
                .on_click(hand.press(|app, _, cx| app.undo(cx))),
        )
        .child(
            IconButton::new("redo", icons::REDO_2, "Redo")
                .side(Side::Bottom)
                .shortcut(format!("Shift {undone}"))
                .reason(redo_waits)
                .on_click(hand.press(|app, _, cx| app.redo(cx))),
        )
        .child(
            IconButton::new("settings", icons::SETTINGS_2, "Settings")
                .side(Side::Bottom)
                .on_click(move |_, window, cx| settings(window, cx)),
        );
    let layout = dock_layout(Some(&app.layout), &PANELS);
    TopBar::new("top")
        .sidebar(
            layout.is_open(DockSide::Left),
            hand.hear(move |app, open: &bool, _, _| app.layout = layout.with_open(DockSide::Left, *open).into()),
        )
        .trail([
            Crumb::new("harbor").on_click(move |_, window, cx| home(window, cx)),
            Crumb::new(app.scene.name.clone()),
        ])
        .center(play_controls(app, hand, cx))
        .action(actions)
}

fn status(app: &SceneEditor) -> StatusLine {
    let count = app.history.things().len();
    let mut line = saving_line(&app.frame).item(StatusItem::new(count.to_string()).label(if count == 1 {
        "object"
    } else {
        "objects"
    }));
    if let Some(thing) = app.selected_thing() {
        line = line.item(StatusItem::new(thing.name.clone()).label("selected"));
    }
    if app.player.playing() {
        let label = match app.player.state {
            PlayState::Paused => "paused at",
            _ => "playing",
        };
        line = line.item(StatusItem::new(format!("{} s", to_fixed(app.player.time, 2))).label(label));
    }
    line
}

impl Render for SceneEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hand = Hand::new(cx);
        listen("keys", palette::shortcuts(&hand), window, cx);
        self.sit_down(window, cx);
        let workspace = DockLayout::new("scene-editor", panels::panels(self, &hand, &tokens(window, cx)))
            .value(self.layout.clone())
            .on_change(hand.hear(|app, layout: &DockLayoutValue, _, _| app.layout = layout.into()))
            .toggle_outside([DockSide::Left])
            .bottom_span(DockBottomSpan::Full)
            .child(documents::documents(self, &hand));
        let shell = Shell::new("scene-editor")
            .rail_mode(RailMode::None)
            .top(top(self, &hand, cx))
            .foot(status(self))
            .route("scene")
            .commands(palette::commands(self, &hand, cx))
            .child(div().size_full().child(workspace));
        let section = self.frame.settings.clone();
        let settings = section.map(|section| settings::draw(self, section, &hand, cx));
        div()
            .size_full()
            .child(shell)
            .children(settings)
            .children(reset_question(&self.frame, &hand))
    }
}
