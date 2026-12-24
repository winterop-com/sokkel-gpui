//! The person's settings, in a dialog over the page they were opened from.

use gpui::{App, IntoElement, SharedString};
use sokkel_gpui::{Segment, Segmented, Select, Setting, SettingLayout, SettingsGroup, SettingsSection, Switch, icons};
use tidevann_shared::{appearance_section, demo_section, settings_dialog};

use crate::app::{Hand, Metrics};
use crate::choice::{Choice, options, segments};
use crate::model::{Keep, Prefs, ReadsIn};
use crate::query::{INTERVALS, Preset};

fn switch(title: &'static str, on: bool, put: fn(&mut Prefs, bool), hand: &Hand) -> Setting {
    let turned = hand.hear(move |app, on: &bool, _, _| put(&mut app.prefs, *on));
    Setting::new(title, Switch::new(title, title).checked(on).on_change(turned)).layout(SettingLayout::Trailing)
}

pub fn draw(app: &Metrics, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let prefs = &app.prefs;
    let range = Select::new("range", "Range", options(Preset::ALL))
        .value(SharedString::from(prefs.range.word()))
        .on_change(hand.hear(|app, word: &SharedString, _, _| {
            if let Some(range) = Preset::named(word) {
                app.prefs.range = range;
                app.at = app.scraped;
            }
        }));
    let refresh = INTERVALS.map(|seconds| {
        let label = if seconds == 0 {
            "Off".to_owned()
        } else {
            format!("{seconds}s")
        };
        Segment::new(seconds.to_string(), label)
    });
    let refresh = Segmented::new("refresh", "Auto refresh", refresh)
        .value(SharedString::from(prefs.refresh.to_string()))
        .on_change(hand.hear(|app, seconds: &SharedString, _, _| {
            app.prefs.refresh = seconds.parse().unwrap_or(0);
        }));
    let reads_in = segments(
        "Time zone",
        ReadsIn::ALL,
        prefs.reads_in,
        hand,
        |app, reads_in, _, _| {
            app.prefs.reads_in = reads_in;
        },
    );
    let keep = segments("Keep fired alerts", Keep::ALL, prefs.keep, hand, |app, keep, _, _| {
        app.prefs.keep = keep;
    });
    let dashboards = [
        Setting::new("Range", range)
            .description("What a dashboard covers when its link names no range.")
            .keywords(["time", "default"]),
        Setting::new("Auto refresh", refresh)
            .description("How often a dashboard reads the source again when its link says nothing.")
            .keywords(["live", "interval"]),
        Setting::new("Time zone", reads_in)
            .description("Where the times on the axes, the logs and the alerts are read.")
            .keywords(["utc", "clock"]),
    ];
    let alerts = [
        switch("Evaluate rules", prefs.evaluate, |prefs, on| prefs.evaluate = on, hand).description(
            "Read every rule against the source each second. Off, nothing fires and what fires now resolves.",
        ),
        switch(
            "Say when a rule fires",
            prefs.notify,
            |prefs, on| prefs.notify = on,
            hand,
        )
        .description("A note in the corner when a rule fires and when it resolves.")
        .keywords(["toast", "notification"]),
        Setting::new("Keep fired alerts", keep)
            .description("Resolved alerts older than this leave the list.")
            .keywords(["history"]),
    ];
    let groups = [
        SettingsGroup::new(
            Some("Preferences".into()),
            [
                SettingsSection::new("dashboards", "Dashboards", dashboards).icon(icons::LAYOUT_DASHBOARD),
                SettingsSection::new("alerts", "Alerts", alerts).icon(icons::BELL),
                appearance_section::<Metrics>(cx),
            ],
        ),
        SettingsGroup::new(
            Some("This demo".into()),
            [demo_section(
                "Puts the dashboards, the rules, what fired and these preferences back as they first were.",
                hand,
            )],
        ),
    ];
    settings_dialog(&app.frame, section, groups, hand)
}
