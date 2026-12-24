//! Words set apart, the views of a list, and a name typed as soon as it is made.

use gpui::{Context, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{Button, Callout, CalloutTone, ControlSize, InlineEdit, Tabs, col, icons};

use crate::{Story, page, still};

struct Kinds {
    shown: SharedString,
}

impl Render for Kinds {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kinds = [
            ("all", "All 9"),
            ("vessels", "Vessels 2"),
            ("sites", "Sites 1"),
            ("organizations", "Organizations 4"),
            ("domains", "Domains 2"),
        ];
        let choose = |id: &'static str, cx: &mut Context<Self>| {
            Tabs::new(id, "Kind", kinds, self.shown.clone())
                .on_change(cx.listener(|this, kind: &SharedString, _, _| this.shown = kind.clone()))
        };
        page()
            .child(choose("wide", cx))
            .child(div().w(px(220.0)).child(choose("narrow", cx)))
    }
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Callout", "Tones", (560.0, 440.0), |_, cx| {
            still(cx, |_, _| {
                let help = Button::new("help", "How it is checked").ghost().size(ControlSize::Sm);
                col()
                    .size_full()
                    .p(px(24.0))
                    .gap(px(12.0))
                    .child(Callout::new("good", "The content hashes to the same SHA-256.").tone(CalloutTone::Good))
                    .child(
                        Callout::new("critical", "Ask for the capture again, and keep both.")
                            .title("The content no longer hashes to what it was captured with.")
                            .tone(CalloutTone::Critical)
                            .action(help),
                    )
                    .child(Callout::new("warning", "Two sources disagree.").tone(CalloutTone::Warning))
                    .child(Callout::new("info", "A collector runs every 30 seconds."))
                    .child(
                        Callout::new("neutral", "Every name in the report is fictional.")
                            .tone(CalloutTone::Neutral)
                            .icon(icons::SCALE),
                    )
            })
        }),
        Story::new("Tabs", "A row of kinds", (560.0, 160.0), |_, cx| {
            cx.new(|_| Kinds { shown: "sites".into() }).into()
        })
        .act("focus", |stage| {
            stage.activate();
            stage.keys("tab right");
        }),
        Story::new("Inline edit", "Made to be named", (360.0, 96.0), |_, cx| {
            still(cx, |_, _| {
                let name = InlineEdit::text("name", "Label of mark 3", "")
                    .placeholder("Name it")
                    .editing(true)
                    .on_save(|_, _, _| {});
                page().child(div().w(px(240.0)).child(name))
            })
        })
        .light_only(),
    ]
}
