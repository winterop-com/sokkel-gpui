use gpui::{AnyView, App, Context, Entity, Render, SharedString, Window, point, prelude::*, px};
use sokkel_gpui::periods::PeriodType;
use sokkel_gpui::{Day, Fielded, InputState, Moved, PeriodPicker, RepeatedGroup, TextField, col, row};

use crate::{Story, page};

struct Steps {
    steps: Vec<(usize, Entity<InputState>, Entity<InputState>)>,
    next: usize,
    drags: bool,
}

fn step(name: &str, command: &str, window: &mut Window, cx: &mut App) -> (Entity<InputState>, Entity<InputState>) {
    let text = |words: &str, window: &mut Window, cx: &mut App| {
        let words = words.to_owned();
        cx.new(|cx| InputState::new(window, cx).default_value(words))
    };
    (text(name, window, cx), text(command, window, cx))
}

impl Render for Steps {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let group = RepeatedGroup::new("steps", "Steps")
            .description("Run in this order, each when the one before it has gone well.")
            .required(true)
            .error(Some("Two steps have the same name."))
            .max(4)
            .on_add(cx.listener(|this, _, window, cx| {
                let (name, command) = step("", "", window, cx);
                this.steps.push((this.next, name, command));
                this.next += 1;
                cx.notify();
            }))
            .on_remove(cx.listener(|this, at: &usize, _, cx| {
                this.steps.remove(*at);
                cx.notify();
            }))
            .on_move(cx.listener(|this, step: &Moved, _, cx| {
                let moved = this.steps.remove(step.from);
                this.steps.insert(step.to, moved);
                cx.notify();
            }));
        let group = self.steps.iter().fold(group, |group, (key, name, command)| {
            group.row(
                *key,
                row()
                    .gap(px(12.0))
                    .child(TextField::new(name, "Name"))
                    .child(TextField::new(command, "Command").mono()),
            )
        });
        page().child(if self.drags { group.drags() } else { group })
    }
}

struct Periods {
    week: Option<SharedString>,
    quarter: Option<SharedString>,
}

impl Render for Periods {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let today = Day::parse("2026-11-16").expect("a day");
        page().child(
            row()
                .w_full()
                .items_start()
                .gap(px(24.0))
                .child(
                    PeriodPicker::new("week", "Week", PeriodType::Weekly)
                        .help("The newest is the week under way.")
                        .today(today)
                        .value(self.week.clone())
                        .on_change(cx.listener(|this, value: &Option<SharedString>, _, cx| {
                            this.week = value.clone();
                            cx.notify();
                        })),
                )
                .child(
                    col()
                        .w_full()
                        .gap(px(24.0))
                        .child(
                            PeriodPicker::new("quarter", "Quarter", PeriodType::Quarterly)
                                .required(true)
                                .today(today)
                                .value(self.quarter.clone())
                                .on_change(cx.listener(|this, value: &Option<SharedString>, _, cx| {
                                    this.quarter = value.clone();
                                    cx.notify();
                                })),
                        )
                        .child(
                            PeriodPicker::new("month", "Month", PeriodType::Monthly)
                                .today(today)
                                .value(SharedString::from("202401"))
                                .disabled(true),
                        ),
                ),
        )
    }
}

pub fn stories() -> Vec<Story> {
    fn steps(drags: bool, window: &mut Window, cx: &mut App) -> AnyView {
        let steps = [
            ("Export", "nightly-export --since yesterday"),
            ("Check", "sync-inventory --dry-run"),
            ("Export", "sync-inventory"),
        ];
        let steps: Vec<_> = steps
            .into_iter()
            .enumerate()
            .map(|(key, (name, command))| {
                let (name, command) = step(name, command, window, cx);
                (key, name, command)
            })
            .collect();
        let next = steps.len();
        cx.new(|_| Steps { steps, next, drags }).into()
    }
    vec![
        Story::new("Repeated group", "Steps", (640.0, 560.0), |window, cx| {
            steps(false, window, cx)
        })
        .act("moved", |s| s.click("Move down: Item 1"))
        .act("shut", |s| s.keys("tab tab tab"))
        .act("issue", |s| s.click("Two steps have the same name.")),
        Story::new("Repeated group", "Dragged", (640.0, 560.0), |window, cx| {
            steps(true, window, cx)
        })
        .act("by key", |s| s.keys("tab tab tab down"))
        .act("held", |s| s.keys("tab tab tab space down down"))
        .act("put back", |s| s.keys("tab tab tab space down down escape"))
        .act("carried", |s| {
            let grip = s.find("Move Item 1").center();
            s.drag_and_hold(grip, grip + point(px(6.0), px(150.0)));
        })
        .act("let go", |s| {
            let grip = s.find("Move Item 3").center();
            s.drag(grip, grip - point(px(-80.0), px(140.0)));
        })
        .act("given up", |s| {
            let grip = s.find("Move Item 1").center();
            s.drag_and_hold(grip, grip + point(px(6.0), px(150.0)));
            s.keys("escape");
        }),
        Story::new("Period picker", "Kinds", (640.0, 480.0), |_, cx| {
            cx.new(|_| Periods {
                week: Some("2026W45".into()),
                quarter: None,
            })
            .into()
        })
        .act("open", |s| s.click("Week"))
        .act("typed", |s| {
            s.click("Quarter");
            s.click("Other period");
            s.keys("tab");
            s.type_text("2026Q9");
        }),
    ]
}
