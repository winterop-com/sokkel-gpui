use gpui::{AnyView, App, SharedString, Window, prelude::*, px};
use sokkel_gpui::{Segment, Segmented, SegmentedVariant, col, icons, row, tokens};

use super::{hold, put};
use crate::{Story, page, shelf, still};

const VIEWS: [&str; 3] = ["Live", "Recorded", "Archive"];

fn variants(_: &mut Window, cx: &mut App) -> AnyView {
    hold(cx, SharedString::from("Recorded"), |view, window, cx| {
        let rows = [
            ("Track", SegmentedVariant::Track),
            ("Tint", SegmentedVariant::Tint),
            ("Outline", SegmentedVariant::Outline),
            ("Solid", SegmentedVariant::Solid),
        ];
        page().children(rows.map(|(name, variant)| {
            let one = |size: &str| {
                Segmented::new(format!("{name}-{size}"), format!("{name} {size}"), VIEWS)
                    .variant(variant)
                    .value(view.clone())
                    .on_change(put(cx, |held, value| *held = value))
            };
            shelf(name, window, cx)
                .gap(px(24.0))
                .child(one("small"))
                .child(one("field").field_size())
        }))
    })
}

fn options(_: &mut Window, cx: &mut App) -> AnyView {
    still(cx, |window, cx| {
        let t = tokens(window, cx);
        let states = [
            Segment::new("all", "All").count(48),
            Segment::new("failed", "Failed").count(3).dot(t.color("critical")),
            Segment::new("queued", "Queued").count(12).dot(t.color("warning")),
        ];
        let layouts = [
            Segment::icon_alone("list", icons::MENU, "List"),
            Segment::icon_alone("find", icons::SEARCH, "Search"),
            Segment::icon_alone("more", icons::ELLIPSIS, "More"),
        ];
        let colors = [("chart-1", "Blue"), ("chart-3", "Green"), ("chart-4", "Purple")]
            .map(|(token, name)| Segment::dot_alone(token, t.color(token), name));
        let off = [
            Segment::new("day", "Day"),
            Segment::new("week", "Week"),
            Segment::new("year", "Year")
                .disabled(true)
                .hint("A year needs the archive"),
        ];
        col()
            .w_full()
            .gap(px(24.0))
            .child(
                shelf("Counts and dots", window, cx).child(
                    Segmented::new("states", "State", states)
                        .content_width()
                        .value(SharedString::from("failed")),
                ),
            )
            .child(
                shelf("Icons", window, cx)
                    .child(Segmented::new("layout", "Layout", layouts.clone()).value(SharedString::from("list")))
                    .child(
                        Segmented::new("layout-outline", "Layout, outlined", layouts)
                            .variant(SegmentedVariant::Outline)
                            .value(SharedString::from("find")),
                    )
                    .child(Segmented::new("color", "Color", colors).value(SharedString::from("chart-3"))),
            )
            .child(
                shelf("Off", window, cx)
                    .child(Segmented::new("span", "Span", off.clone()).value(SharedString::from("day")))
                    .child(
                        Segmented::new("shut", "Span, shut", off)
                            .value(SharedString::from("week"))
                            .disabled(true),
                    ),
            )
            .child(
                Segmented::new("fill", "Priority", ["Low", "Normal", "High"])
                    .variant(SegmentedVariant::Solid)
                    .fill()
                    .value(SharedString::from("Normal")),
            )
            .child(
                shelf("Folded", window, cx).child(
                    row().w(px(240.0)).child(
                        Segmented::new("folded", "Source", ["Harbor", "Warehouse", "Office", "Archive"])
                            .content_width()
                            .value(SharedString::from("Office")),
                    ),
                ),
            )
    })
}

fn phone(_: &mut Window, cx: &mut App) -> AnyView {
    still(cx, |_, _| {
        col()
            .w_full()
            .gap(px(16.0))
            .child(Segmented::new("small", "View", VIEWS).value(SharedString::from("Live")))
            .child(
                Segmented::new("field", "Archive", VIEWS)
                    .field_size()
                    .value(SharedString::from("Archive")),
            )
            .child(
                Segmented::new("outline", "Outline", ["One", "Two", "Three", "Four"])
                    .field_size()
                    .variant(SegmentedVariant::Outline)
                    .value(SharedString::from("Two")),
            )
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Segmented", "Variants", (720.0, 230.0), variants)
            .act("hover", |s| s.hover("Live"))
            .act("focus", |s| s.keys("tab tab enter")),
        Story::new("Segmented", "Options", (560.0, 360.0), options).act("hint", |s| {
            s.keys("tab tab tab tab tab tab tab tab tab tab tab tab tab tab tab")
        }),
        Story::new("Segmented", "Phone", (360.0, 360.0), phone)
            .phone()
            .light_only(),
    ]
}
