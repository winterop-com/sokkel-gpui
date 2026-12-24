use gpui::{AnyView, App, ClickEvent, Context, Render, SharedString, Window, prelude::*};
use sokkel_gpui::{Button, ConfirmDialog, Dialog, DialogClose, DialogConfirm, InputState, SelectField, TextField};

use crate::{Story, page};

#[derive(Clone, Copy, PartialEq)]
enum Shows {
    Nothing,
    Leaving,
    Form,
    Question,
    Busy,
    Info,
}

struct Dialogs {
    shows: Shows,
    asks: bool,
    name: gpui::Entity<InputState>,
    project: SharedString,
}

fn dialogs(shows: Shows, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| Dialogs {
        shows,
        asks: false,
        name: cx.new(|cx| InputState::new(window, cx).default_value("nightly-export")),
        project: "harbor".into(),
    })
    .into()
}

impl Render for Dialogs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        fn shut(this: &mut Dialogs, _: &DialogClose, _: &mut Window, cx: &mut Context<Dialogs>) {
            this.shows = Shows::Nothing;
            cx.notify();
        }
        fn done(this: &mut Dialogs, _: &ClickEvent, _: &mut Window, cx: &mut Context<Dialogs>) {
            this.shows = Shows::Nothing;
            this.asks = false;
            cx.notify();
        }
        let page = page().child(Button::new("open", "Edit job").on_click(cx.listener(|this, _, _, cx| {
            this.shows = Shows::Form;
            cx.notify();
        })));
        match self.shows {
            Shows::Nothing => page,
            Shows::Form => {
                let asks = self.asks;
                page.child(
                    Dialog::new("edit", "Edit job")
                        .description("A change applies from the next run.")
                        .child(TextField::new(&self.name, "Job name"))
                        .child(
                            SelectField::new("project", "Project", ["harbor", "juniper", "larkspur"])
                                .value(self.project.clone())
                                .on_change(cx.listener(|this, value: &SharedString, _, cx| {
                                    this.project = value.clone();
                                    cx.notify();
                                })),
                        )
                        .note("Last run 2 hours ago")
                        .action(Button::new("delete", "Delete").destructive().on_click(cx.listener(
                            |this, _, _, cx| {
                                this.asks = true;
                                cx.notify();
                            },
                        )))
                        .confirm(DialogConfirm::new("Save", cx.listener(done)))
                        .on_close(cx.listener(shut))
                        .when(asks, |d| {
                            d.child(
                                ConfirmDialog::new(
                                    "sure",
                                    "Delete nightly-export?",
                                    DialogConfirm::new("Delete", cx.listener(done)).destructive(),
                                )
                                .detail("Its 214 runs are deleted with it."),
                            )
                        }),
                )
            }
            Shows::Question => page.child(
                ConfirmDialog::new(
                    "delete",
                    "Delete nightly-export?",
                    DialogConfirm::new("Delete", cx.listener(done)).destructive(),
                )
                .detail("Its 214 runs are deleted with it. This cannot be undone.")
                .on_close(cx.listener(shut)),
            ),
            Shows::Leaving => {
                page.child(ConfirmDialog::leaving("leave", cx.listener(done), cx).on_close(cx.listener(shut)))
            }
            Shows::Busy => page.child(
                ConfirmDialog::new(
                    "delete",
                    "Delete nightly-export?",
                    DialogConfirm::new("Delete", cx.listener(done))
                        .destructive()
                        .busy(true)
                        .busy_label("Deleting"),
                )
                .detail("Its 214 runs are deleted with it.")
                .on_close(cx.listener(shut)),
            ),
            Shows::Info => page.child(
                Dialog::new("log", "Run 214")
                    .description("nightly-export, December 3")
                    .children((1..=24).map(|i| gpui::div().child(format!("Step {i} wrote 1,204 rows"))))
                    .on_close(cx.listener(shut)),
            ),
        }
    }
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Dialog", "Form", (720.0, 460.0), |w, cx| dialogs(Shows::Form, w, cx))
            .act("select", |s| s.click("Project"))
            .act("nested", |s| s.click("Delete"))
            .act("closed", |s| s.click("Save")),
        Story::new("Dialog", "Question", (560.0, 320.0), |w, cx| {
            dialogs(Shows::Question, w, cx)
        })
        .act("tab", |s| s.keys("tab")),
        Story::new("Dialog", "Leaving", (560.0, 320.0), |w, cx| {
            dialogs(Shows::Leaving, w, cx)
        })
        .light_only(),
        Story::new("Dialog", "Busy", (560.0, 320.0), |w, cx| dialogs(Shows::Busy, w, cx))
            .light_only()
            .act("released", |s| s.advance(std::time::Duration::from_secs(6))),
        Story::new("Dialog", "Scrolls", (640.0, 400.0), |w, cx| dialogs(Shows::Info, w, cx)).light_only(),
        Story::new("Dialog", "Phone", (390.0, 640.0), |w, cx| dialogs(Shows::Form, w, cx))
            .phone()
            .light_only(),
    ]
}
