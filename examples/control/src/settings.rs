//! The control site's settings, in a dialog over the page they were opened from: which sources are
//! read and how, the sign-in the server's checks are made with, the wall, the map, times and the look.

use gpui::{App, IntoElement, SharedString, prelude::*, px};
use sokkel_gpui::{
    Button, ControlSize, LinkedText, SecretField, Segment, Segmented, Setting, SettingLayout, SettingsGroup,
    SettingsSection, Switch, TextField, TextLinkVariant, col, icons, open_link,
};
use tidevann_shared::{appearance_section, demo_section, settings_dialog};

use crate::app::{Control, Hand};
use crate::site::{Choice, Options, Site, Times};
use crate::sources::{About, Credit, SOURCES};

/// A few choices beside each other: each value and its label, and what the one pressed does.
fn choose<T: Copy + PartialEq + 'static>(
    id: &'static str,
    title: &'static str,
    options: impl IntoIterator<Item = (T, &'static str)>,
    chosen: T,
    put: impl Fn(&mut Site, T, &mut gpui::Context<Site>) + 'static,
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
                app.site.update(cx, |site, cx| put(site, *value, cx));
            }
        }));
    Setting::new(title, choice)
}

fn switch(id: &'static str, title: &'static str, on: bool, put: fn(&mut Options, bool), hand: &Hand) -> Setting {
    let turn = hand.hear(move |app, on: &bool, _, cx| {
        app.site
            .update(cx, |site, cx| site.set(|options| put(options, *on), cx));
    });
    Setting::new(title, Switch::new(id, title).checked(on).on_change(turn)).layout(SettingLayout::Trailing)
}

/// How a source is read, as its three choices name it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Read {
    Live,
    Simulated,
    Off,
}

/// Whose data a source shows and under which license, with links to both, and how often it is read.
fn credited(credit: &'static Credit, limit: &'static str) -> LinkedText {
    let inline = TextLinkVariant::Inline;
    let words = LinkedText::new("credit")
        .text("Data from ")
        .link_as(inline, credit.feed.owner, |_, window, cx| {
            open_link(credit.feed.page, window, cx)
        });
    let words = words.text(". ");
    let words = match credit.license_page {
        Some(page) => words.link_as(inline, credit.feed.license, move |_, window, cx| {
            open_link(page, window, cx);
        }),
        None => words.text(credit.feed.license),
    };
    words.text(format!(". {limit}"))
}

fn source(about: &'static About, choice: Choice, hand: &Hand) -> Setting {
    let read = match (choice.on, choice.live && about.credit.is_some()) {
        (false, _) => Read::Off,
        (true, true) => Read::Live,
        (true, false) => Read::Simulated,
    };
    let live = about.credit.as_ref().map(|_| (Read::Live, "Live"));
    let options = live
        .into_iter()
        .chain([(Read::Simulated, "Simulated"), (Read::Off, "Off")]);
    let put = |site: &mut Site, read, cx: &mut gpui::Context<Site>| {
        let change = |choice: &mut Choice| {
            choice.on = read != Read::Off;
            if choice.on {
                choice.live = read == Read::Live;
            }
        };
        site.choose(about.id, change, cx);
    };
    let owner = about.credit.as_ref().map_or("simulated", |credit| credit.feed.owner);
    let setting = choose(about.id, about.label, options, read, put, hand)
        .description(about.summary)
        .keywords([about.kind, owner]);
    match (&about.credit, read) {
        (Some(credit), Read::Live) => setting.note_element(credited(credit, about.limit)),
        (None, Read::Simulated) => setting.note("Simulated alone: it reaches no network."),
        _ => setting,
    }
}

