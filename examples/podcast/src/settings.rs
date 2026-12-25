//! The listener's settings, in a dialog over the page they were opened from.

use gpui::{App, IntoElement, SharedString};
use sokkel_gpui::{Segment, Segmented, Setting, SettingsGroup, SettingsSection, Switch, icons};
use tidevann_shared::{Demo as _, appearance_section, settings_dialog};

use crate::app::{Asked, Hand, Podcast};
use crate::backend::Prefs;
use crate::parts::small;
use crate::player_bar::RATES;

const SKIPS: [u32; 3] = [10, 15, 30];

/// One of a few choices, side by side under their names.
fn choice<T: Copy + PartialEq + 'static>(
    label: &'static str,
    choices: impl IntoIterator<Item = (T, String)>,
    now: T,
    put: fn(&mut Prefs, T),
    hand: &Hand,
) -> Segmented {
    let choices: Vec<(T, SharedString)> = choices.into_iter().map(|(one, word)| (one, word.into())).collect();
    let segments: Vec<_> = choices
        .iter()
        .map(|(_, word)| Segment::new(word.clone(), word.clone()))
        .collect();
    let chosen = choices
        .iter()
        .find(|(one, _)| *one == now)
        .map(|(_, word)| word.clone());
    Segmented::new(label, label, segments)
        .value(chosen)
        .on_change(hand.hear(move |app: &mut Podcast, to: &SharedString, _, _| {
            if let Some((one, _)) = choices.iter().find(|(_, word)| word == to) {
                put(&mut app.podcasts.prefs, *one);
            }
        }))
}

fn switch(
    title: &'static str,
    says: &'static str,
    keywords: &[&'static str],
    on: bool,
    put: fn(&mut Prefs, bool),
    hand: &Hand,
) -> Setting {
    let turn = hand.hear(move |app: &mut Podcast, on: &bool, _, _| put(&mut app.podcasts.prefs, *on));
    Setting::new(title, Switch::new(title, title).checked(on).on_change(turn))
        .description(says)
        .keywords(keywords.iter().copied())
}

fn playback(now: &Prefs, hand: &Hand) -> SettingsSection {
    let speeds = RATES.map(|rate| (rate, format!("{rate}x")));
    let skips = SKIPS.map(|seconds| (seconds, format!("{seconds} s")));
    let settings = [
        Setting::new(
            "Default speed",
            choice("Default speed", speeds, now.speed, |to, speed| to.speed = speed, hand),
        )
        .description("The speed a new episode starts at. The player changes it for the episode playing.")
        .keywords(["rate", "faster", "slower"]),
        Setting::new(
            "Skip back and forward",
            choice(
                "Skip back and forward",
                skips,
                now.skip,
                |to, skip| to.skip = skip,
                hand,
            ),
        )
        .description("How far the skip buttons and the arrow keys move.")
        .keywords(["seconds", "jump"]),
        switch(
            "Continue with the queue",
            "When an episode ends, the next in the queue plays.",
            &["autoplay", "next"],
            now.continue_queue,
            |to, on| to.continue_queue = on,
            hand,
        ),
    ];
    SettingsSection::new("playback", "Playback", settings).icon(icons::CIRCLE_PLAY)
}

fn new_episodes(now: &Prefs, hand: &Hand) -> SettingsSection {
    let settings = [
        switch(
            "Put new episodes in New",
            "Episodes of the shows you follow wait in New until you play or archive them.",
            &["inbox"],
            now.inbox,
            |to, on| to.inbox = on,
            hand,
        ),
        switch(
            "Download new episodes",
            "New episodes of the shows you follow download as they come out.",
            &["offline", "automatic"],
            now.auto_download,
            |to, on| to.auto_download = on,
            hand,
        ),
        switch(
            "Archive once played",
            "An episode leaves New when it has played to the end or is marked played.",
            &["inbox", "played"],
            now.archive_played,
            |to, on| to.archive_played = on,
            hand,
        ),
    ];
    SettingsSection::new("episodes", "New episodes", settings).icon(icons::DOWNLOAD)
}

fn data(app: &Podcast, hand: &Hand) -> SettingsSection {
    let clear = small("clear-stats", "Clear")
        .disabled(app.podcasts.listens.is_empty())
        .on_click(hand.press(|app, _, _| app.asked = Some(Asked::ClearStats)));
    let reset = small("reset", "Reset").on_click(hand.press(|app, _, _| app.frame.resetting = true));
    let settings = [
        Setting::new("Clear the stats", clear)
            .description("Forgets the time listened and the episodes finished.")
            .keywords(["history", "listened"]),
        Setting::new("Reset the demo data", reset)
            .description("Puts back the shows, episodes, queue and settings as they started.")
            .keywords(["seed", "start over"]),
    ];
    SettingsSection::new("data", "Data", settings)
        .icon(icons::DATABASE)
        .no_reset()
}

pub fn draw(app: &Podcast, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let now = &app.podcasts.prefs;
    let groups = [
        SettingsGroup::new(Some("Listening".into()), [playback(now, hand), new_episodes(now, hand)]),
        SettingsGroup::new(Some("App".into()), [appearance_section::<Podcast>(cx), data(app, hand)]),
    ];
    settings_dialog(app.frame(), section, groups, hand)
}
