//! The person's settings, in a dialog over the page they were opened from.

use gpui::{App, IntoElement, SharedString, Window};
use sokkel_gpui::{Select, Setting, SettingLayout, SettingsGroup, SettingsSection, Switch, icons, tokens};
use tidevann_shared::{appearance_section, demo_section, settings_dialog};

use crate::app::{Hand, Visualizer};
use crate::pick::{palette_options, segments};
use crate::shape::formatter;

pub fn draw(
    app: &Visualizer,
    section: SharedString,
    hand: &Hand,
    window: &Window,
    cx: &App,
) -> impl IntoElement + use<> {
    let prefs = &app.prefs;
    let t = tokens(window, cx);
    let palette = Select::new("palette", "Colors", palette_options(&t))
        .value(SharedString::from(prefs.palette.clone()))
        .on_change(hand.hear(|app, id: &SharedString, _, cx| {
            app.set_prefs(|prefs| prefs.palette = id.to_string(), cx);
        }));
    let aggregate = segments("Combine figures by", prefs.aggregate, hand, |app, to, _, cx| {
        app.set_prefs(|prefs| prefs.aggregate = to, cx);
    });
    let suggest = Switch::new("suggest", "Suggest views")
        .checked(prefs.suggestions)
        .on_change(hand.hear(|app, on: &bool, _, cx| app.set_prefs(|prefs| prefs.suggestions = *on, cx)));
    let numbers = segments("Number format", prefs.numbers, hand, |app, to, _, cx| {
        app.set_prefs(|prefs| prefs.numbers = to, cx);
    });
    let decimals = segments("Decimals", prefs.decimals, hand, |app, to, _, cx| {
        app.set_prefs(|prefs| prefs.decimals = to, cx);
    });
    let charts = [
        Setting::new("Colors", palette)
            .description(
                "The palette every chart takes unless it picks its own: series, slices, a heatmap\u{2019}s and a \
                 map\u{2019}s shades.",
            )
            .keywords(["palette", "series", "swatches"]),
        Setting::new("Combine figures by", aggregate)
            .description("How a new chart combines the rows that fall in one place, until it is changed.")
            .keywords(["sum", "mean", "average", "aggregate"]),
        Setting::new("Suggest views", suggest)
            .layout(SettingLayout::Trailing)
            .description("Show views that suit the columns picked under the builder\u{2019}s preview.")
            .keywords(["recommend", "builder"]),
    ];
    let sample = formatter(prefs)(1_234_567.891);
    let written = [
        Setting::new("Number format", numbers)
            .description(format!(
                "How figures are written in charts, tables and tiles: 1234567.891 is written {sample}."
            ))
            .keywords(["thousands", "compact", "format"]),
        Setting::new("Decimals", decimals)
            .description("How many decimals every figure keeps; Auto keeps up to two, and drops trailing zeros.")
            .keywords(["precision", "rounding"]),
    ];
    let groups = [
        SettingsGroup::new(
            Some("Preferences".into()),
            [
                SettingsSection::new("charts", "Charts", charts).icon(icons::CHART_COLUMN),
                SettingsSection::new("numbers", "Numbers", written).icon(icons::HASH),
                appearance_section::<Visualizer>(cx),
            ],
        ),
        SettingsGroup::new(
            Some("This demo".into()),
            [demo_section(
                "Puts the datasets, charts, boards and these preferences back as they first were; what was imported \
                 here goes.",
                hand,
            )],
        ),
    ];
    settings_dialog(&app.frame, section, groups, hand)
}
