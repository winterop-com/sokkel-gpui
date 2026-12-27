use gpui::{AnyView, App, Context, IntoElement, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, ControlSize, HotkeyField, KeyCaps, KeyPress, Setting, SettingCard, SettingRow, SettingsDialog,
    SettingsGroup, SettingsPage, SettingsSection, Switch, TextExt, TextRole, ThemePicker, col, desktop, icons, row,
    tokens,
};

use super::window_buttons;
use crate::{Story, page, still};

#[derive(Clone, Copy, Default)]
struct Look {
    window: bool,
    ruled: bool,
    unsaved: bool,
}

struct Settings {
    look: Look,
    icon: bool,
    keys: Vec<SharedString>,
}

impl Settings {
    fn groups(&self, cx: &mut Context<Self>) -> Vec<SettingsGroup> {
        let icon = Switch::new("icon", "Icon in the menu bar")
            .checked(self.icon)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.icon = *on;
                cx.notify();
            }));
        let folder = Button::new("folder", "Choose").size(ControlSize::Sm).outline();
        let view = cx.entity();
        let keys = HotkeyField::new("keys", "Open Tidevann", "Press the keys")
            .value(self.keys.clone())
            .on_record(move |press, _, cx| {
                let names = press.names(cx);
                view.update(cx, |this, cx| {
                    this.keys = names;
                    cx.notify();
                });
                Ok(())
            });
        let general = [
            Setting::new("Open Tidevann", keys).description("From any program."),
            Setting::new("Icon in the menu bar", icon).description("The jobs that run now, one press away."),
            Setting::new("Export folder", folder)
                .description("Where `nightly-export` leaves its copy.")
                .keywords(["disk"])
                .error(SharedString::from("The folder harbor is not there any more.")),
            Setting::new(
                "Language",
                Button::new("language", "English").size(ControlSize::Sm).outline(),
            ),
        ];
        let look = ThemePicker::new("look").system().settings(cx);
        vec![
            SettingsGroup::new(
                Some("Tidevann".into()),
                [
                    SettingsSection::new("general", "General", general).icon(icons::SETTINGS),
                    SettingsSection::new("appearance", "Appearance", look).icon(icons::PALETTE),
                ],
            ),
            SettingsGroup::new(
                Some("Privacy".into()),
                [SettingsSection::new(
                    "history",
                    "History",
                    [Setting::new(
                        "Searches",
                        Button::new("forget", "Forget").size(ControlSize::Sm).outline(),
                    )],
                )
                .icon(icons::CLOCK)
                .no_reset()],
            ),
        ]
    }
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = self.look;
        let page = SettingsPage::new("settings", self.groups(cx))
            .on_reset(|_, _, _| {})
            .when(look.window, |page| page.head().on_done(|_, _, _| {}))
            .when(look.ruled, |page| page.ruled())
            .when(look.unsaved, |page| {
                page.foot_error(SharedString::from("Not saved: the disk is full."))
            });
        div()
            .relative()
            .size_full()
            .child(desktop::buttons(look.window, page))
            .when(look.window, |page| page.child(window_buttons()))
    }
}

fn settings(look: Look, cx: &mut App) -> AnyView {
    cx.new(|_| Settings {
        look,
        icon: true,
        keys: ["\u{2325}", "Space"].map(Into::into).to_vec(),
    })
    .into()
}

fn cards(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let button = |id: &'static str| Button::new(id, "Change").size(ControlSize::Sm).outline();
    page()
        .child(SettingCard::new([
            Setting::new("Start page", button("start")).description("Where Tidevann opens."),
            Setting::new("Language", button("language")),
            Setting::new("Time zone", button("zone")).note("Runs already queued keep theirs."),
        ]))
        .child(Setting::new("By itself", button("self")).description("A setting outside any card."))
        .child(
            SettingRow::new("dense", "Dense, by itself")
                .description(SharedString::from("Without a card."))
                .control(button("dense"))
                .dense(),
        )
}

/// One of each: with keys, with none, with an error, and one that cannot be changed.
fn hotkeys(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let field = |id: &'static str, label: &'static str| {
        HotkeyField::new(id, label, "Press the keys").on_record(|press: &KeyPress, _, _| {
            let held = press.modifiers;
            match held.control || held.alt || held.platform {
                true => Ok(()),
                false => Err("Hold Cmd, Ctrl or Option too, so other programs keep theirs.".into()),
            }
        })
    };
    page()
        .child(
            field("open", "Open Tidevann")
                .value(["\u{2303}", "\u{2318}", "T"])
                .on_clear(|_, _, _| {})
                .default_keys(["\u{2325}", "Space"], |_, _, _| {}),
        )
        .child(field("jobs", "Show the jobs"))
        .child(
            field("export", "Start nightly-export")
                .value(["\u{2325}", "E"])
                .error(SharedString::from("Another program has these keys.")),
        )
        .child(
            field("harbor", "Open harbor")
                .value(["F5"])
                .reason(SharedString::from("Set by grace for everyone.")),
        )
}

