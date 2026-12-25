//! The watch's settings, over the page they were opened from: its units, what the map draws, the
//! simulated feed and the look.

use gpui::{App, Context, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Appearance, Button, ControlSize, Fielded as _, InputState, Scheme, Segmented, Setting, SettingLayout,
    SettingsGroup, SettingsSection, Switch, TextField, ThemePicker, appearance, icons, row, set_appearance, tokens,
};
use sokkel_gpui_maps::DistanceUnit;
use tidevann_shared::{Demo as _, settings_dialog};

use crate::app::{Hand, Harbor};
use crate::data::{Coordinates, Degrees, Settings};
use crate::pages::{choose, segments};

/// The theme a night watch wears, in its dark scheme.
const NIGHT: &str = "darkroom";

/// Whether the look is the night watch's.
pub fn is_night(window: &Window, cx: &App) -> bool {
    appearance(cx).theme == NIGHT && tokens(window, cx).dark
}

/// Puts the night watch's look on, or takes it off for the base theme as the system has it.
pub fn set_night(night: bool, cx: &mut App) {
    let (theme, scheme) = match night {
        true => (NIGHT.to_owned(), Scheme::Dark),
        false => (Appearance::default().theme, Scheme::System),
    };
    let look = appearance(cx).clone();
    set_appearance(Appearance { theme, scheme, ..look }, cx);
}

/// A setting turned on and off.
fn switch(
    id: &'static str,
    title: &'static str,
    says: &'static str,
    on: bool,
    put: impl Fn(&mut Settings, bool) + Copy + 'static,
    hand: &Hand,
) -> Setting {
    let turn = hand.hear(move |app, on: &bool, _, cx| app.set(|settings| put(settings, *on), cx));
    Setting::new(title, Switch::new(id, title).checked(on).on_change(turn)).description(says)
}

/// One of a few values of a setting.
fn pick<T: Copy + PartialEq + 'static>(
    id: &'static str,
    title: &'static str,
    options: impl IntoIterator<Item = (T, &'static str)>,
    chosen: T,
    put: impl Fn(&mut Settings, T) + Copy + 'static,
    hand: &Hand,
) -> Segmented {
    let put = move |app: &mut Harbor, value, cx: &mut Context<Harbor>| app.set(|settings| put(settings, value), cx);
    choose(id, title, segments(options), chosen, put, hand)
}

fn units(now: &Settings, hand: &Hand) -> SettingsSection {
    let unit = pick(
        "unit",
        "Distances",
        [
            (DistanceUnit::Km, "Kilometers"),
            (DistanceUnit::Mi, "Miles"),
            (DistanceUnit::Nmi, "Nautical miles"),
        ],
        now.unit,
        |settings, unit| settings.unit = unit,
        hand,
    );
    let coordinates = pick(
        "coordinates",
        "Positions",
        [(Coordinates::LatLon, "Lat, lon"), (Coordinates::Mgrs, "MGRS")],
        now.coordinates,
        |settings, coordinates| settings.coordinates = coordinates,
        hand,
    );
    let degrees = pick(
        "degrees",
        "Latitude and longitude",
        [(Degrees::Decimal, "Decimal"), (Degrees::Dms, "Degrees, minutes")],
        now.degrees,
        |settings, degrees| settings.degrees = degrees,
        hand,
    );
    let used = match now.coordinates {
        Coordinates::Mgrs => "Used when positions are written as lat, lon.",
        Coordinates::LatLon => "How each is written.",
    };
    SettingsSection::new(
        "units",
        "Units",
        [
            Setting::new("Distances", unit)
                .description("On the ruler, the task lines, the rings round harbor and a track’s facts.")
                .keywords(["km", "miles", "nautical"])
                .layout(SettingLayout::Below),
            Setting::new("Positions", coordinates)
                .description("Under the map and in a track’s facts. Go to takes either.")
                .keywords(["mgrs", "grid", "latitude", "longitude", "coordinates"]),
            Setting::new("Latitude and longitude", degrees).description(used),
        ],
    )
    .icon(icons::RULER)
}

