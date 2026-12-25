//! The settings, in a dialog over the page they were opened from.

use gpui::{App, IntoElement, SharedString};
use sokkel_gpui::{Segment, Segmented, Setting, SettingLayout, SettingsGroup, SettingsSection, icons};
use tidevann_shared::{appearance_section, demo_section, settings_dialog};

use crate::app::{Hand, Workbench};
use crate::data::versions::{VERSIONS, version_named};

pub fn draw(app: &Workbench, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let versions = VERSIONS.map(|version| Segment::new(version, version));
    let version = Segmented::new("version", "Server version", versions)
        .value(SharedString::from(app.version))
        .on_change(hand.hear(|app, to: &SharedString, _, cx| app.run_as(version_named(to), cx)));
    let version = Setting::new("Server version", version)
        .description(
            "The version the simulated server runs. Each knows its own functions and variables: the editors color, \
             offer and check only those.",
        )
        .layout(SettingLayout::Below)
        .keywords(["version", "functions", "variables"].into_iter().chain(VERSIONS));
    let sections = [
        appearance_section::<Workbench>(cx),
        SettingsSection::new("server", "Server", [version]).icon(icons::SERVER_COG),
        demo_section(
            "Puts back the indicators, validation rules and program rules the demo starts with.",
            hand,
        ),
    ];
    settings_dialog(&app.frame, section, [SettingsGroup::new(None, sections)], hand)
}
