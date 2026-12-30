use std::time::Duration;

use gpui::{AnyView, App, Context, Render, Window, prelude::*, px};
use sokkel_gpui::{Button, Toast, ToastKind, ToastPlace, Toaster, row};

use crate::{Story, page};

fn saved() -> Toast {
    Toast::new("Operations made").kind(ToastKind::Success)
}

fn paused() -> Toast {
    Toast::new("Schedule paused")
        .description("nightly-export starts no runs until resumed.")
        .kind(ToastKind::Info)
        .action("Resume", |_, _, _| {})
}

fn slow() -> Toast {
    Toast::new("Service slow")
        .description("api answered in 4.8 s.")
        .kind(ToastKind::Warning)
}

fn failed() -> Toast {
    Toast::new("sync-inventory could not start")
        .description("harbor is read-only until 14:00, so nothing was written and the run stopped.")
        .kind(ToastKind::Error)
        .timeout(Duration::ZERO)
}

fn running() -> Toast {
    Toast::new("Running nightly-export")
        .description("Step 3 of 5, validate.")
        .kind(ToastKind::Loading)
        .timeout(Duration::ZERO)
}

#[derive(Default)]
struct Toasts {
    place: ToastPlace,
}

impl Render for Toasts {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let makes: [(&'static str, fn() -> Toast); 5] = [
            ("Saved", saved),
            ("Paused", paused),
            ("Slow", slow),
            ("Failed", failed),
            ("Running", running),
        ];
        page()
            .child(row().gap(px(8.0)).children(makes.map(|(name, make)| {
                Button::new(name, name).outline().on_click(move |_, window, cx| {
                    make().show(window, cx);
                })
            })))
            .child(Toaster::new().place(self.place))
    }
}

const SLIDE: Duration = Duration::from_millis(600);

fn view(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| Toasts::default()).into()
}

fn stacked(window: &mut Window, cx: &mut App) -> AnyView {
    for toast in [failed(), paused(), slow(), running()] {
        toast.show(window, cx);
    }
    view(window, cx)
}

fn above(place: ToastPlace, cx: &mut App) -> AnyView {
    cx.new(|_| Toasts { place }).into()
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("toast", "", (640.0, 240.0), view)
            .light_only()
            .act("one", |s| {
                s.click("Saved");
                s.advance(SLIDE);
            })
            .act("gone", |s| {
                s.activate();
                s.click("Saved");
                s.click("Running");
                s.advance(Duration::from_secs(8));
            }),
        Story::new("toast", "stack", (640.0, 440.0), stacked)
            .act("hover", |s| s.hover("Running nightly-export"))
            .act("f6", |s| s.keys("f6"))
            .act("escape", |s| {
                s.keys("f6 escape");
                s.advance(SLIDE);
            }),
        Story::new("toast", "top", (640.0, 440.0), |window, cx| {
            stacked(window, cx);
            above(ToastPlace::Top, cx)
        })
        .light_only()
        .act("hover", |s| s.hover("Running nightly-export")),
        Story::new("toast", "top corner", (640.0, 240.0), |window, cx| {
            paused().show(window, cx);
            above(ToastPlace::TopEnd, cx)
        })
        .light_only(),
        Story::new("toast", "phone", (390.0, 400.0), view)
            .phone()
            .light_only()
            .act("failed", |s| {
                s.click("Failed");
                s.advance(SLIDE);
            }),
    ]
}
