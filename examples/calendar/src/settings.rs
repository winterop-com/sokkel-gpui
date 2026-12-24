//! The calendar's settings: its weeks and views, its hours and zone, and the look.

use gpui::{App, IntoElement, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    Segment, Segmented, SelectField, SelectOption, Setting, SettingLayout, SettingsGroup, SettingsSection, Switch,
    icons, row,
};
use tidevann_shared::{appearance_section, settings_dialog};

use crate::app::{Calendar, Hand};
use crate::data::ZONES;
use crate::prefs::{Prefs, View};

fn put(hand: &Hand, put: fn(&mut Prefs, &str)) -> impl Fn(&SharedString, &mut gpui::Window, &mut App) + 'static {
    hand.hear(move |app, value: &SharedString, _, cx| app.set_prefs(cx, |prefs| put(prefs, value)))
}

fn hours(from: u32, to: u32) -> impl Iterator<Item = SelectOption> {
    (from..to).map(|hour| SelectOption::new(hour.to_string(), format!("{hour:02}:00")))
}

fn zones(but: &str) -> Vec<SelectOption> {
    let zones = ZONES.iter().filter(|(id, _)| *id != but);
    zones
        .map(|(id, label)| SelectOption::new(*id, *label).detail(*id))
        .collect()
}

pub fn draw(app: &Calendar, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let prefs = &app.prefs;
    let value = |value: &str| SharedString::from(value.to_owned());
    let opens = Segmented::new(
        "default-view",
        "Opens on",
        View::ALL.map(|view| Segment::new(view.id(), view.label())),
    )
    .value(SharedString::from(prefs.default_view.id()))
    .on_change(put(hand, |prefs, id| {
        prefs.default_view = View::of(id).unwrap_or(prefs.default_view);
    }));
    let week = Segmented::new(
        "week-start",
        "Week starts on",
        [Segment::new("1", "Monday"), Segment::new("0", "Sunday")],
    )
    .value(SharedString::from(if prefs.sunday_first { "0" } else { "1" }))
    .on_change(put(hand, |prefs, day| prefs.sunday_first = day == "0"));
    let weekends = Switch::new("weekends", "Weekends")
        .checked(prefs.weekends)
        .on_change(hand.hear(|app, on: &bool, _, cx| app.set_prefs(cx, |prefs| prefs.weekends = *on)));
    let views = [
        Setting::new("Opens on", opens).description("The view the calendar shows when it opens."),
        Setting::new("Week starts on", week)
            .description("The first day of the week in the week, the month and the mini month."),
        Setting::new("Weekends", weekends).description("Saturday and Sunday in the week view."),
    ];
    let hour = |id: &'static str, label: &'static str, now: u32, options: Vec<SelectOption>, set| {
        let field = SelectField::new(id, label, options)
            .value(SharedString::from(now.to_string()))
            .on_change(put(hand, set));
        div().w(px(120.0)).child(field)
    };
    let working = row()
        .gap(px(12.0))
        .child(hour(
            "day-start",
            "From",
            prefs.day_start,
            hours(0, 23).collect(),
            |prefs, hour| {
                let hour = hour.parse().unwrap_or(prefs.day_start);
                prefs.day_start = hour.min(prefs.day_end - 1);
            },
        ))
        .child(hour(
            "day-end",
            "To",
            prefs.day_end,
            hours(1, 24).collect(),
            |prefs, hour| {
                let hour = hour.parse().unwrap_or(prefs.day_end);
                prefs.day_end = hour.max(prefs.day_start + 1);
            },
        ));
    let zone = SelectField::new("zone", "Zone", zones(""))
        .value(value(&prefs.zone))
        .on_change(put(hand, |prefs, zone| zone.clone_into(&mut prefs.zone)));
    let none = SelectOption::new("", "None");
    let second = SelectField::new("second-zone", "Zone", [none].into_iter().chain(zones(&prefs.zone)))
        .value(value(&prefs.second_zone))
        .on_change(put(hand, |prefs, zone| zone.clone_into(&mut prefs.second_zone)));
    let hours = [
        Setting::new("Working hours", working)
            .description(
                "The day and the week open at the first hour and shade the hours outside them, and a new event is \
                 placed inside them.",
            )
            .layout(SettingLayout::Below),
        Setting::new("Time zone", zone)
            .description(
                "Every time is shown and typed in it. An event that repeats keeps to the clock it was made on.",
            )
            .keywords(["timezone", "clock"])
            .layout(SettingLayout::Below),
        Setting::new("Second time zone", second)
            .description("Its hours stand beside the first in the day and the week.")
            .keywords(["timezone", "clock"])
            .layout(SettingLayout::Below),
    ];
    let groups = [
        SettingsGroup::new(
            Some("Calendar".into()),
            [
                SettingsSection::new("calendar", "Views", views).icon(icons::CALENDAR_DAYS),
                SettingsSection::new("hours", "Hours and zone", hours).icon(icons::CLOCK),
            ],
        ),
        SettingsGroup::new(Some("You".into()), [appearance_section::<Calendar>(cx)]),
    ];
    settings_dialog(&app.frame, section, groups, hand)
}
