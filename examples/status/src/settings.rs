//! The board's settings, in a dialog over the page they were opened from: how it reads and tells,
//! the simulation, the status page and its subscribers, and the look.

use std::time::Duration;

use gpui::{Context, Entity, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, Cell, Column, ConfirmDialog, ControlSize, DialogClose, DialogConfirm, Fielded, InputEvent, InputState,
    RowAction, Segmented, Select, SelectOption, Setting, SettingLayout, SettingsGroup, SettingsSection, StackPlace,
    Switch, Table, TagChips, TextField, Toast, ToastKind, icons, now, row,
};
use tidevann_shared::{Demo as _, appearance_section, settings_dialog};

use crate::board::{Board, Hand};
use crate::data::{SERVICE_IDS, SITES, Subscriber, service_at, site_at};
use crate::live::ScenarioKind;
use crate::parts::{to, when};
use crate::prefs::{Notify, Prefs, Weather};

/// What the settings hold beside the settings themselves.
pub struct Fields {
    title: Entity<InputState>,
    /// The service and the site the simulation's trouble goes to.
    service: SharedString,
    site: SharedString,
    /// The question before the demo data is put back stands.
    pub resetting: bool,
}

impl Fields {
    pub fn new(window: &mut Window, cx: &mut Context<Board>) -> Self {
        let title = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(&title, |board: &mut Board, title, event, cx| {
            if matches!(event, InputEvent::Change) {
                let title = title.read(cx).value().to_string();
                board.set_prefs(|prefs| prefs.page_title = title);
                cx.notify();
            }
        })
        .detach();
        Self {
            title,
            service: "api".into(),
            site: "singapore".into(),
            resetting: false,
        }
    }

    /// Puts the page's title in its field, where it was changed elsewhere.
    pub fn follow(&self, prefs: &Prefs, window: &mut Window, cx: &mut Context<Board>) {
        let title = &prefs.page_title;
        if self.title.read(cx).value().as_ref() != title {
            self.title
                .update(cx, |field, cx| field.set_value(title.clone(), window, cx));
        }
    }
}

/// Puts a section's settings back as they came.
pub fn reset(board: &mut Board, section: &str) {
    let fresh = Prefs::default();
    board.set_prefs(|prefs| match section {
        "board" => {
            (prefs.live, prefs.interval, prefs.twelve_hour) = (fresh.live, fresh.interval, fresh.twelve_hour);
        }
        "notices" => prefs.notify = fresh.notify,
        "incidents" => (prefs.auto_incidents, prefs.responder) = (fresh.auto_incidents, fresh.responder),
        "simulation" => prefs.weather = fresh.weather,
        "page" => {
            prefs.page_title = fresh.page_title;
            (prefs.show_uptime, prefs.history_days) = (fresh.show_uptime, fresh.history_days);
        }
        _ => {}
    });
}

