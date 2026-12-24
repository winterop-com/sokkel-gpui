use gpui::{Hsla, prelude::*, px, rgb};
use sokkel_gpui::{
    Badge, BadgeVariant, Chip, ChipSize, ChipTone, ControlSize, Hue, KindColor, LineBadge, MenuItem, col, icons, tokens,
};

use crate::{Story, shelf, still};

const VARIANTS: [(&str, BadgeVariant); 6] = [
    ("Default", BadgeVariant::Default),
    ("Secondary", BadgeVariant::Secondary),
    ("Destructive", BadgeVariant::Destructive),
    ("Outline", BadgeVariant::Outline),
    ("Ghost", BadgeVariant::Ghost),
    ("Link", BadgeVariant::Link),
];

const TONES: [(&str, ChipTone); 7] = [
    ("neutral", ChipTone::Neutral),
    ("good", ChipTone::Good),
    ("critical", ChipTone::Critical),
    ("warning", ChipTone::Warning),
    ("info", ChipTone::Info),
    ("outline", ChipTone::Outline),
    ("absent", ChipTone::Absent),
];

const STATES: [&str; 10] = [
    "succeeded",
    "failed",
    "running",
    "queued",
    "pending",
    "waiting",
    "cancelled",
    "skipped",
    "completed_with_errors",
    "draft",
];

