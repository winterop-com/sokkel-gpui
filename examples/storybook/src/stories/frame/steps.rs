//! The sections of an accordion and the pages of a list.

use gpui::{App, Context, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{Accordion, AccordionItem, Button, Pagination, TextExt, TextRole, Weight, col, row, tokens};

use crate::{Story, page, still};

fn caption(words: &'static str, window: &Window, cx: &App) -> gpui::Div {
    let t = tokens(window, cx);
    div()
        .text_role(&t, TextRole::Xs)
        .text_color(t.color("muted-foreground"))
        .child(words)
}

fn steps() -> [AccordionItem; 3] {
    [
        AccordionItem::new("fetch", "fetch").child("Reads the orders placed since the last run."),
        AccordionItem::new("validate", "validate").child("Stops the run when an order has no customer."),
        AccordionItem::new("upload", "upload").child("Writes orders-2026-10.csv to the harbor archive."),
    ]
}

fn accordions(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let block = |words, accordion: Accordion| {
        col()
            .w(px(512.0))
            .max_w_full()
            .gap(px(8.0))
            .child(caption(words, window, cx))
            .child(accordion)
    };
    let settings = [
        AccordionItem::new("settings", "Settings").child("The settings of the job."),
        AccordionItem::new("output", "Output (no run yet)")
            .disabled(true)
            .child("The last output of the job."),
    ];
    page()
        .p_0()
        .child(block(
            "one section at a time",
            Accordion::new("single", steps()).default_open(["fetch"]),
        ))
        .child(block(
            "two sections open",
            Accordion::new("multiple", steps())
                .multiple()
                .default_open(["fetch", "upload"]),
        ))
        .child(block(
            "all closed, one section disabled",
            Accordion::new("states", settings),
        ))
}

/// The steps of a run. The app draws the headers and controls which step is open.
struct RunSteps {
    open: Vec<SharedString>,
}

impl Render for RunSteps {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let face = |code: &'static str, detail: &'static str, ink: &str| {
            row()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .code_role(&t, TextRole::Sm)
                        .font_family(t.mono(t.weight(Weight::Medium)))
                        .child(code),
                )
                .child(
                    div()
                        .text_role(&t, TextRole::Xs)
                        .tabular()
                        .text_color(t.color(ink))
                        .child(detail),
                )
        };
        let quiet = |words: &'static str| div().text_color(t.color("muted-foreground")).child(words);
        let items = [
            AccordionItem::new("fetch", "fetch, 0.8 seconds")
                .face(face("fetch", "0.8s", "muted-foreground"))
                .child(quiet("Read 312 orders at 2026-11-04 14:02.")),
            AccordionItem::new("validate", "validate, failed")
                .face(face("validate", "failed, 0.3s", "status-failed-ink"))
                .child(quiet("Order 41 has no customer. The run stopped here.")),
            AccordionItem::new("upload", "upload, skipped")
                .face(face("upload", "skipped", "muted-foreground"))
                .disabled(true)
                .child("Not reached."),
        ];
        let change = cx.listener(|this: &mut Self, open: &Vec<SharedString>, _, cx| {
            this.open.clone_from(open);
            cx.notify();
        });
        page().child(
            col()
                .w_full()
                .gap(px(8.0))
                .child(
                    div()
                        .text_role(&t, TextRole::Sm)
                        .weight(&t, Weight::Medium)
                        .child("Run 01a1a5c2 of nightly-export"),
                )
                .child(Accordion::new("steps", items).open(self.open.clone()).on_change(change)),
        )
    }
}

fn paginations(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let block = |words, pagination: Pagination| {
        col()
            .w_full()
            .gap(px(8.0))
            .child(caption(words, window, cx))
            .child(pagination)
    };
    page()
        .p_0()
        .child(block("the second of 12 pages", Pagination::new("second", 1, 12)))
        .child(block("in the middle", Pagination::new("middle", 5, 12)))
        .child(block("the first of 2 pages", Pagination::new("first", 0, 2)))
        .child(block("one page", Pagination::new("one", 0, 1)))
        .child(block(
            "only the steps, with their own words",
            Pagination::new("own", 1, 3)
                .no_numbers()
                .previous("Newer")
                .next("Older"),
        ))
        .child(block(
            "disabled while a page loads",
            Pagination::new("off", 5, 12).disabled(true),
        ))
}

/// The runs of a job, 25 on a page.
struct History {
    page: usize,
}

const RUNS: usize = 288;

impl Render for History {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let change = cx.listener(|this: &mut Self, page: &usize, _, cx| {
            this.page = *page;
            cx.notify();
        });
        let from = self.page * 25;
        let words = format!("Runs {} to {} of {RUNS}", from + 1, (from + 25).min(RUNS));
        let pagination = Pagination::new("pages", self.page, RUNS.div_ceil(25)).on_change(change);
        page()
            .child(
                row()
                    .w_full()
                    .flex_wrap()
                    .justify_between()
                    .gap(px(12.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .border_1()
                    .border_color(t.color("border-strong"))
                    .rounded(t.radius("surface"))
                    .bg(t.color("card"))
                    .child(
                        div()
                            .text_role(&t, TextRole::Sm)
                            .tabular()
                            .text_color(t.color("muted-foreground"))
                            .child(words),
                    )
                    .child(match t.phone {
                        true => pagination,
                        false => pagination.inline(),
                    }),
            )
            .child(Button::new("export", "Export").outline())
    }
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Accordion", "Variants", (560.0, 620.0), |_, cx| still(cx, accordions))
            .act("focus", |stage| stage.keys("tab"))
            .act("hover", |stage| stage.hover("validate")),
        Story::new("Accordion", "Steps of a run", (560.0, 240.0), |_, cx| {
            cx.new(|_| RunSteps {
                open: vec!["validate".into()],
            })
            .into()
        })
        .act("another", |stage| stage.click("fetch, 0.8 seconds")),
        Story::new("Accordion", "Phone", (390.0, 660.0), |_, cx| still(cx, accordions))
            .light_only()
            .phone(),
        Story::new("Pagination", "Variants", (640.0, 560.0), |_, cx| still(cx, paginations))
            .act("focus", |stage| stage.keys("tab tab"))
            .act("hover", |stage| stage.hover("12")),
        Story::new("Pagination", "Runs", (640.0, 150.0), |_, cx| {
            cx.new(|_| History { page: 2 }).into()
        })
        .light_only()
        .act("last", |stage| {
            stage.click("12");
        }),
        Story::new("Pagination", "Phone", (390.0, 640.0), |_, cx| still(cx, paginations))
            .light_only()
            .phone(),
        Story::new("Pagination", "Runs on a phone", (390.0, 200.0), |_, cx| {
            cx.new(|_| History { page: 5 }).into()
        })
        .light_only()
        .phone(),
    ]
}
