//! The player's settings, in a dialog over the page they were opened from.

use gpui::{App, IntoElement, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    Button, ControlSize, Segment, Segmented, Setting, SettingLayout, SettingsGroup, SettingsSection, SliderField,
    Switch, icons,
};
use sokkel_gpui_media::MEDIA_RATES;
use tidevann_shared::{Demo as _, Hand as Hands, appearance_section, settings_dialog};

use crate::app::{Hand, Music};
use crate::catalog::format_bytes;
use crate::data::{Layout, Settings};
use crate::js::round;
use crate::look::{EFFECTS, LOOKS, RAMPS};

const CROSSFADES: [(f64, &str); 4] = [(0.0, "Off"), (2.0, "2 s"), (5.0, "5 s"), (8.0, "8 s")];

const LAYOUTS: [(Layout, &str); 3] = [
    (Layout::Rows, "Rows"),
    (Layout::Panel, "Panel"),
    (Layout::Stage, "Stage"),
];

/// The bar's height once it is grown from here, in pixels.
const GROWN: f64 = 300.0;

/// One of a few choices, side by side under their names.
fn choice<T: Copy + PartialEq + 'static>(
    label: &'static str,
    choices: Vec<(T, SharedString)>,
    now: T,
    put: fn(&mut Settings, T),
    hand: &Hand,
) -> Segmented {
    let segments = choices.iter().map(|(_, word)| Segment::new(word.clone(), word.clone()));
    let segments: Vec<_> = segments.collect();
    let chosen = choices.iter().find(|(one, _)| *one == now);
    Segmented::new(label, label, segments)
        .value(chosen.map(|(_, word)| word.clone()))
        .on_change(hand.hear(move |app: &mut Music, to: &SharedString, _, _| {
            if let Some((one, _)) = choices.iter().find(|(_, word)| word == to) {
                put(&mut app.library.settings, *one);
            }
        }))
}

