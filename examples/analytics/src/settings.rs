//! The person's settings, in a dialog over the page they were opened from.

use gpui::{App, IntoElement, SharedString};
use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::{
    InlineEdit, Segment, Segmented, Select, SelectOption, Setting, SettingLayout, SettingsGroup, SettingsSection,
    Switch, icons,
};
use tidevann_shared::{appearance_section, demo_section, settings_dialog};

use crate::app::{Analytics, Hand};
use crate::model::{Currency, Money, Pace, Prefs, keyed};
use crate::stream::{LIVE_LIMIT, StreamState};
use crate::view::PRESETS;

/// The orders a person can be told of, by what they bill at once at the least; 0 for none.
const BIG_ORDERS: [i64; 4] = [0, 100, 500, 1000];

fn switch(id: &'static str, title: &'static str, on: bool, put: fn(&mut Prefs, bool), hand: &Hand) -> Setting {
    let turned = hand.hear(move |app, on: &bool, _, _| put(&mut app.prefs, *on));
    Setting::new(title, Switch::new(id, title).checked(on).on_change(turned))
}

fn general(prefs: &Prefs, hand: &Hand) -> [Setting; 4] {
    let name = InlineEdit::text("workspace", "Workspace name", prefs.workspace.clone())
        .check(|name: &SharedString| name.trim().is_empty().then_some("A workspace needs a name."))
        .on_save(hand.hear(|app, name: &SharedString, _, _| app.prefs.workspace = name.trim().to_owned()));
    let currencies = Currency::ALL.map(|one| Segment::new(one.code(), one.code()));
    let currency = Segmented::new("currency", "Currency", currencies)
        .value(SharedString::from(prefs.currency.code()))
        .on_change(hand.hear(|app, code: &SharedString, _, _| {
            if let Some(currency) = keyed(&Currency::ALL, Currency::code, code) {
                app.prefs.currency = currency;
            }
        }));
    let ranges = PRESETS.iter().map(|preset| SelectOption::new(preset.id, preset.label));
    let range = Select::new("opening-range", "Opening range", ranges)
        .value(SharedString::from(prefs.range.clone()))
        .on_change(hand.hear(|app, id: &SharedString, _, _| app.prefs.range = id.to_string()));
    [
        Setting::new("Workspace name", name).description("What the rail and the overview call the business."),
        Setting::new("Currency", currency)
            .description("Every figure of money in this currency, at a fixed rate from US dollars.")
            .keywords(["money", "dollar", "euro", "krone"]),
        Setting::new("Opening range", range).description("The range the pages open on until another is chosen."),
        switch(
            "compare",
            "Compare with the period before",
            prefs.compare,
            |prefs, on| prefs.compare = on,
            hand,
        )
        .description("Changes on the tiles and dashed lines for the period before, until a page says otherwise."),
    ]
}

fn live(app: &Analytics, hand: &Hand) -> Setting {
    let paces = Pace::ALL.map(|pace| Segment::new(pace.label(), pace.label()));
    let pace = Segmented::new("pace", "Live stream", paces)
        .value(SharedString::from(app.prefs.pace.label()))
        .on_change(hand.hear(|app, label: &SharedString, _, _| {
            if let Some(pace) = keyed(&Pace::ALL, Pace::label, label) {
                app.set_pace(pace);
            }
        }));
    let held = app.world().map_or(0, |world| world.live_count);
    Setting::new("Live stream", pace)
        .description("How often a sign-up, an upgrade, an order or a team leaving arrives while the app is open.")
        .note(format!(
            "{} of {} live changes held; at the limit the stream stops until the demo data are reset.",
            locale_number(held as f64),
            locale_number(LIVE_LIMIT as f64)
        ))
        .keywords(["stream", "pause", "speed", "events"])
        .layout(SettingLayout::Below)
}

fn notifications(prefs: &Prefs, hand: &Hand) -> [Setting; 2] {
    let money = Money(prefs.currency);
    let orders = BIG_ORDERS.map(|least| {
        let label = match least {
            0 => "Never".to_owned(),
            least => money.whole(least as f64),
        };
        Segment::new(least.to_string(), label)
    });
    let orders = Segmented::new("big-orders", "Tell me about big orders", orders)
        .value(SharedString::from(prefs.big_order.to_string()))
        .on_change(hand.hear(|app, least: &SharedString, _, _| {
            app.prefs.big_order = least.parse().unwrap_or(0);
        }));
    [
        Setting::new("Tell me about big orders", orders)
            .description("A note in the corner for each upgrade or order that bills at least this much at once."),
        switch(
            "churn",
            "Tell me when a paying team leaves",
            prefs.notify_churn,
            |prefs, on| prefs.notify_churn = on,
            hand,
        )
        .description("A note in the corner naming the team and what it paid.")
        .keywords(["churn", "cancel", "lost"]),
    ]
}

pub fn draw(app: &Analytics, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let preferences = [
        SettingsSection::new("general", "General", general(&app.prefs, hand)).icon(icons::SETTINGS_2),
        SettingsSection::new("live", "Live data", [live(app, hand)]).icon(icons::RADIO),
        SettingsSection::new("notifications", "Notifications", notifications(&app.prefs, hand)).icon(icons::BELL),
        appearance_section::<Analytics>(cx),
    ];
    let demo = demo_section(
        "Takes away every live change, saved view, funnel, report and goal made since, and these settings, as the \
         demo started.",
        hand,
    );
    let groups = [
        SettingsGroup::new(Some("Preferences".into()), preferences),
        SettingsGroup::new(Some("Workspace".into()), [demo]),
    ];
    settings_dialog(&app.frame, section, groups, hand)
}

impl Analytics {
    pub fn set_pace(&mut self, pace: Pace) {
        self.prefs.pace = pace;
        self.streaming = match pace {
            Pace::Off => StreamState::Off,
            _ => StreamState::Live,
        };
    }
}