fn caps(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let line = |words: &'static str, caps: KeyCaps| row().gap(px(8.0)).child(words).child(caps);
    page().child(
        col()
            .gap(px(12.0))
            .text_role(&t, TextRole::Help)
            .child(line("Open", KeyCaps::new(["\u{23ce}"])))
            .child(line("Move", KeyCaps::new(["\u{2191}", "\u{2193}"])))
            .child(line("Search", KeyCaps::shortcut("mod-k")))
            .child(line("Go to the jobs", KeyCaps::shortcut("g j")))
            .child(line("Open from any program", KeyCaps::new(["Option", "Space"]))),
    )
}

/// A section with a setting of its own and two parts, and a section with parts only.
fn parted() -> [SettingsGroup; 1] {
    let switch = |name: &'static str, on| Switch::new(name, name).checked(on).on_change(|_, _, _| {});
    let job = |name: &'static str, words: &'static str| Setting::new(name, switch(name, true)).description(words);
    let limit = Button::new("limit", "Four").size(ControlSize::Sm).outline();
    let mail = |name: &'static str| Setting::new(name, switch(name, false));
    let jobs = SettingsSection::new("jobs", "Jobs", [Setting::new("Jobs at one time", limit)])
        .part("Your jobs", [job("sync-inventory", "Each hour, for harbor.")])
        .part(
            "Shared jobs",
            [
                job("nightly-export", "Each night, for all projects."),
                job("weekly-copy", "Each Sunday, for juniper."),
            ],
        );
    let mail = SettingsSection::new("mail", "Mail", [])
        .part("For you", [mail("Failed runs")])
        .part("For the project", [mail("Weekly summary")]);
    [SettingsGroup::new(
        None,
        [jobs.icon(icons::SETTINGS), mail.icon(icons::BELL)],
    )]
}

fn parts_page(_: &mut Window, _: &mut App) -> gpui::AnyElement {
    let page = SettingsPage::new("settings", parted()).on_reset(|_, _, _| {});
    div().size_full().child(page).into_any_element()
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("settings page", "parts", (900.0, 520.0), |_, cx| still(cx, parts_page))
            .act("only", |s| s.click("Mail"))
            .act("search", |s| {
                s.click("Search the settings");
                s.type_text("night");
            }),
        Story::new("settings dialog", "parts", (1000.0, 640.0), |_, cx| {
            still(cx, |_, _| {
                SettingsDialog::new("settings", parted())
                    .on_close(|_, _, _| {})
                    .on_reset(|_, _, _| {})
                    .into_any_element()
            })
        })
        .light_only()
        .act("only", |s| s.click("Mail")),
        Story::new("settings page", "", (840.0, 520.0), |_, cx| {
            settings(Look::default(), cx)
        })
        .act("appearance", |s| s.click("Appearance"))
        .act("search", |s| {
            s.click("Search the settings");
            s.type_text("disk");
        })
        .act("reset", |s| s.click("Reset to defaults")),
        Story::new("settings page", "in a window", (840.0, 520.0), |_, cx| {
            settings(
                Look {
                    window: true,
                    ..Default::default()
                },
                cx,
            )
        }),
        Story::new("settings page", "ruled", (840.0, 560.0), |_, cx| {
            settings(
                Look {
                    ruled: true,
                    unsaved: true,
                    ..Default::default()
                },
                cx,
            )
        })
        .light_only(),
        Story::new("settings page", "narrow", (480.0, 480.0), |_, cx| {
            settings(
                Look {
                    window: true,
                    ..Default::default()
                },
                cx,
            )
        })
        .light_only()
        .act("section", |s| s.click("General")),
        Story::new("setting card", "", (640.0, 460.0), |_, cx| still(cx, cards)),
        Story::new("hotkey field", "", (460.0, 340.0), |_, cx| still(cx, hotkeys))
            .act("focus", |s| s.keys("tab"))
            .act("recording", |s| s.click("Open Tidevann"))
            .act("refused", |s| {
                s.click("Show the jobs");
                s.keys("k");
            }),
        Story::new("key caps", "", (360.0, 220.0), |_, cx| still(cx, caps)),
    ]
}
