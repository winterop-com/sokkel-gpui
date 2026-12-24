use gpui::{prelude::*, px};
use sokkel_gpui::{
    Badge, ChangeWay, DescriptionList, Fact, FactLayout, Meter, ProgressCell, Stat, TermWidth, col, row, tokens,
};

use crate::{Story, shelf, still};

fn details() -> Vec<Fact> {
    vec![
        Fact::new("Job", "nightly-export"),
        Fact::element("State", Badge::new("state", "running")),
        Fact::new("Run", "exp-4127").code(),
        Fact::new("Rows", "1,204,310").numeric(),
        Fact::new("Started by", "ada"),
        Fact::missing("Ended"),
        Fact::new(
            "Note",
            "Exports every table of harbor and juniper to the archive, then checks the counts against the day before.",
        )
        .wide(),
    ]
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Stat", "Tiles", (860.0, 330.0), |_, cx| {
            still(cx, |window, cx| {
                let t = tokens(window, cx);
                let trend = Meter::new("trend", 64.0).no_value();
                let line = || row().items_stretch().w_full().gap(px(12.0));
                col().w_full().gap(px(12.0)).children([
                    line()
                        .child(
                            Stat::new("runs", "Runs today", "1,284")
                                .tile()
                                .change("+12%")
                                .good(true)
                                .note("against 1,146 yesterday"),
                        )
                        .child(
                            Stat::new("failed", "Failed", "7")
                                .tile()
                                .dot(t.color("critical"))
                                .emphasis()
                                .change("+3")
                                .good(false)
                                .on_select(|_, _, _| {}),
                        )
                        .child(
                            Stat::new("time", "Typical run", "4.2")
                                .tile()
                                .unit("min")
                                .change("-0.4")
                                .good(true),
                        )
                        .child(
                            Stat::new("disk", "Disk of harbor", "64")
                                .tile()
                                .unit("%")
                                .change("0")
                                .way(ChangeWay::Flat)
                                .trend(trend),
                        ),
                    line()
                        .child(
                            Stat::new("hero", "Rows exported", "48,210,377")
                                .tile()
                                .large()
                                .unit("rows")
                                .change("+2.1%")
                                .note("Seven nights of nightly-export"),
                        )
                        .child(
                            gpui::div()
                                .flex_none()
                                .w(px(190.0))
                                .child(Stat::new("narrow", "Rows exported", "48,210,377").tile().large()),
                        )
                        .child(
                            gpui::div()
                                .flex_none()
                                .w(px(120.0))
                                .child(Stat::new("least", "Rows exported", "48,210,377").tile()),
                        ),
                ])
            })
        })
        .act("hover", |s| s.hover("Failed 7"))
        .act("focus", |s| s.keys("tab")),
        Story::new("Stat", "Plain", (560.0, 110.0), |_, cx| {
            still(cx, |window, cx| {
                let t = tokens(window, cx);
                row()
                    .items_start()
                    .gap(px(32.0))
                    .child(Stat::new("jobs", "Jobs", "38"))
                    .child(Stat::new("live", "Running", "4").dot(t.color("good")))
                    .child(
                        Stat::new("wait", "Wait", "12")
                            .unit("s")
                            .change("\u{2212}3 s")
                            .good(true),
                    )
                    .child(
                        Stat::new("late", "Late", "2")
                            .change("+2")
                            .good(false)
                            .note("sync-inventory"),
                    )
            })
        }),
        Story::new("ProgressCell", "States", (340.0, 236.0), |_, cx| {
            still(cx, |window, cx| {
                let cells = [
                    ("Going", ProgressCell::new("going", 4, 12)),
                    ("Good", ProgressCell::new("good", 7, 12).good(true)),
                    ("Done", ProgressCell::new("done", 12, 12)),
                    ("Failed", ProgressCell::new("failed", 9, 12).failed(true)),
                    ("Not begun", ProgressCell::new("zero", 0, 9).room(5)),
                    ("Quiet", ProgressCell::new("quiet", 3, 8).quiet(true).room(5)),
                    ("Without steps", ProgressCell::new("none", 0, 0).room(5)),
                ];
                col().w_full().gap(px(10.0)).children(
                    cells.map(|(name, cell)| shelf(name, window, cx).child(gpui::div().w(px(160.0)).child(cell))),
                )
            })
        }),
        Story::new("DescriptionList", "Side", (520.0, 480.0), |_, cx| {
            still(cx, |_, _| {
                col()
                    .w_full()
                    .gap(px(28.0))
                    .child(DescriptionList::new(details()))
                    .child(DescriptionList::new(details()).term_width(TermWidth::Auto).small())
            })
        }),
        Story::new("DescriptionList", "Layouts", (760.0, 520.0), |_, cx| {
            still(cx, |_, _| {
                col()
                    .w_full()
                    .gap(px(28.0))
                    .child(DescriptionList::new(details()).two_columns())
                    .child(
                        DescriptionList::new(details())
                            .layout(FactLayout::Stacked)
                            .two_columns(),
                    )
                    .child(DescriptionList::new(details()).layout(FactLayout::Row))
            })
        }),
    ]
}
