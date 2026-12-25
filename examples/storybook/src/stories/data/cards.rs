use std::time::Duration;

use gpui::{Hsla, div, linear_color_stop, linear_gradient, point, prelude::*, px};
use sokkel_gpui::{
    Badge, BadgeVariant, Chip, ChipTone, DownloadButton, DownloadProgress, DownloadState, Fact, ItemCard, MenuItem,
    ServerMenu, ServerState, Stat, TagChips, TaskAction, TaskCard, TaskEnd, TaskState, col, icons, row, tokens,
};

use super::NOW;
use crate::{Story, shelf, still};

fn verbs() -> Vec<MenuItem> {
    vec![
        MenuItem::action("Rename", |_, _, _| {}).into(),
        MenuItem::action("Duplicate", |_, _, _| {}).into(),
        MenuItem::Separator,
        MenuItem::action("Archive", |_, _, _| {}).into(),
    ]
}

fn picture(from: Hsla, to: Hsla) -> impl IntoElement {
    div().size_full().bg(linear_gradient(
        135.0,
        linear_color_stop(from, 0.0),
        linear_color_stop(to, 1.0),
    ))
}

fn task(id: &'static str, title: &'static str, state: TaskState) -> TaskCard {
    TaskCard::new(id, title, state)
        .code("T-412")
        .started_at(NOW - 247_000)
        .now(NOW)
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("ItemCard", "Cards", (980.0, 580.0), |_, cx| {
            still(cx, |window, cx| {
                let t = tokens(window, cx);
                let (blue, green) = (t.color("chart-1"), t.color("chart-3"));
                let line = || row().items_stretch().w_full().gap(px(16.0));
                let third = |el: ItemCard| div().flex().flex_1().min_w_0().child(el);
                col().w_full().gap(px(16.0)).children([
                    line()
                        .child(third(
                            ItemCard::new("harbor", "Harbor intake")
                                .code("harbor")
                                .icon(icons::BOX)
                                .description("Takes in the day's files, checks them against the inventory and hands them on.")
                                .status(Chip::status("state", "running", cx))
                                .status("6 jobs")
                                .fact("Runs", "1,204")
                                .fact("Failed", "3")
                                .fact("Last", "2 min ago")
                                .menu(verbs())
                                .on_select(|_, _, _| {}),
                        ))
                        .child(third(
                            ItemCard::new("juniper", "Juniper")
                                .code("juniper")
                                .icon(icons::ARCHIVE)
                                .description("The chosen one.")
                                .status(Badge::new("kind", "archive").variant(BadgeVariant::Secondary))
                                .fact("Runs", "88")
                                .fact("Failed", "0")
                                .selected(true)
                                .menu(verbs())
                                .on_select(|_, _, _| {}),
                        ))
                        .child(third(
                            ItemCard::new(
                                "larkspur",
                                "Larkspur, the nightly export of every table to the archive in the other building and back",
                            )
                            .description("A long title takes two lines, the whole of it said on hover. The description takes three at the most and is then cut, so that a grid of cards keeps an even height whatever was written in it by the people who made them, as this one was.")
                            .fact("Tables", "214")
                            .fact("Rows", "48,210,377")
                            .fact("Size", "1.2 TB")
                            .fact("Typical run", "4 min 12 s")
                            .href("https://tidevann.example/larkspur"),
                        )),
                    line()
                        .child(third(
                            ItemCard::new("pictured", "Sync inventory")
                                .media(picture(blue, green))
                                .status(Chip::new("tag", "nightly").tone(ChipTone::Outline))
                                .menu(verbs()),
                        ))
                        .child(third(
                            ItemCard::of_code("coded", "exp-4127")
                                .description("Without a name its code is the title.")
                                .icon(icons::DATABASE),
                        ))
                        .child(third(ItemCard::new("bare", "Only a title"))),
                ])
            })
        })
        .act("hover", |s| s.hover("Harbor intake"))
        .act("focus", |s| s.keys("tab"))
        .act("focus_chosen", |s| s.keys("tab tab tab"))
        .act("menu", |s| s.click("More actions"))
        .act("whole_title", |s| {
            let card = s.find("Larkspur, the nightly export of every table to the archive in the other building and back");
            s.move_to(card.origin + point(px(60.0), px(30.0)));
            s.advance(std::time::Duration::from_secs(1));
        }),
        Story::new("ItemCard", "With elements of the app's own", (700.0, 240.0), |_, cx| {
            still(cx, |_, cx| {
                let waits = DownloadProgress::Share(0.0);
                let half = || div().flex_1().min_w_0();
                let card = ItemCard::new("card", "tide-7b-instruct")
                    .code("tidevann \u{b7} Q4_K_M")
                    .description_element(TagChips::new("tags", ["packed", "tools", "code"]))
                    .status(Badge::new("format", "packed").variant(BadgeVariant::Secondary).mono())
                    .fact("Size", "4.1 GB");
                let stat = Stat::new("state", "State", "ready")
                    .value_element(Chip::status("chip", "up", cx))
                    .note("for 5 h 12 min")
                    .tile();
                let waiting = DownloadButton::new("pull", DownloadState::Running(waits))
                    .share_words("Queued")
                    .on_cancel(|_, _, _| {});
                let server = ServerMenu::new("runner", "Local runner", ServerState::Down).words("Runner", "Stopped");
                row().items_start().w_full().gap(px(16.0)).child(half().child(card)).child(
                    half().child(
                        col()
                            .gap(px(12.0))
                            .child(stat)
                            .child(row().gap(px(12.0)).child(waiting).child(server)),
                    ),
                )
            })
        }),
        Story::new("TaskCard", "States", (820.0, 440.0), |_, cx| {
            still(cx, |window, cx| {
                let line = || row().items_start().w_full().gap(px(16.0));
                let half = |caption: &str, el: TaskCard, window: &gpui::Window, cx: &gpui::App| {
                    col().flex_1().min_w_0().child(shelf(caption, window, cx).child(div().w_full().child(el)))
                };
                col().w_full().gap(px(16.0)).children([
                    line()
                        .child(half(
                            "under way, with who, what, facts and actions",
                            task("run", "Export harbor", TaskState::Executing)
                                .from(TaskEnd::new("nightly-export").icon(icons::ROCKET))
                                .to(TaskEnd::new("Archive").icon(icons::DATABASE))
                                .facts([Fact::new("Rows", "1,204,310").numeric(), Fact::new("Started by", "ada")])
                                .action(TaskAction::new("Pause", |_, _| {}).icon(icons::PAUSE).primary())
                                .action(
                                    TaskAction::new("Cancel run", |_, _| {})
                                        .destructive()
                                        .confirm("Cancel the export of harbor?")
                                        .confirm_detail("What it has written so far is thrown away."),
                                ),
                            window,
                            cx,
                        ))
                        .child(half(
                            "chosen, waiting, one action not possible, one busy",
                            TaskCard::new("wait", "Sync inventory", TaskState::Pending)
                                .code("T-413")
                                .selected(true)
                                .to(TaskEnd::new("juniper").icon(icons::BOX))
                                .action(TaskAction::new("Start", |_, _| {}).reason(Some("The export runs first".into())))
                                .action(TaskAction::new("Move up", |_, _| {}).busy(true)),
                            window,
                            cx,
                        )),
                    line()
                        .child(half("paused", task("held", "Check counts", TaskState::Paused), window, cx))
                        .child(half(
                            "done",
                            task("done", "Export juniper", TaskState::Done).elapsed(Duration::from_secs(3_847)),
                            window,
                            cx,
                        )),
                    line()
                        .child(half(
                            "failed",
                            task("failed", "Export larkspur", TaskState::Failed).ended_at(NOW - 200_000),
                            window,
                            cx,
                        ))
                        .child(half(
                            "a long title gives way first",
                            task(
                                "long",
                                "Compare the counts of every exported table with the day before",
                                TaskState::Executing,
                            ),
                            window,
                            cx,
                        )),
                ])
            })
        })
        .act("focus", |s| s.keys("tab"))
        .act("asks", |s| s.click("Cancel run")),
    ]
}
