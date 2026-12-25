//! Links among words, bars beside figures and tags in the room they get.

use gpui::{div, prelude::*, px};
use sokkel_gpui::{
    Badge, Banner, BannerTone, Cell, Column, DescriptionList, Fact, LinkedText, Table, TagChips, TermWidth, TextLink,
    TextLinkVariant,
};

use crate::{Story, page, shelf, still};

fn links() -> Story {
    Story::new("Text link", "Kinds", (560.0, 220.0), |_, cx| {
        still(cx, |window, cx| {
            page()
                .p_0()
                .child(
                    shelf("On its own", window, cx)
                        .child(TextLink::new("default", "Monthly stock count").on_click(|_, _, _| {}))
                        .child(TextLink::new("code", "stock-count").code().on_click(|_, _, _| {}))
                        .child(TextLink::new("out", "The form's guide").external("https://records.example.org/guide")),
                )
                .child(
                    shelf("Aside", window, cx).child(
                        TextLink::new("aside", "Show all 24 responses")
                            .variant(TextLinkVariant::Aside)
                            .on_click(|_, _, _| {}),
                    ),
                )
                .child(
                    shelf("Quiet", window, cx).child(
                        TextLink::new("quiet", "Harbor district")
                            .variant(TextLinkVariant::Quiet)
                            .on_click(|_, _, _| {}),
                    ),
                )
                .child(
                    div().w(px(360.0)).child(
                        LinkedText::new("sentence")
                            .text("The form was sent back by ")
                            .link("grace", |_, _, _| {})
                            .text(", who asks for the count of ")
                            .link_as(
                                TextLinkVariant::Inline,
                                "the cold store and its spare parts",
                                |_, _, _| {},
                            )
                            .text(" again, as ")
                            .external(
                                TextLinkVariant::Inline,
                                "the guide to monthly counts",
                                "https://records.example.org/guide",
                            )
                            .text(" says. ")
                            .muted("Two days left."),
                    ),
                )
        })
    })
    .act("hover", |s| s.hover("grace"))
    .act("focus", |s| {
        s.activate();
        s.keys("tab tab tab tab tab tab");
    })
}

const TAGS: [&str; 6] = ["harbor", "cold-chain", "monthly", "stock", "larkspur", "archived"];

/// Parts and figures in rows as tall as their words.
fn cells() -> Story {
    Story::new("Tag chips", "In tall rows", (720.0, 320.0), |_, cx| {
        still(cx, |_, _| {
            type Kind = (&'static str, &'static str, usize, &'static [&'static str]);
            let kinds: Vec<Kind> = vec![
                (
                    "forms",
                    "The forms the server serves, each with its sections and the questions they ask.",
                    7,
                    &["kind", "count"],
                ),
                ("responses", "Every record filed.", 1204, &TAGS),
            ];
            let columns = [
                Column::new("kind", "Kind", |kind: &Kind| kind.1).share(px(160.0), 1.0),
                Column::new("held", "Held", |kind: &Kind| kind.2.to_string())
                    .width(px(72.0))
                    .end(),
                Column::drawn("state", "State", |kind: &Kind, _, _| {
                    Cell::element(Badge::new("state", if kind.2 > 9 { "growing" } else { "still" }))
                })
                .width(px(120.0)),
                Column::drawn("tags", "Parameters", |kind: &Kind, _, _| {
                    Cell::element(TagChips::new("tags", kind.3.iter().copied()).outline())
                })
                .width(px(224.0)),
            ];
            Table::new("kinds", "Kinds of record", kinds, |kind| kind.0.into(), columns)
                .list()
                .auto_rows()
                .detail(|_, _, _| {
                    DescriptionList::new([
                        Fact::new("identifier", "Matched exactly").code_term(),
                        Fact::new("count", "How many to answer with at most").code_term(),
                    ])
                    .term_width(TermWidth::Auto)
                })
                .default_open(["forms"])
        })
    })
}

fn linked_banner() -> Story {
    Story::new("Text link", "In a banner", (560.0, 90.0), |_, cx| {
        still(cx, |_, _| {
            let words = LinkedText::new("twins")
                .text("Another household carries the same identifier: ")
                .link("household-7", |_, _, _| {})
                .text(". Remove the one registered by mistake.");
            Banner::element("twins", "Another household carries the same identifier.", words).tone(BannerTone::Critical)
        })
    })
}

pub fn stories() -> Vec<Story> {
    vec![links(), cells(), linked_banner()]
}
