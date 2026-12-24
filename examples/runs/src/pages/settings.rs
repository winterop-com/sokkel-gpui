//! The person's settings, in a dialog over the page they were opened from.

use gpui::{App, SharedString, prelude::*};
use sokkel_gpui::{
    Appearance, Button, ControlSize, DialogClose, Segment, Segmented, Setting, SettingsDialog, SettingsGroup,
    SettingsSection, Switch, ThemePicker, icons, set_appearance,
};

use crate::console::{Console, Hand, THEMES};
use crate::model::{OpenRuns, Prefs, Times};

fn toggle(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    on: bool,
    put: fn(&mut Prefs, bool),
    hand: &Hand,
) -> Setting {
    let switch = Switch::new(id, title)
        .checked(on)
        .on_change(hand.hear(move |console, on: &bool, _, _| console.set_prefs(|prefs| put(prefs, *on))));
    Setting::new(title, switch).description(description)
}

fn choice(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    options: [(&'static str, &'static str); 2],
    first: bool,
    put: fn(&mut Prefs, bool),
    hand: &Hand,
) -> Setting {
    let [one, other] = options.map(|(value, _)| value);
    let control = Segmented::new(id, title, options.map(|(value, label)| Segment::new(value, label)))
        .value(SharedString::from(if first { one } else { other }))
        .on_change(hand.hear(move |console, value: &SharedString, _, _| {
            console.set_prefs(|prefs| put(prefs, value == one));
        }));
    Setting::new(title, control).description(description)
}

/// Puts a section's settings back as they came.
fn reset(console: &mut Console, section: &str, cx: &mut App) {
    let fresh = Prefs::default();
    console.set_prefs(|prefs| match section {
        "general" => {
            prefs.open_runs = fresh.open_runs;
            prefs.times = fresh.times;
            prefs.confirm_cancel = fresh.confirm_cancel;
        }
        "notifications" => {
            prefs.notify_failures = fresh.notify_failures;
            prefs.notify_mine = fresh.notify_mine;
        }
        "logs" => {
            prefs.follow_log = fresh.follow_log;
            prefs.wrap_log = fresh.wrap_log;
        }
        "scheduler" => prefs.scheduler = fresh.scheduler,
        _ => {}
    });
    if section == "appearance" {
        set_appearance(Appearance::default(), cx);
    }
}

pub fn draw(console: &Console, section: SharedString, hand: &Hand, cx: &App) -> impl IntoElement + use<> {
    let prefs = console.prefs();
    let general = [
        choice(
            "open-runs",
            "Open a run",
            "Pressing a run in a list shows it beside the list, or on a page of its own.",
            [("panel", "Beside"), ("page", "On a page")],
            prefs.open_runs == OpenRuns::Panel,
            |prefs, beside| prefs.open_runs = if beside { OpenRuns::Panel } else { OpenRuns::Page },
            hand,
        ),
        choice(
            "times",
            "Times",
            "When runs started: how long ago, or the time on the UTC clock.",
            [("relative", "How long ago"), ("clock", "Clock")],
            prefs.times == Times::Relative,
            |prefs, ago| prefs.times = if ago { Times::Relative } else { Times::Clock },
            hand,
        ),
        toggle(
            "confirm-cancel",
            "Confirm before cancelling a run",
            "Ask once more before a run going is stopped.",
            prefs.confirm_cancel,
            |prefs, on| prefs.confirm_cancel = on,
            hand,
        ),
    ];
    let notifications = [
        toggle(
            "notify-failures",
            "Tell me when any run fails",
            "A note in the corner names the job and what its step said.",
            prefs.notify_failures,
            |prefs, on| prefs.notify_failures = on,
            hand,
        ),
        toggle(
            "notify-mine",
            "Tell me when my runs finish",
            "A note when a run you started succeeds or fails.",
            prefs.notify_mine,
            |prefs, on| prefs.notify_mine = on,
            hand,
        ),
    ];
    let logs = [
        toggle(
            "follow-log",
            "Follow new lines",
            "A run's log keeps its newest line in view until you scroll up.",
            prefs.follow_log,
            |prefs, on| prefs.follow_log = on,
            hand,
        ),
        toggle(
            "wrap-log",
            "Wrap long lines",
            "Long lines wrap onto more lines rather than scroll sideways.",
            prefs.wrap_log,
            |prefs, on| prefs.wrap_log = on,
            hand,
        ),
    ];
    let scheduler = [toggle(
        "scheduler",
        "Start runs on their schedules",
        "Off, no schedule starts a run; runs started by hand still go.",
        prefs.scheduler,
        |prefs, on| prefs.scheduler = on,
        hand,
    )];
    let button = |id: &'static str, label: &'static str| Button::new(id, label).size(ControlSize::Sm).outline();
    let out = button("sign-out", "Sign out").on_click(hand.press(|console, _, _| console.sign_out()));
    let account = [Setting::new(format!("Signed in as {}", console.me().word()), out)
        .description("On tidevann.example.org. Signing out goes back to the sign-in page.")];
    let back = button("reset", "Reset").on_click(hand.press(|console, _, _| console.resetting = true));
    let demo = [Setting::new("Reset demo data", back)
        .description("Puts back the jobs, two days of runs, the views and these settings, as the demo started.")];
    let look = ThemePicker::new("look").themes(THEMES).system().settings(cx);

    let groups = [
        SettingsGroup::new(
            Some("Preferences".into()),
            [
                SettingsSection::new("general", "General", general).icon(icons::SETTINGS_2),
                SettingsSection::new("notifications", "Notifications", notifications).icon(icons::BELL),
                SettingsSection::new("logs", "Logs", logs).icon(icons::SCROLL_TEXT),
                SettingsSection::new("appearance", "Appearance", look).icon(icons::PALETTE),
            ],
        ),
        SettingsGroup::new(
            Some("Workspace".into()),
            [
                SettingsSection::new("scheduler", "Scheduler", scheduler).icon(icons::CALENDAR_CLOCK),
                SettingsSection::new("account", "Account", account)
                    .icon(icons::USER_ROUND)
                    .no_reset(),
                SettingsSection::new("demo", "Demo data", demo)
                    .icon(icons::DATABASE)
                    .no_reset(),
            ],
        ),
    ];
    let resets = hand.clone();
    SettingsDialog::new("settings", groups)
        .on_close(hand.hear(|console, _: &DialogClose, _, _| console.settings = None))
        .value(section)
        .on_change(hand.hear(|console, to: &SharedString, _, _| console.settings = Some(to.clone())))
        .search(&console.settings_search)
        .on_reset(move |section, window, cx| {
            let section = section.clone().unwrap_or_default();
            resets.act(move |console, _, cx| reset(console, &section, cx))(window, cx);
        })
}
