//! The watch's settings, in a dialog over the page they were opened from, and the questions the app
//! asks before something is lost.

use gpui::{App, Div, IntoElement, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    Button, Callout, CalloutTone, Chip, ConfirmDialog, ControlSize, DialogClose, DialogConfirm, Fielded as _,
    NumberField, Segment, Segmented, Select, SelectOption, Setting, SettingLayout, SettingsGroup, SettingsSection,
    Switch, Typed as _, icons,
};
use tidevann_shared::{Demo as _, appearance_section, settings_dialog};

use crate::app::{Asked, Hand, Network};
use crate::model::{ColorBy, HOMES, Prefs};
use crate::pages::choose;

/// The least and the most a spike's limit may be, in megabytes a second.
const LIMITS: (f64, f64) = (0.1, 1000.0);

/// A setting turned on and off.
fn switch(
    id: &'static str,
    title: &'static str,
    says: &'static str,
    on: bool,
    put: impl Fn(&mut Network, bool, &mut gpui::Context<Network>) + 'static,
    hand: &Hand,
) -> Setting {
    let turn = hand.hear(move |app, on: &bool, _, cx| put(app, *on, cx));
    Setting::new(title, Switch::new(id, title).checked(on).on_change(turn))
        .description(says)
        .layout(SettingLayout::Trailing)
}

/// A setting that asks before it does what its button says.
fn ask(title: &'static str, says: &'static str, label: &'static str, asked: Asked, hand: &Hand) -> Setting {
    let button = Button::new(label, label)
        .outline()
        .size(ControlSize::Sm)
        .on_click(hand.press(move |app, _, _| app.asked = Some(asked)));
    Setting::new(title, button)
        .description(says)
        .layout(SettingLayout::Trailing)
}

/// How fast a process may go before it raises a spike.
fn limit(
    id: &'static str,
    title: &'static str,
    prefs: &Prefs,
    value: f64,
    put: fn(&mut Prefs, f64),
    hand: &Hand,
) -> Div {
    let (least, most) = LIMITS;
    let field = NumberField::new(id, title)
        .bare()
        .value(value)
        .min(least)
        .max(most)
        .step(0.5)
        .suffix("MB/s")
        .disabled(!prefs.alert_spike)
        .on_change(hand.hear(move |app, value: &Option<f64>, _, _| {
            if let Some(value) = value.filter(|value| (least..=most).contains(value)) {
                put(&mut app.prefs, value);
            }
        }));
    div().w(px(128.0)).child(field)
}

fn watch(prefs: &Prefs, hand: &Hand) -> SettingsSection {
    let homes = HOMES.iter().map(|home| SelectOption::new(home.id, home.label));
    let home = Select::new("home", "Home", homes.collect::<Vec<_>>())
        .value(prefs.home.clone())
        .on_change(hand.hear(|app, home: &SharedString, _, _| app.prefs.home = home.clone()));
    let color = choose(
        "color-map-by",
        "Color the map by",
        [(ColorBy::State, "State"), (ColorBy::Process, "Process")],
        prefs.color_by,
        |app, by| app.prefs.color_by = by,
        hand,
    );
    SettingsSection::new(
        "watch",
        "Watch",
        [
            switch(
                "live",
                "Follow live",
                "Read the source as it changes. Off, every page holds still where it is.",
                prefs.live,
                Network::set_live,
                hand,
            )
            .keywords(["pause", "stream"]),
            Setting::new("Home", home)
                .description("Where this machine stands on the map, and where every link starts.")
                .keywords(["city", "location", "map"]),
            Setting::new("Color the map by", color)
                .description(
                    "A host and its link take the state of the host's connections, or the process that moves the most \
                     with it.",
                )
                .keywords(["tone", "legend"]),
        ],
    )
    .icon(icons::RADAR)
}

