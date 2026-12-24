//! The person's settings, in a dialog over the page they were opened from.

use gpui::{App, IntoElement, SharedString};
use sokkel_gpui::{Segment, Segmented, Setting, SettingsGroup, SettingsSection, Switch, icons};
use tidevann_shared::{appearance_section, demo_section, settings_dialog};

use crate::app::{Dashboards, Hand};
use crate::model::{Pace, Prefs, keyed};

const CLOCKS: [bool; 2] = [false, true];

fn clock(twelve_hour: bool) -> &'static str {
    if twelve_hour { "12-hour" } else { "24-hour" }
}

fn switch(id: &'static str, title: &'static str, on: bool, put: fn(&mut Prefs, bool), hand: &Hand) -> Setting {
    let turned = hand.hear(move |app, on: &bool, _, _| put(&mut app.prefs, *on));
    Setting::new(title, Switch::new(id, title).checked(on).on_change(turned))
}

fn choice<T: Copy + 'static, const N: usize>(
    title: &'static str,
    all: &'static [T; N],
    word: fn(T) -> &'static str,
    now: T,
    put: fn(&mut Prefs, T),
    hand: &Hand,
) -> Setting {
    let control = Segmented::new(title, title, all.map(|one| Segment::new(word(one), word(one))))
        .value(SharedString::from(word(now)))
        .on_change(hand.hear(move |app, value: &SharedString, _, _| {
            if let Some(value) = keyed(all, word, value) {
                put(&mut app.prefs, value);
            }
        }));
    Setting::new(title, control)
}

pub fn draw(app: &Dashboards, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let prefs = &app.prefs;
    let live = [
        switch("live", "Follow live", prefs.live, |prefs, on| prefs.live = on, hand)
            .description("Read the source on every tick. Off, every widget holds still where it is.")
            .keywords(["pause", "stream"]),
        choice(
            "Reading",
            &Pace::ALL,
            Pace::label,
            prefs.pace,
            |prefs, pace| prefs.pace = pace,
            hand,
        )
        .description("How often the source is read while following live.")
        .keywords(["interval", "refresh", "tick"]),
        choice(
            "Clock",
            &CLOCKS,
            clock,
            prefs.twelve_hour,
            |prefs, twelve| prefs.twelve_hour = twelve,
            hand,
        )
        .description("How the times on the charts, the runs and the schedules are written.")
        .keywords(["time", "am", "pm"]),
    ];
    let editing = [switch(
        "confirm-cancel",
        "Ask before throwing edits away",
        prefs.confirm_cancel,
        |prefs, on| prefs.confirm_cancel = on,
        hand,
    )
    .description("Cancel asks first when a dashboard has edits that are not kept yet.")
    .keywords(["cancel", "confirm", "edit"])];
    let groups = [
        SettingsGroup::new(
            Some("Preferences".into()),
            [
                SettingsSection::new("live", "Live data", live).icon(icons::RADIO),
                SettingsSection::new("editing", "Editing", editing).icon(icons::LAYOUT_DASHBOARD),
                appearance_section::<Dashboards>(cx),
            ],
        ),
        SettingsGroup::new(
            Some("This demo".into()),
            [demo_section(
                "Puts the dashboards, their widgets, the to-do lists and these preferences back as they first were.",
                hand,
            )],
        ),
    ];
    settings_dialog(&app.frame, section, groups, hand)
}
