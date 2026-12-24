//! The settings, in a dialog over the page they were opened from.

use gpui::{App, IntoElement, SharedString};
use sokkel_gpui::{Button, ControlSize, Setting, SettingsGroup, SettingsSection, Switch, icons};
use tidevann_shared::{appearance_section, settings_dialog};

use crate::app::{Hand, Records};

pub fn draw(app: &Records, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let keep = Switch::new("keep-place", "Keep the place chosen")
        .checked(app.prefs.keep_place)
        .on_change(hand.hear(|app, on: &bool, _, _| app.prefs.keep_place = *on));
    let answers = Switch::new("answers", "The server answers")
        .checked(!app.backend.down)
        .on_change(hand.hear(|app, on: &bool, _, cx| {
            app.backend.down = !on;
            app.check(cx);
        }));
    let reset = Button::new("reset", "Reset")
        .size(ControlSize::Sm)
        .outline()
        .on_click(hand.press(|app, _, _| app.frame.resetting = true));
    let forms = [Setting::new("Keep the place chosen", keep)
        .description("The next form opens reporting from the place the last one was filed for.")];
    let demo = [
        Setting::new("The server answers", answers)
            .description(
                "Turn it off to see the app with a server that does not answer: the banner and the top bar say so, \
                 pages keep what they read before, and nothing can be filed, sent on, changed or asked of the API.",
            )
            .keywords(["offline", "outage"]),
        Setting::new("Reset the demo data", reset)
            .description("Puts back the responses and households the demo starts with."),
    ];
    let sections = [
        appearance_section::<Records>(cx),
        SettingsSection::new("forms", "Forms", forms).icon(icons::CLIPBOARD_LIST),
        SettingsSection::new("demo", "Demo server", demo)
            .icon(icons::SERVER_COG)
            .no_reset(),
    ];
    settings_dialog(&app.frame, section, [SettingsGroup::new(None, sections)], hand)
}
