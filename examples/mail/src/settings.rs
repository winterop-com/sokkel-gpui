//! How mail is read and written, in a dialog over the page it was opened from.

use gpui::{Context, SharedString, Window, prelude::*};
use sokkel_gpui::{
    Fielded as _, Segment, Segmented, Setting, SettingLayout, SettingsGroup, SettingsSection, Switch, TextField, icons,
};
use tidevann_shared::{appearance_section, settings_dialog};

use crate::app::{Hand, Mail};
use crate::model::{Pane, Prefs};

/// One of a few, side by side: each value and its label, and what it sets.
fn choose<T: Copy + PartialEq + 'static, const N: usize>(
    title: &'static str,
    description: &'static str,
    options: [(T, &'static str); N],
    now: T,
    put: fn(&mut Prefs, T),
    hand: &Hand,
) -> Setting {
    let chosen = options.iter().find(|(value, _)| *value == now).map(|(_, label)| *label);
    let control = Segmented::new(title, title, options.map(|(_, label)| Segment::new(label, label)))
        .value(chosen.map(SharedString::from))
        .on_change(hand.hear(move |app, to: &SharedString, _, _| {
            if let Some((value, _)) = options.iter().find(|(_, label)| to == label) {
                put(&mut app.prefs, *value);
            }
        }));
    Setting::new(title, control).description(description)
}

pub fn draw(
    app: &mut Mail,
    section: SharedString,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Mail>,
) -> impl IntoElement + use<> {
    let signature = app.signature(window, cx);
    let prefs = &app.prefs;
    let mark = Switch::new("mark-read", "Mark as read when opened")
        .checked(prefs.mark_read)
        .on_change(hand.hear(|app, on: &bool, _, _| {
            app.prefs.mark_read = *on;
            app.read_open();
        }));
    let reading = [
        choose(
            "Density",
            "Comfortable gives each conversation three lines in the list; compact sets each on one, so more fit.",
            [(false, "Comfortable"), (true, "Compact")],
            prefs.compact,
            |prefs, compact| prefs.compact = compact,
            hand,
        ),
        choose(
            "Reading pane",
            "Where an open conversation is read: beside the list, under it, or in its place.",
            [(Pane::Right, "Right"), (Pane::Below, "Below"), (Pane::Off, "Off")],
            prefs.pane,
            |prefs, pane| prefs.pane = pane,
            hand,
        )
        .keywords(["split", "preview"]),
        Setting::new("Mark as read when opened", mark)
            .description("Off, a conversation stays unread until it is marked read."),
    ];
    let writing = [
        Setting::new(
            "Signature",
            TextField::area(&signature, "Signature").hide_label().rows(3),
        )
        .description("Put under every new letter, reply and forward. Leave it empty for none.")
        .layout(SettingLayout::Below),
        choose(
            "Undo send",
            "How long a sent letter waits before it goes, while Undo can still call it back.",
            [(5, "5 s"), (10, "10 s"), (20, "20 s"), (30, "30 s")],
            prefs.undo,
            |prefs, undo| prefs.undo = undo,
            hand,
        ),
    ];
    let mail = [
        SettingsSection::new("reading", "Reading", reading).icon(icons::BOOK_OPEN),
        SettingsSection::new("writing", "Writing", writing).icon(icons::PEN_LINE),
    ];
    let groups = [
        SettingsGroup::new(Some("Mail".into()), mail),
        SettingsGroup::new(Some("You".into()), [appearance_section::<Mail>(cx)]),
    ];
    settings_dialog(&app.frame, section, groups, hand)
}
