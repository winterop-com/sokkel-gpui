//! What a page shows while it waits: the bar at its top, content that loads again, and the shapes of what comes.

use std::time::Duration;

use gpui::{App, Context, Render, Window, div, prelude::*, px, relative};
use sokkel_gpui::{
    AppBar, Button, ButtonVariant, Cell, Chip, Column, ControlSize, Crumb, ListSkeleton, LoadingOverlay, PageProgress,
    Skeleton, Table, TextExt, TextRole, TopBar, Weight, col, icons, row, tokens,
};

use crate::{Story, page, still};

struct Run {
    job: &'static str,
    state: &'static str,
    took: &'static str,
}

const RUNS: [Run; 4] = [
    Run {
        job: "sync-inventory",
        state: "running",
        took: "1m 12s",
    },
    Run {
        job: "nightly-export",
        state: "failed",
        took: "4.2s",
    },
    Run {
        job: "rebuild-index",
        state: "succeeded",
        took: "6m 03s",
    },
    Run {
        job: "send-digest",
        state: "succeeded",
        took: "12.8s",
    },
];

fn runs() -> Table<Run> {
    let columns = vec![
        Column::new("job", "Job", |run: &Run| Cell::code(run.job)).share(px(140.0), 1.0),
        Column::drawn("state", "State", |run: &Run, _, cx| {
            Cell::element(Chip::status("state", run.state, cx))
        })
        .width(px(112.0)),
        Column::new("took", "Took", |run: &Run| Cell::text(run.took).muted())
            .width(px(72.0))
            .end(),
    ];
    Table::new("runs", "Runs", Vec::from(RUNS), |run: &Run| run.job.into(), columns).list()
}

fn page_load(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let bar = TopBar::new("bar")
        .mark(icons::WAVES.size(px(16.0)))
        .palette(false)
        .trail([Crumb::new("Tidevann"), Crumb::new("Runs")]);
    let progress = |id: &'static str| PageProgress::new(id, true).delay(Duration::ZERO);
    let edge = tokens(window, cx).color("border");
    page()
        .p_0()
        .child(AppBar::new(bar).child(progress("known").value(0.6)))
        .child(
            col()
                .w_full()
                .px(px(24.0))
                .gap(px(24.0))
                .child(runs().foot("4 of 248 today"))
                .child(
                    // a box with a page of its own, whose progress is not known
                    div()
                        .relative()
                        .w_full()
                        .h(px(64.0))
                        .border_1()
                        .border_color(edge)
                        .child(progress("sliding")),
                ),
        )
}

/// Content that a person loads again.
struct Again {
    loading: bool,
    delay: Duration,
}

impl Render for Again {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let refresh = cx.listener(|this: &mut Self, _, _, cx| {
            this.loading = true;
            cx.notify();
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                this.update(cx, |this, cx| {
                    this.loading = false;
                    cx.notify();
                })
                .ok();
            })
            .detach();
        });
        let note = "The bar shows only if the load takes longer than 300 ms.";
        page()
            .child(
                row()
                    .gap(px(12.0))
                    .child(
                        Button::new("refresh", "Refresh")
                            .variant(ButtonVariant::Outline)
                            .size(ControlSize::Sm)
                            .busy(self.loading)
                            .on_click(refresh),
                    )
                    .child(
                        div()
                            .text_role(&t, TextRole::Xs)
                            .text_color(t.color("muted-foreground"))
                            .child(note),
                    ),
            )
            .child(
                LoadingOverlay::new("again", self.loading)
                    .delay(self.delay)
                    .radius(t.radius("surface"))
                    .child(runs().foot("4 of 248 today")),
            )
    }
}

fn shapes(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let named = |words: &'static str, shape: Skeleton| {
        col().gap(px(8.0)).child(shape).child(
            div()
                .text_role(&t, TextRole::Xs)
                .text_color(t.color("muted-foreground"))
                .child(words),
        )
    };
    let head = |words: &'static str| div().child(words);
    let border = t.color("border");
    let line = move || row().w_full().gap(px(16.0)).px(px(12.0)).border_color(border);
    let table = col()
        .w_full()
        .border_1()
        .border_color(t.color("border-strong"))
        .rounded(t.radius("surface"))
        .bg(t.color("card"))
        .child(
            line()
                .py(px(10.0))
                .border_b_1()
                .text_role(&t, TextRole::Sm)
                .weight(&t, Weight::Medium)
                .child(head("Job").flex_1())
                .child(head("State").w(px(80.0)))
                .child(head("Started").w(px(128.0)))
                .child(head("Duration").w(px(64.0)).text_right()),
        )
        .children((0..5usize).map(|nth| {
            let bar = |name: &'static str| Skeleton::new((name, nth));
            line()
                .py(px(12.0))
                .when(nth < 4, |line| line.border_b_1())
                .child(div().flex_1().min_w_0().child(bar("job")))
                .child(bar("state").width(px(80.0)).radius(px(8.0)))
                .child(bar("started").width(px(128.0)))
                .child(bar("duration").width(px(64.0)))
        }));
    page()
        .p_0()
        .child(
            row()
                .gap(px(32.0))
                .items_end()
                .child(named("line", Skeleton::new("line").width(px(192.0))))
                .child(named(
                    "short line",
                    Skeleton::new("short").width(px(80.0)).height(px(12.0)),
                ))
                .child(named("circle", Skeleton::circle("circle", px(32.0))))
                .child(named(
                    "rectangle",
                    Skeleton::new("rectangle")
                        .width(px(160.0))
                        .height(px(80.0))
                        .radius(t.length("radius-lg")),
                )),
        )
        .child(
            div()
                .w_full()
                .child(Skeleton::new("share").width(relative(0.6)).height(px(12.0))),
        )
        .child(table)
}

fn lists(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    page()
        .p_0()
        .child(
            div()
                .w_full()
                .border_1()
                .border_color(t.color("border-strong"))
                .rounded(t.radius("surface"))
                .bg(t.color("card"))
                .child(ListSkeleton::new("rows", 6)),
        )
        .child(ListSkeleton::new("cards", 4).cards())
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Page progress", "Under the app bar", (720.0, 420.0), |_, cx| {
            still(cx, page_load)
        }),
        Story::new("Loading overlay", "Covered", (640.0, 330.0), |_, cx| {
            cx.new(|_| Again {
                loading: true,
                delay: Duration::ZERO,
            })
            .into()
        }),
        Story::new("Loading overlay", "Try it", (640.0, 330.0), |_, cx| {
            cx.new(|_| Again {
                loading: false,
                delay: Duration::from_millis(300),
            })
            .into()
        })
        .light_only(),
        Story::new("Skeleton", "Shapes", (720.0, 440.0), |_, cx| still(cx, shapes)),
        Story::new("List skeleton", "Rows and cards", (1024.0, 440.0), |_, cx| {
            still(cx, lists)
        }),
        Story::new("List skeleton", "Phone", (390.0, 540.0), |_, cx| still(cx, lists))
            .light_only()
            .phone(),
    ]
}
