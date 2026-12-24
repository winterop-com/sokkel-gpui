use gpui::{AnyView, App, Context, Entity, Render, Window, prelude::*, px};
use sokkel_gpui::{Fielded, InputState, Issue, TextField, TextareaState, col, row};

use crate::{Story, page};

struct Fields {
    name: Entity<InputState>,
    empty: Entity<InputState>,
    key: Entity<InputState>,
    refused: Entity<InputState>,
    warned: Entity<InputState>,
    shut: Entity<InputState>,
    busy: Entity<InputState>,
    notes: Entity<TextareaState>,
}

fn fields(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let mut line = |value: &str| {
            let value = value.to_owned();
            cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(value)
                    .placeholder("nightly-export")
            })
        };
        let (name, empty, key) = (line("nightly-export"), line(""), line("s3://tidevann/harbor"));
        let (refused, warned) = (line("nightly export"), line("03:00"));
        let (shut, busy) = (line("harbor"), line("sync-inventory"));
        let notes = cx.new(|cx| TextareaState::new(window, cx).default_value("Runs after the inventory sync."));
        Fields {
            name,
            empty,
            key,
            refused,
            warned,
            shut,
            busy,
            notes,
        }
    })
    .into()
}

impl Render for Fields {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let left = col()
            .flex_1()
            .gap(px(16.0))
            .child(
                TextField::new(&self.name, "Job name")
                    .required(true)
                    .help("Lowercase, with dashes."),
            )
            .child(
                TextField::new(&self.empty, "Queue")
                    .hint("optional")
                    .fallback("default"),
            )
            .child(TextField::new(&self.key, "Target").key_hint("export.target").mono())
            .child(TextField::area(&self.notes, "Notes").rows(3));
        let right = col()
            .flex_1()
            .gap(px(16.0))
            .child(TextField::new(&self.refused, "Refused").error(Some("A job name has no spaces")))
            .child(
                TextField::new(&self.warned, "Starts at").issues([Issue::warning("Two jobs start at 03:00")
                    .detail("sync-inventory starts then too.")
                    .action("Move to 03:30", |_, _, _| {})]),
            )
            .child(TextField::new(&self.shut, "Project").reason(Some("Only an owner moves a job".into())))
            .child(TextField::new(&self.busy, "Renaming").busy(true));
        page().child(row().w_full().items_start().gap(px(24.0)).child(left).child(right))
    }
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Text field", "States", (640.0, 420.0), fields)
            .act("focus", |s| s.click("Job name"))
            .act("issue", |s| s.click("Two jobs start at 03:00"))
            .act("typed", |s| {
                s.click("Queue");
                s.type_text("night shift");
            }),
    ]
}
