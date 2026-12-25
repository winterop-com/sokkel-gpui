//! The preferences, in a dialog over the page they were opened from.

use gpui::{App, IntoElement, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    NumberField, Segment, Segmented, Setting, SettingsGroup, SettingsSection, Switch, Typed as _, icons,
};
use tidevann_shared::{appearance_section, demo_section, settings_dialog};

use crate::app::{Cut, Hand};
use crate::model::{ExportSize, Prefs};

/// How long a new title may run, in seconds.
const TITLE: (f64, f64) = (1.0, 30.0);

pub fn draw(app: &Cut, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let prefs = &app.prefs;
    let switch = |id: &'static str, title: &'static str, says: &'static str, on, put: fn(&mut Prefs, bool)| {
        let turn = hand.hear(move |app: &mut Cut, on: &bool, _, cx| {
            put(&mut app.prefs, *on);
            app.prefs_changed(cx);
        });
        Setting::new(title, Switch::new(id, title).checked(on).on_change(turn)).description(says)
    };
    let playback = [
        switch(
            "loop",
            "Loop",
            "Play from the start again on reaching the end of the edit.",
            prefs.looping,
            |prefs, on| prefs.looping = on,
        )
        .keywords(["repeat", "again"]),
        switch(
            "light-preview",
            "Light preview",
            "Draw the preview at half its size, for a slower machine. The export is not changed.",
            prefs.light_preview,
            |prefs, on| prefs.light_preview = on,
        )
        .keywords(["quality", "resolution", "fast"]),
    ];
    let title_length = NumberField::new("title-length", "New title length")
        .step(0.5)
        .suffix("s")
        .bare()
        .value(prefs.title_length)
        .min(TITLE.0)
        .max(TITLE.1)
        .on_change(hand.hear(|app, to: &Option<f64>, _, cx| {
            if let Some(seconds) = to.filter(|to| (TITLE.0..=TITLE.1).contains(to)) {
                app.prefs.title_length = seconds;
                app.prefs_changed(cx);
            }
        }));
    let editing = [
        switch(
            "snap",
            "Snap",
            "Clips snap to the edges of other clips and to the playhead while they are dragged.",
            prefs.snap,
            |prefs, on| prefs.snap = on,
        )
        .keywords(["magnet", "align"]),
        switch(
            "ripple",
            "Delete closes the gap",
            "Delete moves what follows on the track left into the gap, as Ripple delete does.",
            prefs.ripple_by_default,
            |prefs, on| prefs.ripple_by_default = on,
        )
        .keywords(["ripple", "remove"]),
        Setting::new("New title length", div().w(px(128.0)).child(title_length))
            .description("How long a title added from the bin runs.")
            .keywords(["caption", "text", "duration"]),
    ];
    let resolution = Segmented::new("size", "Resolution", sizes())
        .value(SharedString::from(prefs.export_size.key()))
        .on_change(hand.hear(|app, to: &SharedString, _, cx| {
            if let Some(size) = ExportSize::of(to) {
                app.prefs.export_size = size;
                app.prefs_changed(cx);
            }
        }));
    let export = [Setting::new("Resolution", resolution)
        .description("The size an export is drawn and encoded at. A larger one takes longer.")
        .keywords(["quality", "720p", "480p", "360p"])];
    let preferences = [
        SettingsSection::new("playback", "Playback", playback).icon(icons::PLAY),
        SettingsSection::new("editing", "Editing", editing).icon(icons::SCISSORS),
        SettingsSection::new("export", "Export", export).icon(icons::FILM),
        appearance_section::<Cut>(cx),
    ];
    let groups = [
        SettingsGroup::new(Some("Preferences".into()), preferences),
        SettingsGroup::new(
            Some("This demo".into()),
            [demo_section(
                "Puts the projects, their edits and these preferences back as they first were.",
                hand,
            )],
        ),
    ];
    settings_dialog(&app.frame, section, groups, hand)
}

/// The sizes an export can be made at.
pub fn sizes() -> [Segment; 3] {
    ExportSize::ALL.map(|size| Segment::new(size.key(), size.label()))
}