fn alerts(prefs: &Prefs, hand: &Hand) -> SettingsSection {
    let receiving = limit(
        "limit-in",
        "Receiving limit",
        prefs,
        prefs.spike_in,
        |prefs, to| prefs.spike_in = to,
        hand,
    );
    let sending = limit(
        "limit-out",
        "Sending limit",
        prefs,
        prefs.spike_out,
        |prefs, to| prefs.spike_out = to,
        hand,
    );
    SettingsSection::new(
        "alerts",
        "Alerts",
        [
            switch(
                "alert-country",
                "New country",
                "Raise an alert the first time a connection reaches a country.",
                prefs.alert_country,
                |app, on, _| app.prefs.alert_country = on,
                hand,
            ),
            switch(
                "alert-process",
                "New process",
                "Raise an alert the first time a process talks out.",
                prefs.alert_process,
                |app, on, _| app.prefs.alert_process = on,
                hand,
            ),
            switch(
                "alert-spike",
                "Rate spike",
                "Raise an alert when one process moves bytes faster than a limit, at most once in two minutes each way.",
                prefs.alert_spike,
                |app, on, _| app.prefs.alert_spike = on,
                hand,
            )
            .keywords(["threshold", "bandwidth"]),
            Setting::new("Receiving limit", receiving)
                .description("A process receiving faster than this, over ten seconds, raises a spike.")
                .keywords(["threshold", "download"]),
            Setting::new("Sending limit", sending)
                .description("A process sending faster than this, over ten seconds, raises a spike.")
                .keywords(["threshold", "upload"]),
            ask(
                "Forget what is known",
                "The processes and countries seen so far are forgotten, so each raises an alert again the next time.",
                "Forget",
                Asked::Forget,
                hand,
            ),
        ],
    )
    .icon(icons::BELL_RING)
}

fn data(hand: &Hand, cx: &App) -> SettingsSection {
    let sources = [
        Segment::new("simulated", "Simulated"),
        Segment::new("machine", "This machine"),
    ];
    let source = Segmented::new("source", "Source", sources)
        .value(SharedString::from("simulated"))
        .disabled(true);
    SettingsSection::new(
        "data",
        "Data",
        [
            Setting::new("Source", source)
                .description("The simulated machine, or the connections of the machine this app runs on.")
                .note("This app shows the simulated machine only: it never reads the machine it runs on.")
                .keywords(["real", "simulation"]),
            Setting::new("Locations", Chip::status("lookup", "skipped", cx).label("Built-in"))
                .description("Built-in lookup")
                .note(
                    "The simulated machine reaches documentation addresses (203.0.113.0/24, 198.51.100.0/24, \
                     192.0.2.0/24, 2001:db8::/32), each placed in a plain city.",
                )
                .keywords(["geolocation"])
                .layout(SettingLayout::Trailing),
            ask(
                "Reset demo data",
                "Puts the alerts, what is known and these preferences back as they first were.",
                "Reset",
                Asked::Reset,
                hand,
            ),
        ],
    )
    .icon(icons::DATABASE)
    .foot(
        Callout::new(
            "about-locations",
            "Every location is approximate, to the city at best, and a host in the cloud shows where its data center \
             is rather than who runs it.",
        )
        .title("About the locations")
        .tone(CalloutTone::Neutral),
    )
    .no_reset()
}

pub fn draw(app: &Network, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let preferences = [
        watch(&app.prefs, hand),
        alerts(&app.prefs, hand),
        appearance_section::<Network>(cx),
    ];
    let groups = [
        SettingsGroup::new(Some("Preferences".into()), preferences),
        SettingsGroup::new(Some("This demo".into()), [data(hand, cx)]),
    ];
    settings_dialog(&app.frame, section, groups, hand)
}

/// The question asked, over the page or the settings.
pub fn question(app: &Network, hand: &Hand) -> Option<ConfirmDialog> {
    let asked = app.asked?;
    let (question, detail, label) = match asked {
        Asked::Clear => {
            let done = app.alerts.rows().len() - app.open_alerts();
            let goes = if done == 1 { "alert goes" } else { "alerts go" };
            (
                "Clear the acknowledged alerts?",
                format!("{done} acknowledged {goes} for good; open ones stay."),
                "Clear",
            )
        }
        Asked::Forget => (
            "Forget what is known?",
            "Every process and country seen so far raises an alert again the next time it is seen.".to_owned(),
            "Forget",
        ),
        Asked::Reset => (
            "Reset the demo data?",
            "The alerts, what is known and the preferences go back to how the demo started. This cannot be undone."
                .to_owned(),
            "Reset",
        ),
    };
    let go = hand.press(move |app, window, cx| {
        app.asked = None;
        match asked {
            Asked::Clear => {
                let done = app.alerts.rows().iter().filter(|alert| alert.acknowledged.is_some());
                let done: Vec<_> = done.map(|alert| alert.id.clone()).collect();
                app.remove_alerts(done.iter().map(String::as_str), cx);
            }
            Asked::Forget => app.forget(),
            Asked::Reset => app.reset(window, cx),
        }
    });
    let confirm = DialogConfirm::new(label, go).destructive();
    Some(
        ConfirmDialog::new("question", question, confirm)
            .detail(detail)
            .on_close(hand.hear(|app, _: &DialogClose, _, _| app.asked = None)),
    )
}
