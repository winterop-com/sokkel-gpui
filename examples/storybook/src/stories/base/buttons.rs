use gpui::{prelude::*, px};
use sokkel_gpui::{Button, ButtonVariant, ControlSize, IconButton, col, icons};

use crate::{Story, shelf, still};

const VARIANTS: [(&str, ButtonVariant); 6] = [
    ("Default", ButtonVariant::Default),
    ("Outline", ButtonVariant::Outline),
    ("Secondary", ButtonVariant::Secondary),
    ("Ghost", ButtonVariant::Ghost),
    ("Destructive", ButtonVariant::Destructive),
    ("Link", ButtonVariant::Link),
];

const SIZES: [(&str, ControlSize); 4] = [
    ("xs", ControlSize::Xs),
    ("sm", ControlSize::Sm),
    ("md", ControlSize::Md),
    ("lg", ControlSize::Lg),
];

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Button", "Phone", (390.0, 240.0), |_, cx| {
            still(cx, |_, _| {
                col()
                    .gap(px(16.0))
                    .items_start()
                    .child(Button::new("save", "Save").icon(icons::CHECK))
                    .child(Button::new("xs", "Add a job").size(ControlSize::Xs).outline())
                    .child(IconButton::new("more", icons::ELLIPSIS, "More"))
            })
        })
        .light_only()
        .phone(),
        Story::new("Button", "Variants", (760.0, 240.0), |_, cx| {
            still(cx, |window, cx| {
                col()
                    .gap(px(16.0))
                    .child(shelf("Rest", window, cx).children(VARIANTS.map(|(name, v)| {
                        Button::new(("rest", v as usize), name)
                            .variant(v)
                            .on_click(|_, _, _| {})
                    })))
                    .child(shelf("With an icon", window, cx).children(VARIANTS.map(|(name, v)| {
                        Button::new(("icon", v as usize), name)
                            .variant(v)
                            .icon(icons::PLUS)
                            .on_click(|_, _, _| {})
                    })))
                    .child(shelf("Busy", window, cx).children(
                        VARIANTS.map(|(name, v)| Button::new(("busy", v as usize), name).variant(v).busy(true)),
                    ))
                    .child(shelf("Shut", window, cx).children(VARIANTS.map(|(name, v)| {
                        Button::new(("shut", v as usize), name)
                            .variant(v)
                            .reason(Some("Nothing to save yet".into()))
                    })))
            })
        })
        .act("hover", |s| s.hover("Default"))
        .act("hover outline", |s| s.hover("Outline"))
        .act("focus", |s| s.keys("tab tab")),
        Story::new("Button", "Sizes", (620.0, 230.0), |_, cx| {
            still(cx, |window, cx| {
                col().gap(px(16.0)).children(SIZES.map(|(name, size)| {
                    shelf(name, window, cx)
                        .child(Button::new((name, 0usize), "Save").size(size))
                        .child(
                            Button::new((name, 1usize), "Add job")
                                .size(size)
                                .outline()
                                .icon(icons::PLUS),
                        )
                        .child(
                            Button::new((name, 2usize), "Next")
                                .size(size)
                                .outline()
                                .icon_end(icons::ARROW_RIGHT),
                        )
                        .child(IconButton::new((name, 3usize), icons::PENCIL, "Edit").size(size))
                        .child(
                            IconButton::new((name, 4usize), icons::STAR, "Star")
                                .size(size)
                                .pressed(true),
                        )
                        .child(
                            IconButton::new((name, 5usize), icons::TRASH_2, "Delete")
                                .size(size)
                                .variant(ButtonVariant::Outline)
                                .destructive(),
                        )
                }))
            })
        }),
        Story::new("Button", "Reason", (420.0, 140.0), |_, cx| {
            still(cx, |_, _| {
                gpui::div()
                    .pt(px(40.0))
                    .child(Button::new("save", "Save").reason(Some("Nothing to save yet".into())))
            })
        })
        .act("tooltip", |s| {
            s.hover("Save");
            s.advance(std::time::Duration::from_millis(600));
        }),
        Story::new("Icon button", "Tooltip", (320.0, 140.0), |_, cx| {
            still(cx, |_, _| {
                gpui::div().pt(px(40.0)).pl(px(60.0)).child(
                    IconButton::new("find", icons::SEARCH, "Search")
                        .shortcut("Ctrl K")
                        .on_click(|_, _, _| {}),
                )
            })
        })
        .act("focus", |s| s.keys("tab")),
    ]
}
