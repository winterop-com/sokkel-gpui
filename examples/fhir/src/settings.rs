//! The settings, in a dialog over the page they were opened from.

use gpui::{App, IntoElement, SharedString};
use sokkel_gpui::{Button, ControlSize, Segment, Segmented, Setting, SettingsGroup, SettingsSection, Switch, icons};
use tidevann_shared::{appearance_section, settings_dialog};

use crate::app::{Fhir, Hand};
use crate::ui::{Prefs, TextSize};

fn toggle(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    on: bool,
    put: fn(&mut Prefs, bool),
    hand: &Hand,
) -> Setting {
    let switch = Switch::new(id, title)
        .checked(on)
        .on_change(hand.hear(move |app, on: &bool, _, cx| app.set_prefs(cx, |prefs| put(prefs, *on))));
    Setting::new(title, switch).description(description)
}

fn editors(prefs: &Prefs, hand: &Hand) -> SettingsSection {
    let size = Segmented::new(
        "size",
        "Text size",
        [Segment::new("small", "Small"), Segment::new("regular", "Regular")],
    )
    .value(SharedString::from(match prefs.size {
        TextSize::Small => "small",
        TextSize::Regular => "regular",
    }))
    .on_change(hand.hear(|app, to: &SharedString, _, cx| {
        let size = if to == "small" {
            TextSize::Small
        } else {
            TextSize::Regular
        };
        app.set_prefs(cx, |prefs| prefs.size = size);
    }));
    let settings = [
        toggle(
            "line-numbers",
            "Line numbers",
            "Number the lines of every editor.",
            prefs.line_numbers,
            |prefs, on| prefs.line_numbers = on,
            hand,
        ),
        toggle(
            "wrap",
            "Wrap long lines",
            "Fold long lines at the editor\u{2019}s edge instead of scrolling sideways.",
            prefs.wrap,
            |prefs, on| prefs.wrap = on,
            hand,
        ),
        Setting::new("Text size", size).description("Small fits more of a resource; regular reads easier."),
    ];
    SettingsSection::new("editors", "Editors", settings).icon(icons::SQUARE_CODE)
}

fn tools(prefs: &Prefs, hand: &Hand) -> SettingsSection {
    let sizes = ["10", "20", "50"].map(|size| Segment::new(size, size));
    let size = Segmented::new("page-size", "Matches per page", sizes)
        .value(SharedString::from(prefs.page_size.to_string()))
        .on_change(hand.hear(|app, to: &SharedString, _, cx| {
            if let Ok(size) = to.parse() {
                app.set_prefs(cx, |prefs| prefs.page_size = size);
            }
        }));
    let settings = [
        toggle(
            "live",
            "Evaluate as typed",
            "Off, an expression is evaluated only on Evaluate or Mod-Enter.",
            prefs.live,
            |prefs, on| prefs.live = on,
            hand,
        ),
        Setting::new("Matches per page", size)
            .description("How many matches a search returns when the query gives no _count."),
    ];
    SettingsSection::new("tools", "FHIRPath and search", settings).icon(icons::BRACES)
}

fn demo(hand: &Hand) -> SettingsSection {
    let reset = Button::new("reset", "Reset")
        .size(ControlSize::Sm)
        .outline()
        .on_click(hand.press(|app, _, _| app.frame.resetting = true));
    let reset = Setting::new("Reset the demo data", reset)
        .description("Puts back the resources and versions the server starts with, and drops unsaved edits.");
    SettingsSection::new("demo", "Demo server", [reset])
        .icon(icons::DATABASE)
        .no_reset()
}

pub fn draw(app: &Fhir, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let sections = [
        appearance_section::<Fhir>(cx),
        editors(&app.prefs, hand),
        tools(&app.prefs, hand),
        demo(hand),
    ];
    settings_dialog(&app.frame, section, [SettingsGroup::new(None, sections)], hand)
}
