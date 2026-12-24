use gpui::{AnyView, App, SharedString, Window, prelude::*, px};
use sokkel_gpui::{Fielded, TagsField, col};

use super::{hold, put};
use crate::{Story, page};

const LABELS: [&str; 8] = [
    "larkspur",
    "nightly",
    "export",
    "inventory",
    "orders",
    "digest",
    "index",
    "urgent",
];

type Held = [Vec<SharedString>; 3];

fn tags(_: &mut Window, cx: &mut App) -> AnyView {
    let of = |tags: &[&'static str]| tags.iter().map(|tag| SharedString::from(*tag)).collect::<Vec<_>>();
    let held: Held = [
        of(&["harbor", "juniper", "nightly"]),
        Vec::new(),
        of(&[
            "sync-inventory",
            "nightly-export",
            "rebuild-search-index",
            "send-digest",
        ]),
    ];
    hold(cx, held, |held, _, cx| {
        page().child(
            col()
                .w_full()
                .gap(px(16.0))
                .child(
                    TagsField::new("labels", "Labels")
                        .value(held[0].clone())
                        .suggestions(LABELS)
                        .max(4)
                        .hint("Up to 4")
                        .on_change(put(cx, |held: &mut Held, tags| held[0] = tags)),
                )
                .child(
                    TagsField::new("notify", "Notify")
                        .value(held[1].clone())
                        .help("Press Enter or type a comma after each name.")
                        .placeholder("ada, grace")
                        .suggestions(["ada", "grace", "linus", "margaret"])
                        .normalize(|text| text.trim().to_lowercase())
                        .on_change(put(cx, |held: &mut Held, tags| held[1] = tags)),
                )
                .child(
                    TagsField::new("jobs", "Jobs")
                        .value(held[2].clone())
                        .on_change(put(cx, |held: &mut Held, tags| held[2] = tags)),
                )
                .child(TagsField::new("steps", "Steps").value(held[0].clone()).disabled(true)),
        )
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Tags field", "Tags", (440.0, 390.0), tags)
            .act("offered", |s| {
                s.click("Notify");
                s.type_text("a");
                s.keys("down down");
            })
            .act("added", |s| {
                s.click("Notify");
                s.type_text("Ada, GRACE,li");
                s.keys("down enter");
            })
            .act("refused", |s| {
                s.click("Labels");
                s.type_text("harbor");
                s.keys("enter");
            })
            .act("full", |s| {
                s.click("Labels");
                s.type_text("tide,wind,");
                s.click("Up to 4 tags");
            })
            .act("taken off", |s| {
                s.click("Jobs");
                s.keys("backspace");
                s.click("Remove sync-inventory");
            }),
    ]
}