fn map(now: &Settings, hand: &Hand) -> SettingsSection {
    let trails = switch(
        "trails",
        "Trails",
        "Where each track has been these twenty minutes.",
        now.trails,
        |settings, on| settings.trails = on,
        hand,
    );
    let names = switch(
        "labels",
        "Names",
        "Each track’s name beside it.",
        now.labels,
        |settings, on| settings.labels = on,
        hand,
    );
    let coverage = switch(
        "coverage",
        "Radar cover",
        "What the three radars reach, and rings round harbor.",
        now.coverage,
        |settings, on| settings.coverage = on,
        hand,
    );
    let links = switch(
        "links",
        "Task lines",
        "A line from each running task’s unit to its target, with how far and which way.",
        now.links,
        |settings, on| settings.links = on,
        hand,
    );
    SettingsSection::new("map", "Map", [trails, names, coverage, links]).icon(icons::LAYERS)
}

/// The seed as it is typed, and the button that takes it.
fn seed(now: &Settings, hand: &Hand, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let used = now.seed;
    let typed = window.use_keyed_state(("seed", used as usize), cx, move |window, cx| {
        let mut input = InputState::new(window, cx);
        input.set_value(used.to_string(), window, cx);
        input
    });
    let value = typed.read(cx).value().trim().parse().ok();
    let value = value.filter(|value| (1..1_000_000).contains(value));
    let field = TextField::new(&typed, "Seed")
        .hide_label()
        .numeric()
        .size(ControlSize::Sm)
        .error(value.is_none().then_some("A whole number from 1 to 999,999."));
    let take = hand.press(move |app, _, _| {
        if let Some(value) = value {
            app.show(None);
            app.sow(value);
        }
    });
    let take = Button::new("use-seed", "Use")
        .outline()
        .size(ControlSize::Sm)
        .disabled(value.is_none_or(|value| value == used))
        .on_click(take);
    row()
        .items_start()
        .gap(px(6.0))
        .child(div().w(px(96.0)).child(field))
        .child(take)
}

fn feed(now: &Settings, hand: &Hand, window: &mut Window, cx: &mut App) -> SettingsSection {
    let paused = switch(
        "paused",
        "Pause the feed",
        "Holds the clock and every track still.",
        now.paused,
        |settings, paused| settings.paused = paused,
        hand,
    );
    let speed = pick(
        "speed",
        "Speed",
        [(1, "1×"), (10, "10×"), (30, "30×"), (60, "60×")],
        now.speed,
        |settings, speed| settings.speed = speed,
        hand,
    );
    let restart = Button::new("restart", "Start again")
        .outline()
        .size(ControlSize::Sm)
        .on_click(hand.press(|app, _, cx| app.restart(cx)));
    SettingsSection::new(
        "feed",
        "Feed",
        [
            paused.keywords(["pause", "resume", "live"]),
            Setting::new("Speed", speed)
                .description("How much simulated time passes each second.")
                .keywords(["simulation", "fast"]),
            Setting::new("Seed", seed(now, hand, window, cx))
                .description(
                    "The same seed brings the same contacts at the same moments. A new one starts the waters again.",
                )
                .keywords(["random"]),
            Setting::new("Start the watch again", restart)
                .description("Puts the clock back to 17:00 UTC on the first evening."),
        ],
    )
    .icon(icons::RADIO)
}

fn look(window: &Window, cx: &App) -> SettingsSection {
    let turn = |night: &bool, _: &mut Window, cx: &mut App| set_night(*night, cx);
    let night = Switch::new("night", "Night watch")
        .checked(is_night(window, cx))
        .on_change(turn);
    let night = Setting::new("Night watch", night)
        .description(
            "Darkroom in its dark scheme: red ink on near black, nothing blue-bright, so eyes stay used to the dark.",
        )
        .keywords(["darkroom", "red", "dark"]);
    let look = ThemePicker::new("look").themes(Harbor::THEMES.iter().copied()).system();
    let settings = std::iter::once(night).chain(look.settings(cx));
    SettingsSection::new("appearance", "Appearance", settings.collect::<Vec<_>>()).icon(icons::PALETTE)
}

pub fn draw(
    app: &Harbor,
    section: SharedString,
    hand: &Hand,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let now = app.settings();
    let groups = [
        SettingsGroup::new(Some("Watch".into()), [units(now, hand), map(now, hand)]),
        SettingsGroup::new(Some("Demo".into()), [feed(now, hand, window, cx)]),
        SettingsGroup::new(Some("You".into()), [look(window, cx)]),
    ];
    settings_dialog(app.frame(), section, groups, hand)
}
