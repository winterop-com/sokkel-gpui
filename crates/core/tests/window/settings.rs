//! The settings page and the hotkey field.

use gpui::{SharedString, div, prelude::*, px};
use sokkel_gpui::{
    Button, HotkeyField, KeyPress, Setting, SettingCard, SettingsGroup, SettingsPage, SettingsSection, Shortcut, col,
    listen,
};

use crate::{
    Test,
    play::{Play, put},
};

pub const TESTS: &[Test] = &[
    ("a hotkey field gives the app each press", hotkey_presses),
    ("a hotkey field ends as it loses the focus", hotkey_loses_focus),
    ("a hotkey field that goes away ends", hotkey_goes_away),
    ("a hotkey field that is added records at once", hotkey_at_start),
    ("a setting's error is gone once it is mended", setting_error),
    (
        "a hotkey field started by a held key hears no repeat",
        hotkey_held_start,
    ),
    ("a hotkey field's keys are cleared and put back", hotkey_buttons),
    ("a settings page finds, asks and closes", page_whole),
    ("a settings page goes by its own width", page_narrow),
    ("a search drops the parts of a section without a result", page_parts),
    ("a dense row is as tall as the density's", dense_rows),
];

/// What the app is told, and whether the field is drawn.
#[derive(Clone, Default)]
struct App {
    log: Vec<String>,
    gone: bool,
}

fn recorder(held: &App, window: &mut gpui::Window, cx: &mut gpui::Context<crate::play::Page<App>>) -> gpui::AnyElement {
    let (pressed, told) = (cx.entity(), cx.entity());
    listen(
        "keys",
        vec![Shortcut::new("k", {
            let page = cx.entity();
            move |_, cx| page.update(cx, |page, _| page.held.log.push("shortcut".into()))
        })],
        window,
        cx,
    );
    let field = HotkeyField::new("open", "Open", "Press the keys")
        .value(["\u{2325}", "Space"])
        .on_record(move |press: &KeyPress, _, cx| {
            let held = press.modifiers;
            let words = format!("{}{}", if held.control { "ctrl-" } else { "" }, press.key);
            pressed.update(cx, |page, _| page.held.log.push(words));
            match held.control {
                true => Ok(()),
                false => Err("Hold Ctrl too".into()),
            }
        })
        .on_recording(move |on, cx| told.update(cx, |page, _| page.held.log.push(format!("recording {on}"))));
    col()
        .gap(px(8.0))
        .children((!held.gone).then_some(field))
        .child(Button::new("other", "Other"))
        .child(Button::new("away", "Away").on_click(put(cx, |held: &mut App, _: &gpui::ClickEvent| held.gone = true)))
        .into_any_element()
}

fn hotkey_presses() {
    let mut play = Play::new((500.0, 300.0), App::default(), recorder);
    play.stage.click("Open");
    // no shortcut of the window, no way out of the field and no button hears them
    play.stage.keys("k tab enter");
    assert_eq!(play.held().log, ["recording true", "k", "tab", "enter"]);
    assert!(play.stage.heard().contains(&"Hold Ctrl too".to_owned()));
    play.stage.keys("ctrl-escape");
    assert_eq!(play.held().log[4..], ["ctrl-escape", "recording false"]);
    play.stage.keys("k");
    assert_eq!(play.held().log[6..], ["shortcut"], "the keys are the window's again");
    play.stage.keys("enter escape");
    assert_eq!(play.held().log[7..], ["recording true", "recording false"]);
    play.stage.click("Open");
    play.stage.click("Open");
    assert_eq!(play.held().log[9..], ["recording true", "recording false"]);
}

fn hotkey_loses_focus() {
    let mut play = Play::new((500.0, 300.0), App::default(), recorder);
    play.stage.click("Open");
    play.stage.click("Other");
    assert_eq!(play.held().log, ["recording true", "recording false"]);
}

fn hotkey_goes_away() {
    let mut play = Play::new((500.0, 300.0), App::default(), recorder);
    play.stage.click("Open");
    play.set(|held| held.gone = true);
    assert_eq!(play.held().log, ["recording true", "recording false"]);
    play.stage.keys("k");
    assert_eq!(play.held().log[2..], ["shortcut"]);
}

fn hotkey_at_start() {
    let mut play = Play::new((500.0, 300.0), App::default(), |held: &App, _, cx| {
        let (pressed, told) = (cx.entity(), cx.entity());
        let field = |id: &'static str| HotkeyField::new(id, id, "Press the keys").record_at_start();
        let added = field("Added")
            .on_record(move |press: &KeyPress, _, cx| {
                pressed.update(cx, |page, _| page.held.log.push(press.key.to_string()));
                match press.modifiers.control {
                    true => Ok(()),
                    false => Err("Hold Ctrl too".into()),
                }
            })
            .on_recording(move |on, cx| told.update(cx, |page, _| page.held.log.push(format!("recording {on}"))));
        let add = put(cx, |held: &mut App, _: &gpui::ClickEvent| held.gone = true);
        col()
            .child(Button::new("add", "Add").on_click(add))
            .child(field("Shut").reason(SharedString::from("Not here")))
            .children(held.gone.then_some(added))
            .into_any_element()
    });
    assert!(play.held().log.is_empty());
    play.stage.click("Add");
    play.stage.keys("k");
    assert!(play.stage.has("Hold Ctrl too"));
    play.stage.keys("ctrl-k");
    assert_eq!(play.held().log, ["recording true", "k", "k", "recording false"]);
    assert!(!play.stage.has("Hold Ctrl too"));
    // it has the focus, and does not start again by itself
    play.set(|held| held.log.clear());
    play.stage.keys("k");
    assert!(play.held().log.is_empty());
    play.stage.keys("enter");
    play.stage.click("Add");
    assert_eq!(
        play.held().log,
        ["recording true", "recording false"],
        "leaving it ends it"
    );
}

