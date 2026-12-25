//! Steps, in a row, down a column and in a dialog.

use gpui::{Context, Entity, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, ChoiceList, ChoiceOption, DialogConfirm, InputState, ProgressBar, Step, StepIndicator, TextField,
    WizardDialog, col,
};

use crate::{Story, page, still};

fn steps() -> [Step; 4] {
    [
        Step::new("Source").description("Where the rows are read from."),
        Step::new("Columns").description("Which of them are kept, and what each holds."),
        Step::new("Schedule").description("When it runs."),
        Step::new("Review"),
    ]
}

fn indicator() -> Story {
    Story::new("Step indicator", "In a row and a column", (640.0, 420.0), |_, cx| {
        still(cx, |_, _| {
            page()
                .p_0()
                .w_full()
                .child(StepIndicator::new("row", steps(), 2).on_step(|_, _, _| {}))
                .child(StepIndicator::new("first", steps(), 0))
                .child(
                    div().w(px(260.0)).child(
                        StepIndicator::new("column", steps(), 1)
                            .vertical()
                            .on_step(|_, _, _| {}),
                    ),
                )
        })
    })
    .act("hover", |stage| stage.hover("Source"))
}

const SIZE: (f32, f32) = (760.0, 420.0);

struct Wizard {
    current: usize,
    name: Entity<InputState>,
}

impl Render for Wizard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let finish = cx.listener(|this, _, _, cx| {
            this.current = 3;
            cx.notify();
        });
        let ready = !self.name.read(cx).value().is_empty();
        let body = match self.current {
            0 => TextField::new(&self.name, "Name").into_any_element(),
            1 => ChoiceList::new(
                "schedule",
                "When it runs",
                [
                    ChoiceOption::new("night", "Every night"),
                    ChoiceOption::new("hour", "Every hour"),
                ],
            )
            .value(SharedString::from("night"))
            .into_any_element(),
            2 => div().child("nightly-export, every night at 02:00").into_any_element(),
            _ => ProgressBar::new("first-run", 0.4)
                .label("The first run")
                .into_any_element(),
        };
        let open = Button::new("open-job", "Open the job").into_any_element();
        let dialog = WizardDialog::new(
            "wizard",
            "New job",
            [Step::new("Name"), Step::new("Schedule"), Step::new("Review")],
            DialogConfirm::new("Create job", finish),
        )
        .description("It can all be changed later.")
        .current(self.current)
        .on_current_change(cx.listener(|this, step: &usize, _, cx| {
            this.current = *step;
            cx.notify();
        }))
        .reason((!ready).then(|| SharedString::from("Give it a name")))
        .after(Step::new("First run"), [open])
        .child(col().w_full().min_h(px(96.0)).child(body));
        page().child(dialog)
    }
}

fn shown(current: usize, name: &'static str, window: &mut Window, cx: &mut gpui::App) -> gpui::AnyView {
    let name = cx.new(|cx| InputState::new(window, cx).default_value(name));
    cx.new(|_| Wizard { current, name }).into()
}

pub fn stories() -> Vec<Story> {
    vec![
        indicator(),
        Story::new("Wizard dialog", "Not ready", SIZE, |window, cx| {
            shown(0, "", window, cx)
        })
        .light_only(),
        Story::new("Wizard dialog", "A middle step", SIZE, |window, cx| {
            shown(1, "nightly-export", window, cx)
        })
        .act("on", |stage| stage.click("Next")),
        Story::new("Wizard dialog", "After the finish", SIZE, |window, cx| {
            shown(3, "nightly-export", window, cx)
        })
        .light_only(),
        Story::new("Wizard dialog", "On a phone", (390.0, 520.0), |window, cx| {
            shown(1, "nightly-export", window, cx)
        })
        .phone()
        .light_only(),
    ]
}
