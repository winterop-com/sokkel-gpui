//! Steps, in a row, down a column, in a dialog and on a page.

use gpui::{Context, Entity, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, ChoiceList, ChoiceOption, ControlSize, Crumb, DialogConfirm, InputState, ProgressBar, Rail, Shell, Step,
    StepIndicator, TextExt, TextField, TextRole, TopBar, WizardDialog, WizardView, WizardWidth, col, tokens,
};

use crate::stories::frame::{account, places};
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

/// A new job made on a page of the app.
struct Paged {
    current: usize,
    busy: bool,
    name: Entity<InputState>,
    dress: fn(WizardView) -> WizardView,
}

impl Render for Paged {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let ready = !self.name.read(cx).value().is_empty();
        let body = match self.current {
            0 => TextField::new(&self.name, "Name").into_any_element(),
            1 => ChoiceList::new(
                "source",
                "Where the rows come from",
                [
                    ChoiceOption::new("http", "An address"),
                    ChoiceOption::new("file", "A file in storage"),
                    ChoiceOption::new("sql", "A database"),
                ],
            )
            .value(SharedString::from("http"))
            .into_any_element(),
            4 => ProgressBar::new("first-run", 0.34)
                .label("sync-inventory")
                .into_any_element(),
            // a map or a canvas
            _ => div()
                .flex_1()
                .min_h(px(120.0))
                .rounded(t.radius("surface"))
                .bg(t.color("muted"))
                .p(px(16.0))
                .text_role(&t, TextRole::Help)
                .child("sync-inventory, every four hours")
                .into_any_element(),
        };
        let small = |id: &'static str, label: &'static str| Button::new(id, label).size(ControlSize::Sm);
        let actions = [small("new", "New job").outline(), small("open", "Open the job")];
        let finish = cx.listener(|this, _, _, cx| {
            this.current = 4;
            cx.notify();
        });
        let steps = [
            Step::new("Basics").description("The name of the job"),
            Step::new("Source").description("Where the rows come from"),
            Step::new("Schedule").description("When it runs"),
            Step::new("Review").description("Each choice"),
        ];
        let finish = DialogConfirm::new("Create job", finish)
            .busy_label("Creating")
            .busy(self.busy);
        let wizard = WizardView::new("wizard", "New job in Harbor", steps, finish)
            .description("A job runs its steps on a schedule and keeps every run.")
            .current(self.current)
            .on_current_change(cx.listener(|this, step: &usize, _, cx| {
                this.current = *step;
                cx.notify();
            }))
            .reason((!ready).then(|| SharedString::from("Give the job a name")))
            .after(
                Step::new("First run").description("The job runs one time now"),
                actions.map(IntoElement::into_any_element),
            )
            .on_cancel(|_, _, _| {})
            .child(body);
        let wizard = if self.current < 4 {
            wizard.note("Draft saved")
        } else {
            wizard
        };
        let rail = Rail::new("rail", "Tidevann", places("jobs", |_, _| {}))
            .mark("T")
            .foot(account);
        let trail = [Crumb::new("Jobs").on_click(|_, _, _| {}), Crumb::new("New job")];
        Shell::new("shell")
            .rail(rail)
            .top(TopBar::new("top").trail(trail))
            .child((self.dress)(wizard))
    }
}

const PAGE: (f32, f32) = (1180.0, 600.0);

fn paged(
    current: usize,
    name: &'static str,
    dress: fn(WizardView) -> WizardView,
    window: &mut Window,
    cx: &mut gpui::App,
) -> gpui::AnyView {
    let name = cx.new(|cx| InputState::new(window, cx).default_value(name));
    cx.new(|_| Paged {
        current,
        busy: false,
        name,
        dress,
    })
    .into()
}

fn finishing(window: &mut Window, cx: &mut gpui::App) -> gpui::AnyView {
    let name = cx.new(|cx| InputState::new(window, cx).default_value("sync-inventory"));
    cx.new(|_| Paged {
        current: 3,
        busy: true,
        name,
        dress: |wizard| wizard,
    })
    .into()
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
        Story::new("Wizard view", "A middle step", PAGE, |window, cx| {
            paged(1, "sync-inventory", |wizard| wizard, window, cx)
        })
        .act("back", |stage| stage.click("Basics")),
        Story::new("Wizard view", "Not ready", PAGE, |window, cx| {
            paged(0, "", |wizard| wizard, window, cx)
        })
        .light_only(),
        Story::new("Wizard view", "Steps on top", PAGE, |window, cx| {
            paged(1, "sync-inventory", WizardView::steps_on_top, window, cx)
        }),
        Story::new("Wizard view", "Full width", PAGE, |window, cx| {
            paged(
                2,
                "sync-inventory",
                |wizard| wizard.width(WizardWidth::Full),
                window,
                cx,
            )
        })
        .light_only(),
        Story::new("Wizard view", "Busy", PAGE, finishing).light_only(),
        Story::new("Wizard view", "After the finish", PAGE, |window, cx| {
            paged(4, "sync-inventory", |wizard| wizard, window, cx)
        })
        .light_only(),
        Story::new("Wizard view", "On a phone", (390.0, 600.0), |window, cx| {
            paged(1, "sync-inventory", |wizard| wizard, window, cx)
        })
        .phone(),
    ]
}