fn setting_error() {
    let mut play = Play::new((500.0, 300.0), true, |broken: &bool, _, _| {
        let row = Setting::new("Export folder", div()).error(broken.then(|| SharedString::from("It is gone")));
        row.into_any_element()
    });
    assert!(play.stage.has("It is gone"));
    play.set(|broken| *broken = false);
    assert!(!play.stage.has("It is gone"));
}

fn hotkey_held_start() {
    let mut play = Play::new((500.0, 300.0), App::default(), recorder);
    play.stage.keys("tab");
    play.stage.hold_key("enter", 3);
    assert_eq!(play.held().log, ["recording true"]);
}

fn hotkey_buttons() {
    let mut play = Play::new((500.0, 300.0), vec!["F5".to_owned()], |held: &Vec<String>, _, cx| {
        let names = held.iter().cloned().map(SharedString::from);
        HotkeyField::new("open", "Open", "Press the keys")
            .value(names)
            .on_clear(put(cx, |held: &mut Vec<String>, _: &gpui::ClickEvent| held.clear()))
            .default_keys(
                ["Space"],
                put(cx, |held: &mut Vec<String>, _: &gpui::ClickEvent| {
                    *held = vec!["Space".into()]
                }),
            )
            .into_any_element()
    });
    play.stage.click("Clear");
    assert!(play.held().is_empty());
    assert!(!play.stage.has("Clear"), "nothing is left to clear");
    play.stage.click("Default (Space)");
    assert_eq!(play.held(), ["Space"]);
    assert!(!play.stage.has("Default (Space)"));
}

fn sections() -> [SettingsGroup; 1] {
    let general = [
        Setting::new("Start page", div()),
        Setting::new("Export folder", div())
            .keywords(["disk"])
            .error(SharedString::from("It is gone")),
    ];
    let sections = [
        SettingsSection::new("general", "General", general),
        SettingsSection::new("history", "History", [Setting::new("Searches", div())]).no_reset(),
    ];
    [SettingsGroup::new(None, sections)]
}

fn page_whole() {
    let mut play = Play::new((800.0, 500.0), Vec::<String>::new(), |_, _, cx| {
        let reset = put(cx, |held: &mut Vec<String>, id: &Option<SharedString>| {
            held.push(format!("reset {}", id.clone().unwrap_or_default()))
        });
        let page = SettingsPage::new("settings", sections())
            .on_reset(reset)
            .on_done(put(cx, |held: &mut Vec<String>, _: &gpui::ClickEvent| {
                held.push("done".into())
            }));
        div().w_full().h(px(440.0)).child(page).into_any_element()
    });
    assert!(play.stage.heard().contains(&"It is gone".to_owned()));
    play.stage.click("Reset to defaults");
    play.stage.click("Reset");
    play.stage.click("Done");
    assert_eq!(play.held(), ["reset general", "done"]);
    play.stage.click("History");
    assert!(!play.stage.has("Reset to defaults"));
    play.stage.click("Search the settings");
    play.stage.type_text("disk");
    assert!(play.stage.has("General") && !play.stage.has("History"));
}

fn page_narrow() {
    let mut play = Play::new((1000.0, 500.0), 400.0, |width: &f32, _, _| {
        let page = SettingsPage::new("settings", sections());
        div().w(px(*width)).h(px(440.0)).child(page).into_any_element()
    });
    assert!(!play.stage.has("Back"));
    play.stage.click("History");
    assert!(!play.stage.has("History"), "the section stands in the list's place");
    play.stage.click("Back");
    assert!(play.stage.has("History"));
    play.set(|width| *width = 700.0);
    play.stage.click("History");
    assert!(play.stage.has("General") && !play.stage.has("Back"));
}

fn page_parts() {
    let mut play = Play::new((800.0, 500.0), Vec::<&'static str>::new(), |_, _, cx| {
        let press = |name: &'static str| {
            let told = put(cx, move |held: &mut Vec<&'static str>, _: &gpui::ClickEvent| {
                held.push(name)
            });
            Setting::new(name, Button::new("press", name).on_click(told))
        };
        let section = SettingsSection::new("jobs", "Jobs", [])
            .part("Your jobs", [press("weekly-copy")])
            .part("Shared jobs", [press("nightly-export")])
            .part("Old jobs", []);
        let page = SettingsPage::new("settings", [SettingsGroup::new(None, [section])]);
        div().w_full().h(px(440.0)).child(page).into_any_element()
    });
    assert!(play.stage.has("Your jobs part") && play.stage.has("Shared jobs part"));
    assert!(
        !play.stage.has("Old jobs part"),
        "a part without settings does not show"
    );
    // the buttons have the same id: the row of each one keeps them apart
    play.stage.click("weekly-copy");
    play.stage.click("nightly-export");
    assert_eq!(play.held(), ["weekly-copy", "nightly-export"]);
    play.stage.click("Search the settings");
    play.stage.type_text("nightly");
    assert!(play.stage.has("Jobs") && play.stage.has("Shared jobs part"));
    assert!(!play.stage.has("Your jobs part"));
}

fn dense_rows() {
    let mut play = Play::new((800.0, 500.0), (), |_, _, _| {
        let row = |title: &'static str| Setting::new(title, div());
        let card = SettingCard::new([row("One"), row("Two")]);
        div()
            .w_full()
            .child(div().relative().child(sokkel_gpui::probe("card")).child(card))
            .into_any_element()
    });
    // two rows of 40, the rule between them and the card's own edge
    assert_eq!(play.stage.find("card").size.height, px(83.0));
}
