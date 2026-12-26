use gpui::{AnyView, App, Context, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, DialogClose, LinkedText, NoAccess, NumberField, Setting, SettingRow, SettingsDialog, SettingsGroup,
    SettingsSection, Side, Switch, TextExt, TextLinkVariant, TextRole, Tour, TourStep, Typed, col, desktop, icons, row,
    tokens, tour_target,
};

use crate::{Story, page, still};

struct Settings {
    open: bool,
    failed: bool,
}

impl Settings {
    fn groups(&self, cx: &mut Context<Self>) -> Vec<SettingsGroup> {
        let button = |id: &'static str, label: &'static str| Button::new(id, label).outline().on_click(|_, _, _| {});
        let failed = Switch::new("failed", "Failed runs")
            .checked(self.failed)
            .on_change(cx.listener(|this, on: &bool, _, cx| {
                this.failed = *on;
                cx.notify();
            }));
        vec![
            SettingsGroup::new(
                None,
                [
                    SettingsSection::new(
                        "general",
                        "General",
                        [
                            Setting::new("Start page", button("start", "Overview"))
                                .description("Where Tidevann opens.")
                                .keywords(["home"]),
                            Setting::new("Export folder", button("folder", "Choose"))
                                .description("Where `nightly-export` writes a copy of what it sends to harbor.")
                                .note("Runs already queued keep the folder they started with."),
                            Setting::new("Language", button("language", "English")),
                        ],
                    )
                    .icon(icons::SETTINGS),
                    SettingsSection::new(
                        "appearance",
                        "Appearance",
                        [Setting::new("Scheme", button("scheme", "System"))],
                    )
                    .icon(icons::PALETTE),
                ],
            ),
            SettingsGroup::new(
                Some("Tidevann".into()),
                [
                    SettingsSection::new(
                        "notifications",
                        "Notifications",
                        [
                            Setting::new("Failed runs", failed)
                                .description("Tell ada when a run fails, with its first problem."),
                            Setting::new("Weekly summary", button("summary", "Off")),
                        ],
                    )
                    .icon(icons::BELL)
                    .lead("Ada hears of these by mail and in the inbox.")
                    .foot("Mail goes to ada@tidevann.example."),
                    SettingsSection::new(
                        "account",
                        "Account",
                        [Setting::new("Password", button("password", "Change"))],
                    )
                    .icon(icons::USER)
                    .no_reset(),
                ],
            ),
        ]
    }
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let groups = self.groups(cx);
        let close = cx.listener(|this, _: &DialogClose, _, cx| {
            this.open = false;
            cx.notify();
        });
        page()
            .child(Button::new("open", "Settings").on_click(cx.listener(|this, _, _, cx| {
                this.open = true;
                cx.notify();
            })))
            .when(self.open, |p| {
                p.child(
                    SettingsDialog::new("settings", groups)
                        .on_close(close)
                        .on_reset(|_, _, _| {}),
                )
            })
    }
}

struct Toured {
    open: bool,
}

impl Render for Toured {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let end = cx.listener(|this, _: &DialogClose, _, cx| {
            this.open = false;
            cx.notify();
        });
        let steps = [
            TourStep::new(
                "Welcome to Tidevann",
                "A short look at where the jobs are and how one starts.",
            ),
            TourStep::new(
                "Start a job",
                "New starts a job now: `nightly-export`, `sync-inventory` or one of your own.",
            )
            .target("new"),
            TourStep::new(
                "The last run",
                "What ran last and how it went. Press it to read its log.",
            )
            .target("last")
            .side(Side::Top)
            .interactive(),
        ];
        page()
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .child(div().text_role(&t, TextRole::PageTitle).child("Jobs"))
                    .child(
                        div()
                            .relative()
                            .child(Button::new("new", "New").on_click(|_, _, _| {}))
                            .child(tour_target("new")),
                    ),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .mt(px(120.0))
                    .p(px(16.0))
                    .border_1()
                    .border_color(t.color("border"))
                    .rounded(t.radius("surface"))
                    .child("nightly-export ran at 02:00 and succeeded in 4 minutes.")
                    .child(tour_target("last")),
            )
            .when(self.open, |p| p.child(Tour::new("tour", steps).on_close(end)))
    }
}

fn settings(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| Settings {
        open: true,
        failed: true,
    })
    .into()
}

