//! The watch's settings, in a dialog over the page they were opened from.

use gpui::{App, IntoElement, SharedString};
use sokkel_gpui::{
    Button, ControlSize, Segment, Segmented, Setting, SettingLayout, SettingsGroup, SettingsSection, Switch, icons,
};
use tidevann_shared::{Demo as _, appearance_section, settings_dialog};

use crate::app::{Cameras, Hand};
use crate::data::{Look, Prefs};

/// How many seconds of a path may be drawn.
const TRAILS: [(u32, &str); 3] = [(0, "None"), (2, "2 s"), (5, "5 s")];

pub fn draw(app: &Cameras, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let prefs = &app.prefs;
    let switch = |id: &'static str, title: &'static str, says: &'static str, on, put: fn(&mut Prefs, bool)| {
        let turn = hand.hear(move |app: &mut Cameras, on: &bool, _, _| put(&mut app.prefs, *on));
        Setting::new(title, Switch::new(id, title).checked(on).on_change(turn)).description(says)
    };
    let looks = Look::ALL.map(|look| Segment::new(look.key(), look.word()));
    let look = Segmented::new("look", "Boxes", looks)
        .value(SharedString::from(prefs.look.key()))
        .on_change(hand.hear(|app, to: &SharedString, _, _| {
            if let Some(look) = Look::ALL.into_iter().find(|look| *to == look.key()) {
                app.prefs.look = look;
            }
        }));
    let trails = TRAILS.map(|(seconds, label)| Segment::new(seconds.to_string(), label));
    let trail = Segmented::new("trail", "Trails", trails)
        .value(SharedString::from(prefs.trail.to_string()))
        .on_change(hand.hear(|app, to: &SharedString, _, _| {
            if let Ok(seconds) = to.parse() {
                app.prefs.trail = seconds;
            }
        }));
    let finder = [
        Setting::new("Boxes", look)
            .description(
                "How each thing the finder sees is drawn over the picture: its whole outline, its corners, or a dot \
                 for a crowd.",
            )
            .keywords(["detection", "outline", "brackets", "marker"])
            .layout(SettingLayout::Below),
        Setting::new("Trails", trail).description("The seconds of each thing’s path drawn behind it."),
        switch(
            "ids",
            "Ids on the boxes",
            "Each box’s tag also says the finder’s id for it, as the alerts name it.",
            prefs.ids,
            |prefs, on| prefs.ids = on,
        ),
        switch(
            "zones",
            "Zones on the picture",
            "Draws each camera’s zones over its live picture. They are always drawn while one is edited.",
            prefs.zones,
            |prefs, on| prefs.zones = on,
        ),
    ];
    let tour = Button::new("tour", "Take the tour")
        .size(ControlSize::Sm)
        .outline()
        .on_click(hand.press(|app, _, _| {
            app.go("wall");
            app.touring = true;
        }));
    let alerts = [
        switch(
            "toasts",
            "Tell critical alerts",
            "A notice in the corner as a critical zone is entered, beside the count on the bell.",
            prefs.toasts,
            |prefs, on| prefs.toasts = on,
        )
        .keywords(["notification", "toast"]),
        Setting::new("The tour", tour).description("The few steps shown on a first visit, over the page again."),
    ];
    let watch = [
        SettingsSection::new("finder", "Finder", finder).icon(icons::SCAN_SEARCH),
        SettingsSection::new("alerts", "Alerts", alerts).icon(icons::BELL),
    ];
    let groups = [
        SettingsGroup::new(Some("Watch".into()), watch),
        SettingsGroup::new(Some("You".into()), [appearance_section::<Cameras>(cx)]),
    ];
    settings_dialog(&app.frame, section, groups, hand)
}
