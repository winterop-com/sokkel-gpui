//! The watch's settings, in a dialog over the page they were opened from: where the aircraft come
//! from, how the map paints them, the units, and the look.

use gpui::{App, Context, IntoElement, SharedString};
use sokkel_gpui::{
    LinkedText, Segment, Segmented, Setting, SettingLayout, SettingsGroup, SettingsSection, Switch, TextLinkVariant,
    icons, open_link,
};
use tidevann_shared::{appearance_section, demo_section, settings_dialog};

use crate::app::{Flights, Hand};
use crate::live;
use crate::prefs::{ColorBy, Coordinates, Prefs, Source, Times, Units};

/// A few choices beside each other: each value and its label, and what the one pressed sets.
fn choose<T: Copy + PartialEq + 'static>(
    id: &'static str,
    title: &'static str,
    options: impl IntoIterator<Item = (T, &'static str)>,
    chosen: T,
    put: fn(&mut Prefs, T),
    hand: &Hand,
) -> Setting {
    let (values, labels): (Vec<T>, Vec<&'static str>) = options.into_iter().unzip();
    let segments = labels.into_iter().enumerate();
    let segments = segments.map(|(at, label)| Segment::new(at.to_string(), label));
    let chosen = values.iter().position(|value| *value == chosen);
    let choice = Segmented::new(id, title, segments.collect::<Vec<_>>())
        .value(chosen.map(|at| SharedString::from(at.to_string())))
        .on_change(hand.hear(move |app, at: &SharedString, _, cx| {
            if let Some(value) = at.parse().ok().and_then(|at: usize| values.get(at)) {
                app.set(|prefs| put(prefs, *value), cx);
            }
        }));
    Setting::new(title, choice)
}

fn switch(id: &'static str, title: &'static str, on: bool, put: fn(&mut Prefs, bool), hand: &Hand) -> Setting {
    let turn = move |app: &mut Flights, on: &bool, _: &mut _, cx: &mut Context<Flights>| {
        app.set(|prefs| put(prefs, *on), cx);
    };
    let switch = Switch::new(id, title).checked(on).on_change(hand.hear(turn));
    Setting::new(title, switch).layout(SettingLayout::Trailing)
}

/// Whose data live is, with links to its page and its license.
fn attribution() -> LinkedText {
    let inline = TextLinkVariant::Inline;
    LinkedText::new("attribution")
        .text("Aircraft data from ")
        .link_as(inline, "adsb.lol", |_, window, cx| open_link(live::PAGE, window, cx))
        .text(", under the ")
        .link_as(inline, "Open Database License", |_, window, cx| {
            open_link(live::LICENSE, window, cx);
        })
        .text(".")
}

fn source(app: &Flights, hand: &Hand) -> SettingsSection {
    let prefs = &app.prefs;
    let mut from = choose(
        "source",
        "Aircraft from",
        [(Source::Simulated, "Simulated"), (Source::Live, "Live")],
        prefs.source,
        |prefs, source| prefs.source = source,
        hand,
    )
    .description(match prefs.source {
        Source::Live => "The aircraft in the map's area, read from adsb.lol's public API.",
        Source::Simulated => {
            "The simulation: Tidevann flights between the cities of the region, the same every day. Live reads the \
             aircraft in the map's area from adsb.lol's public API."
        }
    })
    .keywords(["live", "simulated", "feed", "adsb", "api"])
    .layout(SettingLayout::Below);
    if prefs.source == Source::Live {
        from = from.note_element(attribution());
    }
    let limit = "How often the live feed is read. The API keeps each user to a few hundred reads a day";
    let interval = choose(
        "interval",
        "Read live every",
        [(15, "15 s"), (30, "30 s"), (60, "1 min")],
        prefs.interval,
        |prefs, interval| prefs.interval = interval,
        hand,
    )
    .description(match app.feed.remaining {
        None => format!("{limit}."),
        Some(left) => format!("{limit}; {left} are left today."),
    });
    let running = switch(
        "running",
        "Keep reading",
        prefs.running,
        |prefs, on| prefs.running = on,
        hand,
    )
    .description("Off holds every aircraft where it is until it is turned on again.")
    .keywords(["pause", "resume"]);
    SettingsSection::new("source", "Source", [from, interval, running]).icon(icons::RADIO)
}

fn map(prefs: &Prefs, hand: &Hand) -> SettingsSection {
    let color = choose(
        "color",
        "Color aircraft by",
        [(ColorBy::Altitude, "Altitude"), (ColorBy::Affiliation, "Affiliation")],
        prefs.color_by,
        |prefs, by| prefs.color_by = by,
        hand,
    )
    .description("Their altitude band, or whose they are: Tidevann's own, others, or no callsign.");
    let trail = choose(
        "trail",
        "Trails",
        [(0, "Off"), (2, "2 min"), (5, "5 min"), (10, "10 min")],
        prefs.trail,
        |prefs, minutes| prefs.trail = minutes,
        hand,
    )
    .description("How far back each aircraft's trail reaches.")
    .layout(SettingLayout::Below);
    let labels = switch(
        "labels",
        "Callsigns on the map",
        prefs.labels,
        |prefs, on| prefs.labels = on,
        hand,
    )
    .description("Writes each aircraft's callsign beside it where there is room.");
    SettingsSection::new("map", "Map", [color, trail, labels]).icon(icons::MAP)
}

fn units(prefs: &Prefs, hand: &Hand) -> SettingsSection {
    let units = choose(
        "units",
        "Units",
        [(Units::Aviation, "ft, kn, NM"), (Units::Metric, "m, km/h, km")],
        prefs.units,
        |prefs, units| prefs.units = units,
        hand,
    )
    .description("Altitudes, speeds and distances, the ruler and the scale included.");
    let coordinates = choose(
        "coordinates",
        "Coordinates",
        [
            (Coordinates::Decimal, "Decimal"),
            (Coordinates::Dms, "Degrees, minutes"),
        ],
        prefs.coordinates,
        |prefs, coordinates| prefs.coordinates = coordinates,
        hand,
    )
    .description("How positions are written.");
    let times = choose(
        "times",
        "Times in",
        [(Times::Utc, "UTC"), (Times::Local, "Local")],
        prefs.times,
        |prefs, times| prefs.times = times,
        hand,
    )
    .description("The zone the foot strip and the history write times in.");
    SettingsSection::new("units", "Units", [units, coordinates, times]).icon(icons::RULER)
}

pub fn draw(app: &Flights, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let groups = [
        SettingsGroup::new(Some("Watch".into()), [source(app, hand), map(&app.prefs, hand)]),
        SettingsGroup::new(
            Some("You".into()),
            [units(&app.prefs, hand), appearance_section::<Flights>(cx)],
        ),
        SettingsGroup::new(
            Some("Demo".into()),
            [demo_section("Puts every setting back as the demo started.", hand)],
        ),
    ];
    settings_dialog(&app.frame, section, groups, hand)
}
