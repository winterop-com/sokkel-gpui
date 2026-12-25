//! The app's settings, in a dialog over the page they were opened from.

use gpui::{App, IntoElement, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    Button, ControlSize, Fielded, Segment, Segmented, Setting, SettingLayout, SettingsGroup, SettingsSection,
    SliderField, Switch, TextField, icons, row,
};
use tidevann_shared::{Demo as _, appearance_section, demo_section, settings_dialog};

use crate::app::{Hand, Models};
use crate::data::disk::{disk_of, valid_root};
use crate::data::format::GB;
use crate::data::model::Prefs;
use crate::engine::MACHINE_MEMORY;
use crate::js::trim;
use crate::pages::model_select;

/// One of a few numbers, side by side, each under its word.
fn choice(
    label: &'static str,
    choices: &'static [(f64, &'static str)],
    now: f64,
    put: fn(&mut Prefs, f64),
    hand: &Hand,
) -> Segmented {
    let chosen = choices.iter().find(|(value, _)| *value == now);
    Segmented::new(label, label, choices.iter().map(|(_, word)| Segment::new(*word, *word)))
        .value(chosen.map(|(_, word)| SharedString::from(*word)))
        .on_change(hand.hear(move |app, to: &SharedString, window, cx| {
            if let Some((value, _)) = choices.iter().find(|(_, word)| *word == to.as_ref()) {
                app.run(window, cx, |engine| put(&mut engine.prefs, *value));
            }
        }))
}

fn switch(title: &'static str, says: &'static str, on: bool, put: fn(&mut Prefs, bool), hand: &Hand) -> Setting {
    let turn = hand.hear(move |app, on: &bool, _, _| put(&mut app.engine.prefs, *on));
    Setting::new(title, Switch::new(title, title).checked(on).on_change(turn)).description(says)
}

/// The library's root: typed, checked as a folder's path, and moved to once applied.
fn root(app: &Models, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let typed = app.root.read(cx).value();
    let (valid, changed) = (valid_root(&typed), trim(&typed) != app.engine.prefs.root);
    let field = TextField::new(&app.root, "Library root")
        .hide_label()
        .mono()
        .size(ControlSize::Sm);
    let field = if valid {
        field
    } else {
        field.error(Some("A folder's path starts with / or ~/."))
    };
    row()
        .items_start()
        .gap(px(4.0))
        .child(div().w(px(256.0)).min_w_0().child(field))
        .child(
            Button::new("move", "Move")
                .size(ControlSize::Sm)
                .outline()
                .disabled(!valid || !changed)
                .on_click(hand.press(Models::move_root)),
        )
}

fn library(app: &Models, hand: &Hand, cx: &App) -> SettingsSection {
    let prefs = &app.engine.prefs;
    let settings = [
        Setting::new("Library root", root(app, hand, cx))
            .description(format!(
                "Where the models are kept, on {}. Moving it moves every model with it.",
                disk_of(&prefs.root).name
            ))
            .keywords(["folder", "path", "disk", "storage"])
            .layout(SettingLayout::Below),
        switch(
            "Ask before deleting a model",
            "Say what goes with it, and how much room it frees, before its files are removed.",
            prefs.confirm_delete,
            |prefs, on| prefs.confirm_delete = on,
            hand,
        ),
    ];
    SettingsSection::new("library", "Library", settings).icon(icons::FOLDER_OPEN)
}

fn chat(app: &Models, hand: &Hand) -> SettingsSection {
    let engine = &app.engine;
    let choose = model_select(
        "default-model",
        "Default model",
        &engine.prefs.default_model,
        engine.models.rows(),
        hand.hear(|app, model: &SharedString, _, _| app.engine.prefs.default_model = model.to_string()),
    );
    let settings = [Setting::new("Default model", choose)
        .description("What a new chat starts with, from the palette, the rail or N.")
        .keywords(["model", "new chat"])];
    SettingsSection::new("models", "Chat", settings).icon(icons::BOXES)
}

fn downloads(app: &Models, hand: &Hand) -> SettingsSection {
    let prefs = &app.engine.prefs;
    let settings = [
        Setting::new(
            "Pulls at a time",
            choice(
                "Pulls at a time",
                &[(1.0, "1"), (2.0, "2"), (3.0, "3"), (4.0, "4")],
                prefs.parallel,
                |prefs, count| prefs.parallel = count,
                hand,
            ),
        )
        .description("The rest wait their turn, in the order they were asked for."),
        Setting::new(
            "Bandwidth limit",
            choice(
                "Bandwidth limit",
                &[(0.0, "None"), (25.0, "25 MB/s"), (50.0, "50 MB/s"), (100.0, "100 MB/s")],
                prefs.bandwidth,
                |prefs, limit| prefs.bandwidth = limit,
                hand,
            ),
        )
        .description("Shared by every pull under way, so the network stays usable.")
        .keywords(["speed", "network"]),
    ];
    SettingsSection::new("downloads", "Downloads", settings).icon(icons::ARROW_DOWN_TO_LINE)
}

fn runner(app: &Models, hand: &Hand) -> SettingsSection {
    let prefs = &app.engine.prefs;
    let memory = SliderField::new("memory", "Memory for models")
        .value(prefs.memory)
        .min(4.0)
        .max(32.0)
        .step(1.0)
        .unit("GB")
        .on_change(hand.hear(|app, to: &f64, _, _| app.engine.prefs.memory = *to));
    let settings = [
        Setting::new("Memory for models", memory)
            .description(format!(
                "How much of this machine's {} GB the runner may fill. It unloads the model used longest ago to make \
                 room.",
                MACHINE_MEMORY / GB
            ))
            .keywords(["ram", "limit"])
            .layout(SettingLayout::Below),
        Setting::new(
            "Keep idle models loaded",
            choice(
                "Keep idle models loaded",
                &[(5.0, "5 min"), (10.0, "10 min"), (30.0, "30 min"), (0.0, "Always")],
                prefs.keep_alive,
                |prefs, minutes| prefs.keep_alive = minutes,
                hand,
            ),
        )
        .description("A model nobody has asked for this long is unloaded, freeing its memory.")
        .keywords(["keep-alive", "unload", "idle"]),
        switch(
            "Start the runner with the app",
            "Off, it waits for Start in the top bar or on the Runner page.",
            prefs.start_runner,
            |prefs, on| prefs.start_runner = on,
            hand,
        ),
        switch(
            "Load a model when a chat needs it",
            "Off, a chat with a model not loaded says so, and it is loaded by hand.",
            prefs.auto_load,
            |prefs, on| prefs.auto_load = on,
            hand,
        )
        .keywords(["on demand"]),
    ];
    SettingsSection::new("runner", "Runner", settings).icon(icons::CPU)
}

pub fn draw(app: &Models, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    const PUTS_BACK: &str =
        "Puts back the fifteen models, the conversations, the runner and these settings, and forgets every pull.";
    let groups = [
        SettingsGroup::new(
            Some("Models".into()),
            [
                library(app, hand, cx),
                chat(app, hand),
                downloads(app, hand),
                runner(app, hand),
            ],
        ),
        SettingsGroup::new(
            Some("This app".into()),
            [appearance_section::<Models>(cx), demo_section(PUTS_BACK, hand)],
        ),
    ];
    settings_dialog(app.frame(), section, groups, hand)
}
