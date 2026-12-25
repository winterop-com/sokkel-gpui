//! The settings, in a dialog over the page they were opened from: how the boards are drawn, and
//! the look.

use gpui::{App, IntoElement, SharedString};
use sokkel_gpui::{Segment, Segmented, Setting, SettingsGroup, SettingsSection, Switch, icons};
use tidevann_shared::{appearance_section, settings_dialog};

use crate::app::{Departures, Hand, Settings};

pub const BOARDS: &str = "boards";
/// How many departures a board can show.
const ROWS: [&str; 3] = ["8", "12", "16"];

fn boards(settings: &Settings, hand: &Hand) -> SettingsSection {
    let switch = |id: &'static str, title: &'static str, on: bool, put: fn(&mut Settings, bool)| {
        Switch::new(id, title)
            .checked(on)
            .on_change(hand.hear(move |app, on: &bool, _, _| put(&mut app.settings, *on)))
    };
    let via = switch("via", "Stops", settings.via, |settings, on| settings.via = on);
    let languages = switch("languages", "Two languages", settings.two_languages, |settings, on| {
        settings.two_languages = on;
    });
    let rows = Segmented::new("rows", "Departures shown", ROWS.map(|rows| Segment::new(rows, rows)))
        .value(SharedString::from(settings.rows.to_string()))
        .on_change(hand.hear(|app, rows: &SharedString, _, _| {
            if let Ok(rows) = rows.parse() {
                app.settings.rows = rows;
            }
        }));
    SettingsSection::new(
        BOARDS,
        "Boards",
        [
            Setting::new("Stops", via).description(
                "Where each departure calls on the way. A troubled one says what is wrong in their place either way.",
            ),
            Setting::new("Two languages", languages).description(
                "The board’s head says Departures in Norwegian too, as a station shows it to travelers from abroad.",
            ),
            Setting::new("Departures shown", rows).description("How many a board lists."),
        ],
    )
    .icon(icons::TRAIN_FRONT)
}

pub fn draw(app: &Departures, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let groups = [
        SettingsGroup::new(Some("Trains".into()), [boards(&app.settings, hand)]),
        SettingsGroup::new(Some("You".into()), [appearance_section::<Departures>(cx)]),
    ];
    settings_dialog(&app.frame, section, groups, hand)
}
