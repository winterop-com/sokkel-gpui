use gpui::{AnyView, App, Context, Render, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, ControlSize, IconButton, Issue, IssueCount, IssueEntry, Section, SectionTone, TextExt, TextRole,
    Unfoldable, col, icons, row, tokens,
};

use crate::{Story, page, shelf, still};

fn lines(words: &'static [&'static str]) -> impl Iterator<Item = gpui::Div> {
    words.iter().map(|line| div().child(*line))
}

fn sections(_: &mut Window, cx: &mut App) -> AnyView {
    still(cx, |_, _| {
        col()
            .w_full()
            .gap(px(16.0))
            .child(
                row()
                    .items_start()
                    .gap(px(16.0))
                    .child(
                        div().flex_1().min_w_0().child(
                            Section::new("runs", "Runs")
                                .meta("214")
                                .action(Button::new("all", "Show all").size(ControlSize::Sm).ghost())
                                .action(IconButton::new("again", icons::REFRESH_CW, "Refresh"))
                                .children(lines(&["nightly-export, 2 hours ago", "sync-inventory, 3 hours ago"])),
                        ),
                    )
                    .child(
                        div().flex_1().min_w_0().child(
                            Section::new("failed", "nightly-export")
                                .meta("failed 03:12")
                                .tone(SectionTone::Critical)
                                .action(Button::new("retry", "Retry").size(ControlSize::Sm).outline())
                                .child("The target larkspur did not answer in 30 seconds."),
                        ),
                    ),
            )
            .child(
                row()
                    .items_start()
                    .gap(px(16.0))
                    .child(
                        div().flex_1().min_w_0().child(
                            Section::new("steps", "Steps")
                                .description("What the job does, in order. Each step waits for the one before it.")
                                .tone(SectionTone::Graph)
                                .child(div().h(px(72.0))),
                        ),
                    )
                    .child(
                        col().flex_1().min_w_0().h(px(136.0)).child(
                            Section::new("log", "Log")
                                .meta("40 lines")
                                .fill()
                                .children((1..=40).map(|i| div().child(format!("Step {i} wrote 1,204 rows")))),
                        ),
                    ),
            )
            .child(
                Section::new("owners", "Owners")
                    .flat()
                    .meta("4")
                    .action(Button::new("add", "Add owner").size(ControlSize::Sm).outline())
                    .children(lines(&["ada, grace, linus, margaret"])),
            )
    })
}

fn narrow(_: &mut Window, cx: &mut App) -> AnyView {
    still(cx, |_, _| {
        col()
            .w_full()
            .gap(px(16.0))
            .child(
                Section::new("long", "nightly-export-to-larkspur-and-harbor")
                    .meta("failed 3 times since Monday")
                    .action(Button::new("retry", "Retry now").size(ControlSize::Sm).outline())
                    .action(Button::new("log", "Open the log").size(ControlSize::Sm).ghost())
                    .child("The target did not answer."),
            )
            .child(
                Section::new("flat", "Retention")
                    .flat()
                    .description("How long the runs and their logs are kept before they are deleted.")
                    .tone(SectionTone::Critical)
                    .child("90 days"),
            )
    })
}

fn unfoldables(_: &mut Window, cx: &mut App) -> AnyView {
    still(cx, |window, cx| {
        let count = |n: &'static str| div().child(n);
        let t = tokens(window, cx);
        col()
            .w(px(360.0))
            .gap(px(12.0))
            .child(
                Unfoldable::new("schedule", "Schedule")
                    .summary("Every weekday at 03:00, Europe/Oslo, twelve times in all")
                    .aside(count("3"))
                    .child("Every weekday at 03:00"),
            )
            .child(
                Unfoldable::new("targets", "Targets")
                    .default_open(true)
                    .summary("harbor and juniper")
                    .aside(count("2"))
                    .child("harbor")
                    .child("juniper"),
            )
            .child(
                Unfoldable::new("retries", "Retries")
                    .summary("Three times, ten minutes apart, and then the owner of the job hears of it by mail")
                    .wrap_summary()
                    .child("3"),
            )
            .child(
                Unfoldable::new("filter", "Matches the filter")
                    .forced(true)
                    .child("sync-inventory"),
            )
            .child(Unfoldable::new("static", "Nothing to unfold").aside(count("0")))
            .child(
                div()
                    .text_role(&t, TextRole::Sm)
                    .child("The text around them starts here"),
            )
    })
}

struct Counts {
    went: &'static str,
}

impl Render for Counts {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entry = |label: &'static str, issue: Issue| {
            let view = cx.weak_entity();
            IssueEntry::new(label, issue, move |_, cx| {
                view.update(cx, |this, cx| {
                    this.went = label;
                    cx.notify();
                })
                .ok();
            })
        };
        let list = [
            entry("Job name", Issue::critical("A job name has no spaces")),
            entry(
                "Target",
                Issue::critical("larkspur has not answered since Monday, so a run there would fail at once"),
            ),
            entry("Starts at", Issue::warning("Two jobs start at 03:00")),
        ];
        page().justify_end().child(format!("Went to {}", self.went)).child(
            shelf("Counts", window, cx)
                .child(IssueCount::of("both", list))
                .child(IssueCount::of(
                    "warned",
                    [entry("Queue", Issue::warning("The bulk queue is paused"))],
                ))
                .child(IssueCount::new("status", 4, 0))
                .child(IssueCount::new("none", 0, 0)),
        )
    }
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Section", "Boxes", (900.0, 480.0), sections),
        Story::new("Section", "Narrow", (320.0, 300.0), narrow).light_only(),
        Story::new("Unfoldable", "Rows", (420.0, 420.0), unfoldables)
            .act("hover", |s| s.hover("Schedule"))
            .act("focus", |s| s.keys("tab"))
            .act("opened", |s| s.keys("tab enter")),
        Story::new("Issue count", "List", (480.0, 320.0), |_, cx| {
            cx.new(|_| Counts { went: "nothing yet" }).into()
        })
        .act("opened", |s| s.click("2 errors, 1 warning"))
        .act("by key", |s| s.keys("tab enter tab"))
        .act("went", |s| s.keys("tab enter tab enter")),
    ]
}
