//! An action beside the other ways to do it, and the confirm of one that cannot be undone.

use gpui::{Context, Render, SharedString, Window, prelude::*};
use sokkel_gpui::{
    Button, ButtonVariant, Consequence, ConsequenceList, ControlSize, MenuItem, SplitButton, TypedConfirmDialog, icons,
};

use crate::{Story, page, shelf, still};

fn ways() -> [MenuItem; 3] {
    [
        MenuItem::action("Run with options", |_, _, _| {})
            .icon(icons::SETTINGS)
            .detail(SharedString::from("Another branch, other inputs"))
            .into(),
        MenuItem::action("Run from a step", |_, _, _| {})
            .icon(icons::ROTATE_CW)
            .detail(SharedString::from("What stands before it is kept"))
            .into(),
        MenuItem::action("Run without the cache", |_, _, _| {}).into(),
    ]
}

fn split() -> Story {
    Story::new("Split button", "Variants", (640.0, 420.0), |_, cx| {
        still(cx, |window, cx| {
            let run = |id: &'static str| SplitButton::new(id, "Run now", ways());
            let variants = [
                ("filled", ButtonVariant::Default),
                ("outline", ButtonVariant::Outline),
                ("secondary", ButtonVariant::Secondary),
                ("destructive", ButtonVariant::Destructive),
            ];
            let sizes = [
                ("xs", ControlSize::Xs),
                ("sm", ControlSize::Sm),
                ("md", ControlSize::Md),
                ("lg", ControlSize::Lg),
            ];
            let cadence = ["Every hour", "Every day", "Every week"]
                .map(|label| MenuItem::radio(label, label == "Every day", |_, _, _| {}).closes());
            page()
                .p_0()
                .child(shelf("variants", window, cx).children(variants.map(|(id, variant)| run(id).variant(variant))))
                .child(shelf("sizes", window, cx).children(sizes.map(|(id, size)| run(id).size(size))))
                .child(
                    shelf("shut", window, cx)
                        .child(run("off").disabled(true))
                        .child(run("why").reason(SharedString::from("No worker is free"))),
                )
                .child(
                    shelf("choices", window, cx).child(
                        SplitButton::new("cadence", "Every day", cadence)
                            .variant(ButtonVariant::Outline)
                            .icon(icons::CLOCK)
                            .more_label("Another cadence"),
                    ),
                )
        })
    })
    .act("open", |stage| {
        let at = stage.names().into_iter().filter(|(name, _)| name == "More ways");
        let first = at.map(|(_, at)| at).next().expect("a chevron");
        stage.press_at(first.center(), 1);
    })
    .act("choices", |stage| stage.click("Another cadence"))
}

struct Removes {
    open: bool,
}

impl Render for Removes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shut = cx.listener(|this: &mut Self, _: &(), _, cx| {
            this.open = false;
            cx.notify();
        });
        let shut = std::rc::Rc::new(shut);
        let done = shut.clone();
        let dialog = TypedConfirmDialog::new(
            "remove",
            "Remove the project harbor?",
            "harbor",
            "Remove project",
            move |window, cx| done(&(), window, cx),
        )
        .detail("This cannot be undone.")
        .on_close(move |_, window, cx| shut(&(), window, cx))
        .child(ConsequenceList::new([
            Consequence::new("Jobs").count(14).icon(icons::WORKFLOW),
            Consequence::new("Runs").count(812).detail("With their logs."),
        ]));
        page()
            .child(Button::new("open", "Remove project").destructive())
            .when(self.open, |page| page.child(dialog))
    }
}

pub fn stories() -> Vec<Story> {
    vec![
        split(),
        Story::new("Typed confirm", "Remove a project", (640.0, 420.0), |_, cx| {
            cx.new(|_| Removes { open: true }).into()
        })
        .act("typed", |stage| stage.type_text("harbor")),
    ]
}