fn named<T: Copy>(choices: &[(T, &'static str)]) -> Vec<(T, SharedString)> {
    choices.iter().map(|(one, word)| (*one, (*word).into())).collect()
}

fn playback(now: &Settings, hand: &Hand) -> SettingsSection {
    let rates = MEDIA_RATES
        .iter()
        .map(|rate| (*rate, format!("{rate}x").into()))
        .collect();
    let volume = SliderField::new("volume", "Volume")
        .inline()
        .value(round(now.volume * 100.0))
        .max(100.0)
        .unit("%")
        .on_change(hand.hear(|app, to: &f64, _, _| {
            let settings = &mut app.library.settings;
            (settings.volume, settings.muted) = (to / 100.0, false);
        }));
    let crossfade = choice(
        "Crossfade",
        named(&CROSSFADES),
        now.crossfade,
        |to, on| to.crossfade = on,
        hand,
    );
    let settings = [
        Setting::new("Crossfade", crossfade)
            .description("Fade each song into the next over a few seconds, rather than playing them back to back.")
            .keywords(["fade", "gapless", "transition"]),
        Setting::new(
            "Speed",
            choice("Speed", rates, now.rate, |to, rate| to.rate = rate, hand),
        )
        .description("How fast songs play, the pitch kept. The player bar has the same menu.")
        .keywords(["rate", "tempo"])
        .layout(SettingLayout::Below),
        Setting::new("Volume", div().w(px(240.0)).child(volume)),
        switch(
            "Mute",
            "Silences the player without losing the volume.",
            now.muted,
            |to, on| to.muted = on,
            hand,
        ),
        switch(
            "Pick up where I left off",
            "Open the player at the song and the place it was at when the window was closed.",
            now.resume,
            |to, on| to.resume = on,
            hand,
        )
        .keywords(["restore", "remember"]),
    ];
    SettingsSection::new("playback", "Playback", settings).icon(icons::PLAY)
}

fn switch(title: &'static str, says: &'static str, on: bool, put: fn(&mut Settings, bool), hand: &Hand) -> Setting {
    let turn = hand.hear(move |app: &mut Music, on: &bool, _, _| put(&mut app.library.settings, *on));
    Setting::new(title, Switch::new(title, title).checked(on).on_change(turn)).description(says)
}

fn bar(app: &Music, hand: &Hand) -> SettingsSection {
    let now = &app.library.settings;
    let line = app.one_line();
    let tall = match now.bar_size.filter(|_| !line) {
        Some(size) => format!("{size} pixels tall."),
        None => "One line. Drag its top edge to grow it.".to_owned(),
    };
    let heights = named(&[(true, "One line"), (false, "Grown")]);
    let put = |to: &mut Settings, line: bool| to.bar_size = (!line).then_some(GROWN);
    let layout = choice(
        "Grown bar",
        named(&LAYOUTS),
        now.layout,
        |to, layout| to.layout = layout,
        hand,
    );
    let settings = [
        Setting::new("Grown bar", layout)
            .description(
                "How the bar arranges itself once dragged taller from its top edge, and how the full screen follows it.",
            )
            .keywords(["layout", "rows", "panel", "stage"]),
        Setting::new("Height", choice("Height", heights, line, put, hand)).description(tall),
        switch(
            "Visualizer behind the bar",
            "A faint picture of the sound behind the words, once the bar is grown.",
            now.bar_visualizer,
            |to, on| to.bar_visualizer = on,
            hand,
        ),
    ];
    SettingsSection::new("bar", "Player bar", settings).icon(icons::PANEL_BOTTOM)
}

fn visualizer(now: &Settings, hand: &Hand) -> SettingsSection {
    let delay = SliderField::new("delay", "Delay")
        .inline()
        .value(now.delay)
        .max(500.0)
        .step(10.0)
        .unit("ms")
        .on_change(hand.hear(|app, to: &f64, _, _| app.library.settings.delay = *to));
    let settings = [
        Setting::new(
            "Look",
            choice("Look", named(&LOOKS), now.look, |to, look| to.look = look, hand),
        )
        .description("The picture of the sound in the full screen, also picked there.")
        .keywords(["spectrum", "bars", "ring", "wave"])
        .layout(SettingLayout::Below),
        Setting::new(
            "Colors",
            choice("Colors", named(&RAMPS), now.ramp, |to, ramp| to.ramp = ramp, hand),
        )
        .description("The colors it runs through from quiet to loud, each taken from the theme's own.")
        .layout(SettingLayout::Below),
        Setting::new(
            "Effect",
            choice(
                "Effect",
                named(&EFFECTS),
                now.effect,
                |to, effect| to.effect = effect,
                hand,
            ),
        )
        .description("A glow around what is lit, or trails behind it. Off while motion is reduced."),
        Setting::new("Delay", div().w(px(240.0)).child(delay))
            .description("Holds the picture back for a speaker that plays late, such as a wireless one.")
            .keywords(["bluetooth", "latency", "sync"]),
        switch(
            "Words in the full screen",
            "Open the full screen on the words of what plays, where it has them, rather than the picture.",
            now.lyrics,
            |to, on| to.lyrics = on,
            hand,
        )
        .keywords(["lyrics"]),
    ];
    SettingsSection::new("visualizer", "Visualizer", settings).icon(icons::AUDIO_LINES)
}

fn on_this_device(app: &Music, hand: &Hand) -> SettingsSection {
    let clears = |id: &'static str, label: &'static str, none: bool, act: fn(&mut Music)| {
        Button::new(id, label)
            .size(ControlSize::Sm)
            .outline()
            .disabled(none)
            .on_click(hand.press(move |app, _, _| act(app)))
    };
    let library = &app.library;
    let (kept, played, made) = (&library.downloads, library.history.len(), library.stations.len());
    let kept_says = match kept.len() {
        0 => "Nothing is downloaded.".to_owned(),
        count => format!(
            "{count} albums, {}.",
            format_bytes(kept.iter().map(|row| row.bytes).sum())
        ),
    };
    let made_says = match made {
        0 => "None yet.".to_owned(),
        count => format!("{count} started from artists, albums and songs."),
    };
    let settings = [
        Setting::new(
            "Downloads",
            clears("clear-downloads", "Remove all", kept.is_empty(), |app| {
                app.library.downloads.clear();
            }),
        )
        .description(kept_says),
        Setting::new(
            "Recently played",
            clears("clear-history", "Clear", played == 0, |app| app.library.history.clear()),
        )
        .description(format!("{played} songs, listed beside the queue.")),
        Setting::new(
            "Your stations",
            clears("clear-stations", "Remove all", made == 0, |app| {
                app.library.stations.clear()
            }),
        )
        .description(made_says),
        Setting::new(
            "Reset demo data",
            clears("reset", "Reset", false, |app| app.frame.resetting = true),
        )
        .description(
            "Puts the favorites, playlists, downloads, stations, history, queue and settings back as they were.",
        ),
    ];
    SettingsSection::new("library", "On this device", settings)
        .icon(icons::LIBRARY)
        .no_reset()
}

pub fn draw(app: &Music, section: SharedString, hand: &Hands<Music>, cx: &App) -> impl IntoElement + use<> {
    let now = &app.library.settings;
    let groups = [
        SettingsGroup::new(
            Some("Listening".into()),
            [playback(now, hand), bar(app, hand), visualizer(now, hand)],
        ),
        SettingsGroup::new(Some("Library".into()), [on_this_device(app, hand)]),
        SettingsGroup::new(Some("You".into()), [appearance_section::<Music>(cx)]),
    ];
    settings_dialog(app.frame(), section, groups, hand)
}
