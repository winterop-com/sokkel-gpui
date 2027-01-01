use std::time::Duration;

use gpui::{App, Context, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, ControlSize, DetailPane, DetailSection, Fact, IconButton, MenuItem, Notice, NotificationInbox,
    RefreshControl, ServerCheck, ServerMenu, ServerState, StatusColor, StatusLook, col, icons, now, row, tokens,
};

use crate::{Story, page, shelf, still};

fn degraded() -> ServerState {
    ServerState::Own(StatusLook::new("Degraded", StatusColor::Warning))
}

fn checked(menu: ServerMenu, cx: &App) -> ServerMenu {
    menu.environment("production")
        .check(ServerCheck::new("api", ServerState::Up).detail("48 ms"))
        .check(ServerCheck::new("worker", degraded()).detail("214 jobs queued"))
        .check(ServerCheck::new("scheduler", ServerState::Checking))
        .checked_at(now(cx) - 12_000)
}

fn servers(window: &mut Window, cx: &mut gpui::App) -> impl IntoElement + use<> {
    let menu = |id: &'static str, state| ServerMenu::new(id, "Tidevann", state);
    page()
        .child(
            shelf("States", window, cx)
                .child(menu("up", ServerState::Up).version("2.4.0"))
                .child(menu("down", ServerState::Down).version("2.4.0"))
                .child(menu("checking", ServerState::Checking).version("2.4.0")),
        )
        .child(
            shelf("Quiet", window, cx)
                .child(menu("well", ServerState::Up).version("2.4.0").quiet())
                .child(menu("wrong", ServerState::Down).version("2.4.0").quiet())
                .child(
                    menu("own-pane", ServerState::Up)
                        .version("2.4.0")
                        .on_press(|_, _, _| {}),
                ),
        )
        .child(
            shelf("Checks", window, cx).child(
                checked(ServerMenu::new("checks", "Tidevann records", degraded()), cx)
                    .version("3.1.0")
                    .fact("records.example.org")
                    .fact("Keeps what it receives on disk")
                    .on_recheck(|_, _, _| {})
                    .on_check(|_, _, _| {})
                    .item(MenuItem::action("What this server offers", |_, _, _| {}).icon(icons::BLOCKS)),
            ),
        )
}

struct Inbox {
    read: bool,
}

impl Render for Inbox {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let new = !self.read;
        let read = cx.listener(|this, _: &gpui::ClickEvent, _, cx| {
            this.read = true;
            cx.notify();
        });
        let notices = [
            Notice::new("export", "nightly-export failed", "4 min ago")
                .line("The upload step timed out after 3 tries.")
                .tone(StatusColor::Critical)
                .unread(new),
            Notice::new("mention", "grace mentioned you", "18 min ago")
                .line("In harbor: \"can you look at the sync before 10?\"")
                .unread(new),
            Notice::new("sync", "sync-inventory completed with errors", "1 h ago")
                .line("12 rows were skipped in validate.")
                .tone(StatusColor::Warning)
                .unread(new),
            Notice::new("index", "rebuild-index succeeded", "Yesterday at 23:10").tone(StatusColor::Good),
            Notice::new("team", "linus added you to larkspur", "Monday"),
            Notice::new("welcome", "Welcome to Tidevann", "1 December"),
        ];
        row()
            .size_full()
            .items_start()
            .justify_between()
            .p(px(24.0))
            .child(div().pl(px(288.0)).child(NotificationInbox::new("none", [])))
            .child(
                NotificationInbox::new("inbox", notices)
                    .default_open(true)
                    .on_open(|_, _, _| {})
                    .on_mark_all_read(read),
            )
    }
}

struct Refresh {
    interval: Duration,
    paused: bool,
}

impl Render for Refresh {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        page()
            .child(
                RefreshControl::new("control")
                    .interval(self.interval)
                    .on_refresh(|_, _, _| {})
                    .updated("Updated 14:02:11")
                    .on_interval(cx.listener(|this, interval: &Duration, _, cx| {
                        this.interval = *interval;
                        cx.notify();
                    }))
                    .paused(self.paused)
                    .on_paused(cx.listener(|this, paused: &bool, _, cx| {
                        this.paused = *paused;
                        cx.notify();
                    })),
            )
            .child(
                RefreshControl::new("off")
                    .on_refresh(|_, _, _| {})
                    .refreshing(true)
                    .updated("Refreshing"),
            )
    }
}

fn detail() -> DetailPane {
    let run = DetailSection::new("Run")
        .summary("The upload step timed out after 3 tries. Nothing was written to harbor.")
        .facts([
            Fact::new("Job", "nightly-export"),
            Fact::new("Started by", "ada"),
            Fact::new("Took", "12 min 4 s"),
            Fact::missing("Finished"),
        ]);
    let place = DetailSection::new("Storage")
        .action(
            IconButton::new("copy", icons::COPY, "Copy the path")
                .size(ControlSize::Xs)
                .on_click(|_, _, _| {}),
        )
        .facts([
            Fact::new("Path", "exports/2026/12/harbor-stations-and-their-readings.parquet"),
            Fact::new("Kept until the next full export", "31 days"),
        ]);
    DetailPane::new([run, place])
        .action(
            Button::new("again", "Run again")
                .size(ControlSize::Sm)
                .on_click(|_, _, _| {}),
        )
        .action(
            Button::new("log", "Open the log")
                .outline()
                .size(ControlSize::Sm)
                .on_click(|_, _, _| {}),
        )
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("server menu", "", (720.0, 520.0), |_, cx| still(cx, servers))
            .act("menu", |s| s.click("Server: Tidevann records 3.1.0, Degraded"))
            .act("tooltip", |s| {
                s.hover("Server: Tidevann records 3.1.0, Degraded");
                s.advance(Duration::from_secs(1));
            })
            .act("focus", |s| s.keys("tab")),
        Story::new("notification inbox", "", (760.0, 480.0), |_, cx| {
            cx.new(|_| Inbox { read: false }).into()
        })
        .act("hover", |s| s.hover("Unread: grace mentioned you"))
        .act("focus", |s| s.keys("tab tab"))
        .act("read", |s| s.click("Mark all as read"))
        .act("empty", |s| s.click("Notifications")),
        Story::new("refresh control", "", (660.0, 280.0), |_, cx| {
            cx.new(|_| Refresh {
                interval: Duration::from_secs(30),
                paused: false,
            })
            .into()
        })
        .act("menu", |s| s.click("Refresh every: 30s"))
        .act("paused", |s| s.click("Pause"))
        .act("chosen", |s| {
            s.click("Refresh every: 30s");
            s.click("5m");
        }),
        Story::new("detail pane", "", (380.0, 460.0), |_, cx| {
            still(cx, |window, cx| {
                let t = tokens(window, cx);
                col()
                    .size_full()
                    .bg(t.color("card"))
                    .child(detail())
                    .child(div().id(SharedString::from("rest")).flex_1())
            })
        }),
    ]
}