/// The whole window, with none of a story's padding.
struct Refused {
    busy: bool,
    lights: bool,
    /// In words of the app's own.
    own: bool,
}

impl Render for Refused {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let page = NoAccess::new("no-access", "grace@tidevann.example")
            .on_sign_out(|_, _, _| {})
            .mark(icons::WAVES.size(px(16.0)))
            .name("Tidevann")
            .detail("Harbor team")
            .busy(self.busy)
            .action(Button::new("ask", "Ask for access").on_click(|_, _, _| {}));
        let page = match self.own {
            true => page
                .title("Not on this watch")
                .reason("Tonight the harbor is Ada's. Yours begins at six.")
                .signed_in_as("Standing by as")
                .sign_out_label("Leave the watch"),
            false => page,
        };
        desktop::buttons(self.lights, page)
    }
}

fn narrow_row(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    col().p(px(16.0)).child(
        SettingRow::new("start-page", "Start page")
            .description(SharedString::from("Where Tidevann opens."))
            .control(Button::new("start", "Overview").outline().on_click(|_, _, _| {})),
    )
}

/// A field that nothing gives a width is as wide as twenty letters.
fn number_row(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    col().w_full().p(px(16.0)).child(
        SettingRow::new("keep", "Keep runs")
            .description(SharedString::from("How long a finished run stays in the list."))
            .control(NumberField::new("days", "Days").bare().value(30.0)),
    )
}

/// A note that is a sentence with links: whose data a setting shows, and under which license.
fn linked_note(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let note = LinkedText::new("attribution")
        .text("Tides from ")
        .link_as(TextLinkVariant::Inline, "Larkspur Pilots", |_, _, _| {})
        .text(", under the ")
        .link_as(TextLinkVariant::Inline, "Harbor Data License", |_, _, _| {})
        .text(".");
    col().p(px(16.0)).child(
        SettingRow::new("tides", "Tides from")
            .description(SharedString::from("Where the tide tables are read."))
            .control(Button::new("source", "Larkspur").outline().on_click(|_, _, _| {}))
            .note_element(note.into_any_element()),
    )
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("settings dialog", "", (1000.0, 640.0), settings)
            .act("section", |s| s.click("Notifications"))
            .act("search", |s| s.type_text("fail"))
            .act("no_match", |s| s.type_text("xyzzy"))
            .act("focus", |s| s.keys("tab tab"))
            .act("reset", |s| s.click("Reset to defaults")),
        Story::new("settings dialog", "phone", (390.0, 700.0), settings)
            .phone()
            .act("section", |s| s.click("General")),
        Story::new("settings dialog", "narrow row", (400.0, 160.0), |_, cx| {
            still(cx, narrow_row)
        })
        .light_only(),
        Story::new("settings dialog", "number row", (800.0, 120.0), |_, cx| {
            still(cx, number_row)
        })
        .light_only(),
        Story::new("settings dialog", "linked note", (400.0, 220.0), |_, cx| {
            still(cx, linked_note)
        }),
        Story::new("tour", "", (760.0, 460.0), |_, cx| {
            cx.new(|_| Toured { open: true }).into()
        })
        .act("target", |s| {
            s.click("Next");
            s.advance(std::time::Duration::from_millis(400));
        })
        .act("last", |s| {
            s.keys("enter enter");
            s.advance(std::time::Duration::from_millis(400));
        })
        .act("ended", |s| s.keys("escape")),
        Story::new("no access", "", (720.0, 520.0), |_, cx| {
            cx.new(|_| Refused {
                busy: false,
                lights: false,
                own: false,
            })
            .into()
        }),
        Story::new("no access", "own title bar", (720.0, 520.0), |_, cx| {
            cx.new(|_| Refused {
                busy: false,
                lights: true,
                own: false,
            })
            .into()
        })
        .light_only(),
        Story::new("no access", "own words", (720.0, 520.0), |_, cx| {
            cx.new(|_| Refused {
                busy: false,
                lights: false,
                own: true,
            })
            .into()
        })
        .light_only(),
        Story::new("no access", "phone", (390.0, 600.0), |_, cx| {
            cx.new(|_| Refused {
                busy: true,
                lights: false,
                own: false,
            })
            .into()
        })
        .phone()
        .light_only(),
    ]
}
