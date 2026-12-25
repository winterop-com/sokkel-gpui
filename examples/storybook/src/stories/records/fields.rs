//! Fields side by side, and the bar that closes a form.

use gpui::{App, Entity, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, Columns, Fielded, FormBar, InputState, PageHeader, Rail, RailEntry, RailGroup, SaveBar, Section, Shell,
    ShellPage, Stat, TextField, TopBar, col, icons,
};

use crate::{Story, page, still};

fn line(text: &'static str, window: &mut Window, cx: &mut App) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx).default_value(text))
}

fn columns() -> Story {
    Story::new("Columns", "Fields level", (720.0, 480.0), |window, cx| {
        let states = ["Harbor", "2026-11-18", "14", "", "3"].map(|text| line(text, window, cx));
        still(cx, move |_, _| {
            let field = |n: usize, label: &'static str| TextField::new(&states[n], label);
            let figures = |id: &'static str| {
                Columns::fitting(id, 4, px(120.0))
                    .gap(px(12.0))
                    .child(Stat::new("forms", "Forms", "6"))
                    .child(Stat::new("received", "Received", "24"))
                    .child(Stat::new("late", "Late", "3"))
                    .child(Stat::new("places", "Places", "41"))
            };
            col()
                .w_full()
                .gap(px(24.0))
                .child(
                    Columns::fitting("fields", 3, px(160.0))
                        .fields()
                        .gap(px(16.0))
                        .child(field(0, "Place"))
                        .child(
                            field(1, "Date of the count")
                                .description("The day the shelves were counted, not the day it is sent."),
                        )
                        .child(field(2, "Boxes").help("Whole boxes only."))
                        .child(field(3, "Opened boxes and what is left of the last delivery"))
                        .child(field(4, "Shelves")),
                )
                .child(figures("wide"))
                .child(div().w(px(300.0)).child(figures("narrow")))
        })
    })
}

fn rows_level() -> Story {
    Story::new(
        "Columns",
        "Labels and descriptions level",
        (560.0, 200.0),
        |window, cx| {
            let states = ["Harbor", "14", "3"].map(|text| line(text, window, cx));
            still(cx, move |_, _| {
                let field = |n: usize, label: &'static str| TextField::new(&states[n], label);
                Columns::new(3)
                    .from(px(0.0))
                    .fields()
                    .gap(px(16.0))
                    .child(field(0, "Place of the count this month and the next"))
                    .child(field(1, "Boxes").description("Whole ones only."))
                    .child(field(2, "Shelves").hint("optional").note("Set by the server"))
            })
        },
    )
    .light_only()
}

fn long(name: &'static str, size: (f32, f32)) -> Story {
    Story::new("Form bar", name, size, |window, cx| {
        let states = ["Harbor", "ada", "14", "3", "0", "2"].map(|text| line(text, window, cx));
        cx.new(|_| Filled { states }).into()
    })
}

struct Filled {
    states: [Entity<InputState>; 6],
}

impl Render for Filled {
    fn render(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let labels = ["Place", "Counted by", "Boxes", "Opened", "Broken", "Returned"];
        let fields = self.states.iter().zip(labels);
        let phone = sokkel_gpui::tokens(window, cx).phone;
        let entry = RailEntry::new("forms", "Forms")
            .icon(icons::CLIPBOARD_LIST)
            .active(true);
        let rail = Rail::new("rail", "Records", [RailGroup::new("records", [entry])]);
        Shell::new("shell").rail(rail).top(TopBar::new("top")).child(
            ShellPage::new()
                .child(PageHeader::new("header", "Monthly stock count"))
                .child(
                    Section::new("count", "The count").child(
                        col()
                            .gap(px(16.0))
                            .children(fields.map(|(state, label)| TextField::new(state, label))),
                    ),
                )
                .child(
                    FormBar::new()
                        .start(Button::new("clear", "Clear").ghost())
                        .note("Draft saved 4 minutes ago")
                        .when(!phone, |bar| bar.child(Button::new("print", "Print").outline()))
                        .child(Button::new("send", "Send")),
                ),
        )
    }
}

fn ends() -> Story {
    Story::new("Form bar", "In a panel and at an end", (420.0, 300.0), |_, cx| {
        still(cx, |_, _| {
            let verbs = |bar: FormBar| {
                bar.note("2 fields left")
                    .child(Button::new("cancel", "Cancel").ghost())
                    .child(Button::new("save", "Save"))
            };
            page()
                .p_0()
                .child(col().w_full().child(verbs(FormBar::new().at_end())))
                .child(col().w_full().child(verbs(FormBar::new().in_panel())))
                .child(col().w(px(220.0)).child(verbs(FormBar::new().in_panel())))
        })
    })
    .light_only()
}

fn unsaved() -> Story {
    Story::new("Save bar", "Unsaved changes", (420.0, 234.0), |_, cx| {
        still(cx, |_, _| {
            let bars = [
                SaveBar::new(1),
                SaveBar::new(12),
                SaveBar::new(3).busy(true),
                SaveBar::new(0),
            ];
            page().p_0().children(
                bars.into_iter()
                    .enumerate()
                    .map(|(at, bar)| col().id(at).w_full().child(bar.in_panel())),
            )
        })
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        columns(),
        rows_level(),
        long("Under a page", (900.0, 480.0)),
        long("Under a page on a phone", (390.0, 520.0)).phone().light_only(),
        ends(),
        unsaved(),
    ]
}
