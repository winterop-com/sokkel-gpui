//! The workbench's settings, in a dialog over the page they were opened from.

use gpui::{App, IntoElement, SharedString};
use sokkel_gpui::{Segment, Segmented, Setting, SettingsGroup, SettingsSection, Switch, icons};
use tidevann_shared::{appearance_section, demo_section, settings_dialog};

use crate::app::{Casework, Hand};
use crate::model::Prefs;

/// How often a collector may run, in seconds.
const EVERY: [(u32, &str); 3] = [(10, "10 s"), (30, "30 s"), (60, "1 min")];

pub fn draw(app: &Casework, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let prefs = &app.prefs;
    let switch = |id: &'static str, title: &'static str, says: &'static str, on, put: fn(&mut Prefs, bool)| {
        let turn = hand.hear(move |app: &mut Casework, on: &bool, _, _| app.set_prefs(|prefs| put(prefs, *on)));
        Setting::new(title, Switch::new(id, title).checked(on).on_change(turn)).description(says)
    };
    let options = EVERY.map(|(every, label)| Segment::new(every.to_string(), label));
    let every = Segmented::new("every", "Run every", options)
        .value(SharedString::from(prefs.every.to_string()))
        .on_change(hand.hear(|app, to: &SharedString, _, _| {
            if let Ok(every) = to.parse() {
                app.set_prefs(|prefs| prefs.every = every);
            }
        }));
    let collectors = [
        switch(
            "collecting",
            "Collect",
            "Whether the collectors read their sources at all. A paused source, or a closed case, rests either way.",
            prefs.collecting,
            |prefs, on| prefs.collecting = on,
        ),
        Setting::new("Run every", every)
            .description("How often a collector runs; each run takes the source that has waited longest."),
        switch(
            "notify",
            "Tell what happens",
            "Say in the corner when a collector sees something happen, such as a vessel near a site or a new filing.",
            prefs.notify,
            |prefs, on| prefs.notify = on,
        ),
    ];
    let report = [
        switch(
            "hashes",
            "Hashes",
            "List each cited capture’s SHA-256 beside it, so a reader can check it.",
            prefs.hashes,
            |prefs, on| prefs.hashes = on,
        ),
        switch(
            "entities",
            "Entities and links",
            "List the case’s entities and the links between them after the findings.",
            prefs.entities,
            |prefs, on| prefs.entities = on,
        ),
    ];
    let notes = [switch(
        "wrap",
        "Wrap lines",
        "Fold long lines at the editor’s edge instead of scrolling sideways.",
        prefs.wrap,
        |prefs, on| prefs.wrap = on,
    )];
    let work = [
        SettingsSection::new("collectors", "Collectors", collectors).icon(icons::RADAR),
        SettingsSection::new("report", "Report", report).icon(icons::FILE_TEXT),
        SettingsSection::new("notes", "Notes", notes).icon(icons::NOTEBOOK_PEN),
    ];
    let you = [
        appearance_section::<Casework>(cx),
        demo_section(
            "Put every case back as it started: its entities, evidence, notes and findings.",
            hand,
        ),
    ];
    let groups = [
        SettingsGroup::new(Some("Work".into()), work),
        SettingsGroup::new(Some("You".into()), you),
    ];
    settings_dialog(&app.frame, section, groups, hand)
}
