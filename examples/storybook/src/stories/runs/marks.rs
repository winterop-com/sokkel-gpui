use gpui::{App, Window, div, prelude::*, px};
use sokkel_gpui::{
    AccountMenu, Button, Empty, Icon, LoadingBar, LoadingBarTone, MenuItem, Rail, RailEntry, RailFoot, RailGroup,
    RelativeTime, TextExt, TextRole, Timeline, TimelineEvent, col, icons, row, tokens,
};
use sokkel_gpui_charts::Sparkline;

use crate::{Story, page, shelf, still};

/// 9:00 on 18 November 2026.
const NOW: i64 = 1_794_992_400_000;
const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

fn times(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let away = [
        ("now", -20_000),
        ("minutes", -3 * MINUTE),
        ("hours", -5 * HOUR),
        ("yesterday", -26 * HOUR),
        ("weeks", -20 * DAY),
        ("ahead", 2 * HOUR),
    ];
    let long = away.map(|(id, away)| RelativeTime::new(id, NOW + away).now(NOW));
    let short = away.map(|(id, away)| RelativeTime::new((id, 1usize), NOW + away).now(NOW).short());
    page()
        .child(shelf("Long", window, cx).children(long))
        .child(shelf("Short", window, cx).children(short))
        .child(
            shelf("Horizon", window, cx).child(RelativeTime::new("dated", NOW - 40 * DAY).now(NOW).horizon(30 * DAY)),
        )
}

fn history(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let events = [
        TimelineEvent::new("queued", "Queued by ada")
            .at("09:00:02")
            .tone("queued"),
        TimelineEvent::new("extract", "extract finished")
            .at("09:00:41")
            .detail("39 s, 18,204 rows")
            .tone("succeeded"),
        TimelineEvent::new("transform", "transform failed")
            .at("09:02:10")
            .detail("exit 1: a column is missing: depth_m")
            .tone("failed"),
        TimelineEvent::new("retry", "Retried by grace")
            .at("09:04:55")
            .icon(icons::ROTATE_CCW)
            .content(
                div()
                    .p(px(12.0))
                    .border_1()
                    .border_color(t.color("border"))
                    .rounded(t.radius("surface"))
                    .text_role(&t, TextRole::Help)
                    .child("The export writes the column again from today."),
            ),
        TimelineEvent::new("again", "transform is running")
            .at("09:05:01")
            .detail("try 2 of 3")
            .tone("running"),
    ];
    page().child(div().w(px(420.0)).child(Timeline::new("history", events)))
}

fn sparks(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let values = [4.0, 6.0, 5.0, 9.0, 7.0, 11.0, 8.0, 12.0, 10.0];
    page()
        .child(
            shelf("Colors", window, cx)
                .child(Sparkline::new(values).label("Runs an hour"))
                .child(Sparkline::new(values).ink(t.color("good")))
                .child(Sparkline::new(values.into_iter().rev()).ink(t.color("critical"))),
        )
        .child(
            shelf("Sizes", window, cx)
                .child(Sparkline::new(values).size(px(120.0), px(16.0)))
                .child(Sparkline::new(values).size(px(64.0), px(16.0)))
                .child(Sparkline::new(values).size(px(200.0), px(48.0))),
        )
        .child(
            shelf("Still", window, cx)
                .child(Sparkline::new([3.0, 3.0, 3.0]))
                .child(Sparkline::new([3.0]).size(px(32.0), px(16.0))),
        )
}

fn account(room: RailFoot) -> AccountMenu {
    AccountMenu::new("account", room, "ada")
        .detail("admin")
        .location("tidevann.example.org")
        .on_settings(|_, _| {})
        .on_appearance(|_, _| {})
        .on_shortcuts(|_, _| {})
        .on_sign_out(|_, _| {})
        .items([MenuItem::action("What is new", |_, _, _| {})
            .icon(icons::SPARKLES)
            .into()])
}

fn rail(id: &'static str, foot: fn(RailFoot) -> AccountMenu) -> Rail {
    let entry = |id: &'static str, label: &'static str, icon: Icon| RailEntry::new(id, label).icon(icon);
    let groups = [RailGroup::new(
        "main",
        [
            entry("runs", "Runs", icons::PLAY).active(id == "full"),
            entry("jobs", "Jobs", icons::BOXES),
        ],
    )];
    Rail::new(id, "Tidevann", groups).foot(move |room, _, _| foot(room))
}

fn accounts(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let edge = tokens(window, cx).color("border");
    let framed = |rail: Rail| {
        div()
            .flex()
            .flex_none()
            .h_full()
            .border_1()
            .border_color(edge)
            .child(rail)
    };
    row()
        .size_full()
        .items_stretch()
        .p(px(24.0))
        .gap(px(24.0))
        .child(framed(rail("full", account)))
        .child(framed(rail("icons", account).collapsed(true)))
        .child(framed(rail("local", |room| {
            AccountMenu::new("account", room, "Local")
                .local()
                .on_settings(|_, _| {})
                .on_sign_in(|_, _| {})
        })))
        .child(col().flex_1())
}

fn nothing(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let missing = Empty::new("missing", "No such run")
        .description("run_toos50a8 is not on this server. It may be older than the 30 days that runs are kept.")
        .action(Button::new("back", "All runs").outline());
    let fresh = Empty::new("fresh", "No jobs yet")
        .icon(icons::BOXES)
        .description("A job is a list of steps and when to run them.")
        .action(Button::new("new", "New job"))
        .action(Button::new("read", "Read how").outline());
    row().size_full().items_stretch().child(missing).child(fresh)
}

fn waits(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let bar = |id: &'static str, tone| LoadingBar::new(id).tone(tone);
    let line = |known: &'static str, sliding: &'static str, tone| {
        row()
            .w_full()
            .gap(px(24.0))
            .child(div().flex_1().child(bar(known, tone).value(0.4).label("Export")))
            .child(div().flex_1().child(bar(sliding, tone)))
    };
    page()
        .child(line("primary", "primary-slides", LoadingBarTone::Primary))
        .child(line("muted", "muted-slides", LoadingBarTone::Muted))
        .child(div().w_full().text_color(t.color("destructive")).child(line(
            "current",
            "current-slides",
            LoadingBarTone::Current,
        )))
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Empty", "Pages", (900.0, 320.0), |_, cx| still(cx, nothing)),
        Story::new("Relative time", "Lengths", (740.0, 230.0), |_, cx| still(cx, times))
            .act("hover", |s| {
                s.hover("5 hours ago");
                s.advance(std::time::Duration::from_millis(600));
            })
            .act("focus", |s| s.keys("tab tab")),
        Story::new("Timeline", "History", (516.0, 400.0), |_, cx| still(cx, history)),
        Story::new("Loading bar", "Tones", (520.0, 130.0), |_, cx| still(cx, waits)),
        Story::new("Sparkline", "Looks", (660.0, 280.0), |_, cx| still(cx, sparks)),
        Story::new("Account menu", "Rooms", (820.0, 420.0), |_, cx| still(cx, accounts))
            .act("open", |s| s.click("Account"))
            .act("focus", |s| s.keys("tab tab tab")),
    ]
}