/// The sign-in the server's checks are made with. The simulated server takes any, so what is typed
/// goes nowhere and is dropped as the button is pressed.
fn sign_in(app: &Control, hand: &Hand, cx: &App) -> Setting {
    let signed_in = app.site.read(cx).is_signed_in();
    let typed = |words: &str| !words.is_empty();
    let ready = typed(&app.username.read(cx).value()) && app.password.as_deref().is_some_and(typed);
    let check = Button::new("check", "Check signed in")
        .outline()
        .size(ControlSize::Sm)
        .disabled(!ready)
        .on_click(hand.press(|app, _, cx| {
            app.password = Some("".into());
            app.site.update(cx, |site, cx| site.sign_in(true, cx));
        }));
    let forget = Button::new("forget", "Forget the sign-in")
        .ghost()
        .size(ControlSize::Sm)
        .on_click(hand.press(|app, window, cx| {
            app.username
                .update(cx, |username, cx| username.set_value("", window, cx));
            app.site.update(cx, |site, cx| site.sign_in(false, cx));
        }));
    let password = SecretField::new("password", "Password")
        .value(app.password.clone())
        .on_change(hand.hear(|app, words: &Option<SharedString>, _, _| app.password = words.clone()));
    let fields = col()
        .w_full()
        .gap(px(16.0))
        .child(TextField::new(&app.username, "Username"))
        .child(password)
        .child(
            col()
                .items_start()
                .gap(px(8.0))
                .child(check)
                .children(signed_in.then_some(forget)),
        );
    Setting::new("Sign in for the server’s checks", fields)
        .description(match signed_in {
            true => {
                "The checks read the server’s system info and who is signed in. The server is simulated: the sign-in \
                 was sent nowhere, and nothing of it is held."
            }
            false => {
                "Without one, the checks ask only what the server tells anyone. The server is simulated and takes any \
                 sign-in: what is typed here is sent nowhere and never kept."
            }
        })
        .keywords(["credentials", "password", "username"])
        .layout(SettingLayout::Below)
}

fn wall(options: &Options, hand: &Hand) -> SettingsSection {
    let dwell = choose(
        "dwell",
        "Stay on a region for",
        [(15, "15 s"), (30, "30 s"), (60, "1 min")],
        options.dwell,
        |site, dwell, cx| site.set(|options| options.dwell = dwell, cx),
        hand,
    );
    SettingsSection::new(
        "wall",
        "Wall",
        [
            switch(
                "cycle",
                "Move the camera",
                options.cycle,
                |options, on| options.cycle = on,
                hand,
            )
            .description("The wall’s map goes from one region of interest to the next by itself."),
            dwell.description("How long the camera rests before it moves on."),
            switch(
                "globe",
                "Draw the world as a globe",
                options.globe,
                |options, on| options.globe = on,
                hand,
            )
            .description("Off draws the wall’s map flat."),
        ],
    )
    .icon(icons::MONITOR_PLAY)
}

fn map(options: &Options, hand: &Hand) -> SettingsSection {
    SettingsSection::new(
        "map",
        "Map",
        [
            switch(
                "labels",
                "Names on the map",
                options.labels,
                |options, on| options.labels = on,
                hand,
            )
            .description("Writes each track’s name beside it where there is room."),
            switch(
                "trails",
                "Trails",
                options.trails,
                |options, on| options.trails = on,
                hand,
            )
            .description("Draws where each vessel and aircraft has been."),
        ],
    )
    .icon(icons::MAP)
}

pub fn draw(app: &Control, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let options = &app.site.read(cx).options;
    let sources = SOURCES
        .iter()
        .map(|about| source(about, options.source(about.id), hand));
    let sources = SettingsSection::new("sources", "Sources", sources).icon(icons::RADIO);
    let server = SettingsSection::new("server", "Server sign-in", [sign_in(app, hand, cx)])
        .icon(icons::KEY_ROUND)
        .no_reset();
    let zone = choose(
        "zone",
        "Times in",
        [(Times::Utc, "UTC"), (Times::Local, "Local")],
        options.zone,
        |site, zone, cx| site.set(|options| options.zone = zone, cx),
        hand,
    )
    .description("The zone the clocks, the alerts and the timeline write times in.");
    let time = SettingsSection::new("time", "Time", [zone]).icon(icons::CLOCK);
    let groups = [
        SettingsGroup::new(
            Some("Site".into()),
            [sources, server, wall(options, hand), map(options, hand)],
        ),
        SettingsGroup::new(Some("You".into()), [time, appearance_section::<Control>(cx)]),
        SettingsGroup::new(
            Some("Demo".into()),
            [demo_section("Puts every setting back as the demo started.", hand)],
        ),
    ];
    settings_dialog(&app.frame, section, groups, hand)
}
