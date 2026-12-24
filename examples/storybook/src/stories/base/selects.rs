use gpui::{AnyView, App, Context, Render, SharedString, Window, prelude::*, px};
use sokkel_gpui::{ControlSize, Fielded, Issue, Select, SelectField, SelectOption, col, icons, row};

use crate::{Story, page};

struct Selects {
    open: &'static str,
    value: SharedString,
}

fn selects(open: &'static str, cx: &mut App) -> AnyView {
    cx.new(|_| Selects {
        open,
        value: "daily".into(),
    })
    .into()
}

fn schedules() -> Vec<SelectOption> {
    vec![
        SelectOption::new("hourly", "Hourly")
            .detail("24 runs a day")
            .group("Often"),
        SelectOption::new("daily", "Daily").detail("03:00").group("Often"),
        SelectOption::new("weekly", "Weekly").detail("Monday").group("Seldom"),
        SelectOption::new("monthly", "Monthly").disabled(true).group("Seldom"),
    ]
}

impl Render for Selects {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let change = cx.listener(|this, value: &SharedString, _, cx| {
            this.value = value.clone();
            cx.notify();
        });
        let themes = ["tidevann", "amber", "contrast"]
            .map(|name| SelectOption::new(name, name).theme(name))
            .into_iter()
            .chain([SelectOption::new("system", "As the system").no_theme()]);
        page().child(
            row()
                .w_full()
                .items_start()
                .gap(px(24.0))
                .child(
                    col()
                        .flex_1()
                        .gap(px(16.0))
                        .child(
                            SelectField::new("schedule", "Schedule", schedules())
                                .value(self.value.clone())
                                .chosen_detail()
                                .help("When the job starts by itself.")
                                .default_open(self.open == "field")
                                .on_change(change),
                        )
                        .child(
                            SelectField::new("none", "Project", ["harbor", "juniper"]).placeholder("Choose a project"),
                        )
                        .child(
                            SelectField::new("bad", "Queue", ["default", "bulk"])
                                .value(SharedString::from("bulk"))
                                .issues([Issue::warning("The bulk queue is paused")]),
                        ),
                )
                .child(
                    col()
                        .flex_1()
                        .gap(px(16.0))
                        .child(
                            SelectField::new("theme", "Theme", themes)
                                .value(SharedString::from("amber"))
                                .default_open(self.open == "theme"),
                        )
                        .child(
                            SelectField::new("shut", "Owner", ["ada", "grace"])
                                .value(SharedString::from("ada"))
                                .reason(Some("Only an admin changes the owner".into())),
                        )
                        .child(
                            row()
                                .gap(px(12.0))
                                .child(
                                    Select::new(
                                        "range",
                                        "Range",
                                        [
                                            SelectOption::new("day", "Last day").icon(icons::CALENDAR),
                                            SelectOption::new("week", "Last week").icon(icons::CALENDAR),
                                        ],
                                    )
                                    .value(SharedString::from("day"))
                                    .quiet(),
                                )
                                .child(
                                    Select::new("size", "Size", ["Small", "Large"])
                                        .value(SharedString::from("Small"))
                                        .size(ControlSize::Sm),
                                ),
                        ),
                ),
        )
    }
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Select", "States", (640.0, 320.0), |_, cx| selects("", cx))
            .act("focus", |s| s.keys("tab"))
            .act("typed", |s| s.keys("tab w"))
            .act("open_by_key", |s| s.keys("tab down down"))
            .act("pressed", |s| s.click("Schedule"))
            .act("picked", |s| {
                s.click("Schedule");
                s.click("Hourly");
            }),
        Story::new("Select", "List", (640.0, 320.0), |_, cx| selects("field", cx)).act("hover", |s| s.hover("Weekly")),
        Story::new("Select", "Themes", (640.0, 320.0), |_, cx| selects("theme", cx)),
    ]
}