fn hues() -> Vec<(String, Hue)> {
    let charts = (1..=5).map(|nth| (format!("chart {nth}"), Hue::Chart(nth)));
    let kinds = KindColor::ALL.map(|kind| (kind.key().to_owned(), Hue::Kind(kind)));
    charts.chain(kinds).collect()
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Badge", "Variants", (780.0, 160.0), |_, cx| {
            still(cx, |window, cx| {
                col()
                    .gap(px(16.0))
                    .child(
                        shelf("Variants", window, cx)
                            .children(VARIANTS.map(|(name, v)| Badge::new(name, name).variant(v))),
                    )
                    .child(shelf("Links", window, cx).children(VARIANTS.map(|(name, v)| {
                        Badge::new((name, 1usize), format!("{name} link"))
                            .variant(v)
                            .icon_end(icons::ARROW_UP_RIGHT)
                            .href("https://tidevann.example")
                    })))
                    .child(shelf("Kinds", window, cx).children(
                        KindColor::ALL.map(|kind| Badge::new(kind.key(), kind.key()).kind(kind).icon(icons::TAG)),
                    ))
            })
        })
        .act("focus", |s| s.keys("tab"))
        .act("hover", |s| s.hover("Ghost link")),
        Story::new("Chip", "Looks", (900.0, 330.0), |_, cx| {
            still(cx, |window, cx| {
                col()
                    .gap(px(16.0))
                    .child(
                        shelf("Tones", window, cx).children(TONES.map(|(name, tone)| Chip::new(name, name).tone(tone))),
                    )
                    .child(
                        shelf("Hues", window, cx).children(
                            hues()
                                .into_iter()
                                .map(|(name, hue)| Chip::new(name.clone(), name).hue(hue)),
                        ),
                    )
                    .child(
                        shelf("States", window, cx)
                            .children(STATES.map(|state| Chip::status(state, state, cx).no_dot())),
                    )
                    .child(
                        shelf("With a dot", window, cx)
                            .children(STATES.map(|state| Chip::status((state, 1usize), state, cx)))
                            .child(Chip::new("line", "juniper").dot(tokens(window, cx).color("chart-2"))),
                    )
                    .child(shelf("Control size", window, cx).children(TONES.map(|(name, tone)| {
                        Chip::new((name, 1usize), name)
                            .tone(tone)
                            .size(ChipSize::Md)
                            .icon(icons::TAG)
                    })))
            })
        }),
        Story::new("Chip", "Presses", (560.0, 260.0), |_, cx| {
            still(cx, |window, cx| {
                let removable = TONES
                    .into_iter()
                    .filter(|(name, _)| !matches!(*name, "neutral" | "outline"));
                col()
                    .gap(px(16.0))
                    .child(
                        shelf("Button", window, cx).children([
                            Chip::new("harbor", "harbor")
                                .icon(icons::FOLDER)
                                .select_label("Filter by harbor")
                                .on_click(|_, _, _| {}),
                            Chip::new("job", "nightly-export")
                                .mono()
                                .hue(KindColor::Teal)
                                .on_click(|_, _, _| {}),
                            Chip::new("docs", "Runbook")
                                .tone(ChipTone::Outline)
                                .external("https://tidevann.example"),
                        ]),
                    )
                    .child(
                        shelf("Toggle", window, cx).children(TONES.into_iter().take(6).map(|(name, tone)| {
                            Chip::new((name, 2usize), name)
                                .tone(tone)
                                .selected(true)
                                .on_click(|_, _, _| {})
                        })),
                    )
                    .child(shelf("Removable", window, cx).children(removable.map(|(name, tone)| {
                        Chip::new((name, 3usize), name)
                            .tone(tone)
                            .remove_label(format!("Remove {name}"))
                            .on_remove(|_, _, _| {})
                    })))
                    .child(
                        shelf("Menu", window, cx)
                            .child(
                                Chip::new("menu", "larkspur")
                                    .tone(ChipTone::Info)
                                    .default_open(true)
                                    .menu([
                                        MenuItem::action("Filter by larkspur", |_, _, _| {})
                                            .icon(icons::FUNNEL)
                                            .into(),
                                        MenuItem::action("Copy", |_, _, _| {}).icon(icons::COPY).into(),
                                    ]),
                            )
                            .child(
                                gpui::div().w(px(120.0)).child(
                                    Chip::new("cut", "sync-inventory-of-juniper")
                                        .mono()
                                        .title("sync-inventory-of-juniper")
                                        .on_remove(|_, _, _| {}),
                                ),
                            ),
                    )
            })
        })
        .act("hover", |s| {
            s.keys("escape");
            s.hover("Remove good");
        })
        .act("focus", |s| s.keys("escape tab tab")),
        Story::new("Chip", "Phone", (390.0, 130.0), |_, cx| {
            still(cx, |_, _| {
                col().gap(px(16.0)).items_start().children([
                    Chip::new("sm", "harbor").on_click(|_, _, _| {}).on_remove(|_, _, _| {}),
                    Chip::new("md", "juniper")
                        .size(ChipSize::Md)
                        .on_click(|_, _, _| {})
                        .on_remove(|_, _, _| {}),
                ])
            })
        })
        .light_only()
        .phone(),
        Story::new("Line badge", "Hues", (760.0, 160.0), |_, cx| {
            still(cx, |window, cx| {
                let sized = |size, nth: usize| {
                    hues().into_iter().enumerate().map(move |(i, (_, hue))| {
                        LineBadge::new((("line", nth).into(), i.to_string()), format!("R{}", i + 1))
                            .hue(hue)
                            .size(size)
                    })
                };
                col()
                    .gap(px(16.0))
                    .child(shelf("Small", window, cx).children(sized(ControlSize::Sm, 0)))
                    .child(shelf("Medium", window, cx).children(sized(ControlSize::Md, 1)))
                    .child(
                        shelf("Large", window, cx).children([
                            LineBadge::new("none", "F1")
                                .size(ControlSize::Lg)
                                .name("Harbor to Juniper"),
                            LineBadge::new("own", "H1")
                                .size(ControlSize::Lg)
                                .color(rgb(0x7a2048).into(), None),
                            LineBadge::new("ink", "R10")
                                .size(ControlSize::Lg)
                                .color(rgb(0xffd400).into(), Hsla::from(rgb(0x1a1a1a))),
                        ]),
                    )
            })
        }),
    ]
}