/// A few choices beside each other: each value and its label, and what it sets.
fn choose<T: PartialEq + Clone + 'static, const N: usize>(
    id: &'static str,
    title: &'static str,
    options: [(T, &'static str); N],
    now: &T,
    put: fn(&mut Prefs, T),
    hand: &Hand,
) -> Segmented {
    // a segment is known by its label
    let chosen = options.iter().find(|(value, _)| value == now).map(|(_, label)| *label);
    let labels = options.each_ref().map(|(_, label)| (*label, *label));
    Segmented::new(
        id,
        title,
        labels.map(|(value, label)| sokkel_gpui::Segment::new(value, label)),
    )
    .value(chosen.map(SharedString::from))
    .on_change(hand.hear(move |board, label: &SharedString, _, _| {
        if let Some((value, _)) = options.iter().find(|(_, one)| label == one) {
            board.set_prefs(|prefs| put(prefs, value.clone()));
        }
    }))
}

fn switch(id: &'static str, title: &'static str, on: bool, put: fn(&mut Prefs, bool), hand: &Hand) -> Switch {
    Switch::new(id, title)
        .checked(on)
        .on_change(hand.hear(move |board, on: &bool, _, _| board.set_prefs(|prefs| put(prefs, *on))))
}

fn small(id: &'static str, words: &'static str) -> Button {
    Button::new(id, words).outline().size(ControlSize::Sm)
}

fn readings(prefs: &Prefs, hand: &Hand) -> SettingsSection {
    let live = switch("live", "Live readings", prefs.live, |prefs, on| prefs.live = on, hand);
    let every = choose(
        "interval",
        "A reading every",
        [(1000, "1 s"), (2000, "2 s"), (5000, "5 s")],
        &prefs.interval,
        |prefs, every| prefs.interval = every,
        hand,
    );
    let clock = choose(
        "clock",
        "Clock",
        [(false, "24-hour"), (true, "12-hour")],
        &prefs.twelve_hour,
        |prefs, twelve| prefs.twelve_hour = twelve,
        hand,
    );
    SettingsSection::new(
        "board",
        "Readings",
        [
            Setting::new("Live readings", live)
                .description("Take a reading of every service and site on a timer. Off holds the board still.")
                .keywords(["pause", "resume"]),
            Setting::new("A reading every", every)
                .description("How often the tiles, charts, map and states update.")
                .keywords(["refresh", "interval"]),
            Setting::new("Clock", clock).description("How times of day are written."),
        ],
    )
    .icon(icons::MONITOR_COG)
}

fn notices(prefs: &Prefs, hand: &Hand) -> SettingsSection {
    let notify = choose(
        "notify",
        "Tell me when",
        [
            (Notify::All, "Anything changes"),
            (Notify::Outages, "Outages"),
            (Notify::Off, "Never"),
        ],
        &prefs.notify,
        |prefs, notify| prefs.notify = notify,
        hand,
    );
    let test = small("test", "Show one").on_click(|_, window, cx| {
        Toast::new("A test notice")
            .description("Notices show here.")
            .kind(ToastKind::Info)
            .timeout(Duration::from_secs(4))
            .show(window, cx);
    });
    SettingsSection::new(
        "notices",
        "Notices",
        [
            Setting::new("Tell me when", notify)
                .description(
                    "A notice in the corner when a service or a site changes state, and when an incident opens or is \
                     resolved.",
                )
                .keywords(["toast", "notification"])
                .layout(SettingLayout::Below),
            Setting::new("A test notice", test).description("Shows what a notice looks like."),
        ],
    )
    .icon(icons::BELL)
}

fn incidents(prefs: &Prefs, hand: &Hand) -> SettingsSection {
    let auto = switch(
        "auto",
        "Open incidents by themselves",
        prefs.auto_incidents,
        |prefs, on| prefs.auto_incidents = on,
        hand,
    );
    let responder = switch(
        "responder",
        "On-call responder",
        prefs.responder,
        |prefs, on| prefs.responder = on,
        hand,
    );
    SettingsSection::new(
        "incidents",
        "Incidents",
        [
            Setting::new("Open incidents by themselves", auto).description(
                "When a service or a site goes wrong and no open incident covers it, open one, given to whoever is on \
                 call.",
            ),
            Setting::new("On-call responder", responder).description(
                "Moves an incident the board opened through identified, monitoring and resolved as the service \
                 recovers, until a person posts.",
            ),
        ],
    )
    .icon(icons::SIREN)
}

fn trouble(id: &'static str, words: &'static str, kind: ScenarioKind, hand: &Hand) -> Button {
    small(id, words).on_click(hand.press(move |board, _, cx| {
        let target = match kind {
            ScenarioKind::Region => site_at(&board.settings.site),
            _ => service_at(&board.settings.service),
        };
        board.live.trigger(kind, target, now(cx));
    }))
}

fn simulation(board: &Board, hand: &Hand) -> SettingsSection {
    let going = board.live.scenarios.len();
    let things = if going == 1 { "thing is" } else { "things are" };
    let weather = choose(
        "weather",
        "How often things go wrong",
        [
            (Weather::Calm, "Rarely"),
            (Weather::Normal, "Now and then"),
            (Weather::Stormy, "Often"),
        ],
        &board.prefs.weather,
        |prefs, weather| prefs.weather = weather,
        hand,
    );
    let service = Select::new("service", "Service", SERVICE_IDS.map(|id| SelectOption::new(id, id)))
        .value(board.settings.service.clone())
        .on_change(hand.hear(|board, id: &SharedString, _, _| board.settings.service = id.clone()));
    let sites = SITES.iter().map(|site| SelectOption::new(site.id, site.city));
    let site = Select::new("site", "Site", sites.collect::<Vec<_>>())
        .value(board.settings.site.clone())
        .on_change(hand.hear(|board, id: &SharedString, _, _| board.settings.site = id.clone()));
    let calm = small("calm", "Calm down")
        .disabled(going == 0)
        .on_click(hand.press(|board, _, _| board.live.calm_down()));
    let reset = small("reset", "Reset").on_click(hand.press(|board, _, _| board.settings.resetting = true));
    let line = || row().flex_wrap().gap(px(6.0));
    SettingsSection::new(
        "simulation",
        "Simulation",
        [
            Setting::new("How often things go wrong", weather)
                .description(format!("{going} {things} going wrong now."))
                .layout(SettingLayout::Below),
            Setting::new(
                "Trouble on a service",
                line()
                    .child(service)
                    .child(trouble("spike", "Error spike", ScenarioKind::Spike, hand))
                    .child(trouble("drift", "Slow drift", ScenarioKind::Drift, hand)),
            )
            .description("An error spike or a slow drift, now, on the service chosen.")
            .layout(SettingLayout::Below),
            Setting::new(
                "Trouble in a region",
                line()
                    .child(site)
                    .child(trouble("start", "Start", ScenarioKind::Region, hand)),
            )
            .description("A site falls behind for a while, then recovers.")
            .layout(SettingLayout::Below),
            Setting::new("Calm everything down", calm).description("Ends whatever is going wrong now."),
            Setting::new("Reset demo data", reset)
                .description("Puts the incidents, maintenance, deploys, rotation and subscribers back as they were."),
        ],
    )
    .icon(icons::CLOUD_LIGHTNING)
}

fn page(board: &Board, hand: &Hand) -> SettingsSection {
    let prefs = &board.prefs;
    let title = div()
        .w_full()
        .max_w(px(320.0))
        .child(TextField::new(&board.settings.title, "Title").hide_label());
    let uptime = switch(
        "show-uptime",
        "Show the last 90 days",
        prefs.show_uptime,
        |prefs, on| prefs.show_uptime = on,
        hand,
    );
    let history = choose(
        "history",
        "Past incidents",
        [(7, "7 days"), (14, "14 days")],
        &prefs.history_days,
        |prefs, days| prefs.history_days = days,
        hand,
    );
    SettingsSection::new(
        "page",
        "Status page",
        [
            Setting::new("Title", title)
                .description("What the status page is called at its top.")
                .layout(SettingLayout::Below),
            Setting::new("Show the last 90 days", uptime).description("A bar a day under each service."),
            Setting::new("Past incidents", history).description("How many days back the page lists what happened."),
            Setting::new(
                "Open the status page",
                small("open", "Open").on_click(to(hand, "public")),
            )
            .description("What customers see."),
        ],
    )
    .icon(icons::GLOBE)
}

fn subscribers(board: &Board, hand: &Hand) -> SettingsSection {
    let columns = [
        Column::new("email", "Email", |one: &Subscriber| one.email.clone())
            .share(px(192.0), 1.0)
            .sort(|one| one.email.clone()),
        Column::new("services", "Hears about", |one: &Subscriber| {
            if one.services.is_empty() {
                Cell::text("every service")
            } else {
                Cell::element(TagChips::new("services", one.services.clone()))
            }
        })
        .share(px(128.0), 0.8)
        .stack(StackPlace::Secondary),
        Column::new("at", "Since", |one: &Subscriber| Cell::element(when(&one.id, one.at)))
            .width(px(128.0))
            .sort(|one| one.at)
            .stack(StackPlace::Secondary),
    ];
    let rows = board.subscribers.rows().to_vec();
    let heading = format!("Subscribers ({})", rows.len());
    let acts = hand.clone();
    let table = Table::new("subscribers", "Subscribers", rows, |one| one.id.clone().into(), columns)
        .named(|one| one.email.clone())
        .list()
        .min_width(None)
        .actions(move |one| {
            let id = one.id.clone();
            let remove = acts.act(move |board, window, cx| {
                let answer = board.subscribers.remove(&id);
                board.saved(answer, window, cx);
            });
            vec![RowAction::new("Remove", remove).icon(icons::TRASH_2).destructive()]
        })
        .empty("Nobody has subscribed yet.");
    SettingsSection::new(
        "subscribers",
        "Subscribers",
        [Setting::new("Who hears of incidents", table)
            .description("People subscribe on the status page; remove one here.")
            .keywords(["email", "unsubscribe"])
            .layout(SettingLayout::Below)],
    )
    .icon(icons::MAIL)
    .heading(heading)
    .no_reset()
}

pub fn draw(board: &Board, section: SharedString, hand: &Hand, cx: &gpui::App) -> impl IntoElement + use<> {
    let group = |title: &'static str, sections: Vec<SettingsSection>| SettingsGroup::new(Some(title.into()), sections);
    let groups = [
        group(
            "Board",
            vec![
                readings(&board.prefs, hand),
                notices(&board.prefs, hand),
                incidents(&board.prefs, hand),
            ],
        ),
        group("Demo", vec![simulation(board, hand)]),
        group("Status page", vec![page(board, hand), subscribers(board, hand)]),
        group("You", vec![appearance_section::<Board>(cx)]),
    ];
    settings_dialog(&board.frame, section, groups, hand)
}

/// The question before the demo data is put back, asked from the settings.
pub fn question(board: &Board, hand: &Hand) -> Option<ConfirmDialog> {
    board.settings.resetting.then(|| {
        let reset = hand.press(|board, window, cx| board.reset(window, cx));
        ConfirmDialog::new(
            "reset-board",
            "Reset the demo data?",
            DialogConfirm::new("Reset", reset).destructive(),
        )
        .detail("Every incident, window, deploy, shift, handover and subscriber goes back to how the demo started.")
        .on_close(hand.hear(|board, _: &DialogClose, _, _| board.settings.resetting = false))
    })
}
