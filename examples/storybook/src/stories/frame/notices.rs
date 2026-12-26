use gpui::{div, prelude::*, px};
use sokkel_gpui::{
    Banner, BannerTone, Button, ControlSize, GroupLabel, Kicker, KindColor, PageState, Problem, ProblemLine,
    ReadOutcome, ServiceNotice, ServiceNoticeKind, VideoOverlayTone, col, row, tokens,
};

use crate::{Story, still};

fn small(id: &'static str, label: &'static str) -> Button {
    Button::new(id, label)
        .outline()
        .size(ControlSize::Sm)
        .on_click(|_, _, _| {})
}

const TRACE: &str = "ValueError: could not convert string to float: 'n/a'\n  at harbor/stations.csv:214";

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Problem", "Tones", (560.0, 420.0), |_, cx| {
            still(cx, |_, _| {
                col()
                    .w_full()
                    .gap(px(16.0))
                    .child(
                        Problem::new("read", "Row 214 has no depth.")
                            .detail("The column `depth_m` of `stations.csv` holds `n/a`. Write a number in meters, such as `12.5`, or leave it empty.")
                            .technical(TRACE)
                            .action(small("open", "Open the file"))
                            .action(small("skip", "Skip the row")),
                    )
                    .child(
                        Problem::new("late", "The last sync is 26 hours old.")
                            .detail("sync-inventory runs every night at 02:00.")
                            .warning(),
                    )
                    .child(ProblemLine::new("The key `harbor` is taken."))
                    .child(ProblemLine::new("Two stations share a name.").warning())
            })
        })
        .act("technical", |s| s.click("Technical details")),
        Story::new("Banner", "Tones", (760.0, 300.0), |_, cx| {
            still(cx, |_, _| {
                col()
                    .w_full()
                    .gap(px(12.0))
                    .child(
                        Banner::new("down", "The server is not answering. Changes wait here until it does.")
                            .tone(BannerTone::Critical)
                            .action(small("retry", "Try again")),
                    )
                    .child(
                        Banner::new("read-only", "Harbor is read-only until 14:00.")
                            .tone(BannerTone::Warning)
                            .on_dismiss(|_, _, _| {}),
                    )
                    .child(
                        Banner::new("upgrade", "Version 4.2 is ready.")
                            .action(small("notes", "What is new"))
                            .on_dismiss(|_, _, _| {}),
                    )
                    .child(Banner::new("back", "The server answers again.").tone(BannerTone::Good))
            })
        }),
        Story::new("Banner", "Narrow", (340.0, 180.0), |_, cx| {
            still(cx, |_, _| {
                Banner::new("down", "The server is not answering. Changes wait here until it does.")
                    .tone(BannerTone::Critical)
                    .action(small("retry", "Try again"))
                    .on_dismiss(|_, _, _| {})
            })
        })
        .light_only(),
        Story::new("Page state", "States", (620.0, 620.0), |_, cx| {
            still(cx, |_, _| {
                col()
                    .w_full()
                    .gap(px(16.0))
                    .child(PageState::loading("loading"))
                    .child(
                        PageState::failed("failed", "The field `from` is not a date.")
                            .outcome(ReadOutcome::Status(422))
                            .problems(["`from`: expected a day such as `2026-12-03`", "`limit`: at most 500"])
                            .on_retry(|_, _, _| {}),
                    )
                    .child(
                        PageState::failed("part", "Runs older than 30 days are not shown.")
                            .warning()
                            .on_retry(|_, _, _| {}),
                    )
                    .child(PageState::failed("gone", "No answer after 30 seconds.").outcome(ReadOutcome::Unreachable))
                    .child(PageState::empty("empty", "No job runs in larkspur yet."))
            })
        })
        .act("focus", |s| s.keys("tab")),
        Story::new("Page state", "Unframed", (420.0, 220.0), |_, cx| {
            still(cx, |window, cx| {
                let t = tokens(window, cx);
                col()
                    .w_full()
                    .border_1()
                    .border_color(t.color("border"))
                    .child(PageState::failed("missing", "There is no run 214.").outcome(ReadOutcome::Status(404)).unframed())
                    .child(PageState::loading("loading").unframed())
                    .child(PageState::empty("empty", "Nothing matches.").unframed())
            })
        })
        .light_only(),
        Story::new("Page state", "Line", (360.0, 170.0), |_, cx| {
            still(cx, |_, _| {
                let part = |title: &'static str, line: PageState| col().gap(px(4.0)).child(GroupLabel::new(title)).child(line);
                col()
                    .w_full()
                    .gap(px(16.0))
                    .child(part("Links here", PageState::empty("links", "No page links here yet.").line()))
                    .child(part("Properties", PageState::loading("properties").line()))
            })
        })
        .light_only(),
        Story::new("Kicker", "Tones", (420.0, 260.0), |_, cx| {
            still(cx, |window, cx| {
                let t = tokens(window, cx);
                col()
                    .gap(px(16.0))
                    .child(GroupLabel::new("Pinned stations"))
                    .child(
                        col().p(px(16.0)).gap(px(12.0)).bg(t.color("terminal")).children(
                            [
                                ("Harbor \u{b7} 2026", VideoOverlayTone::Primary),
                                ("What it is", VideoOverlayTone::Neutral),
                                ("Rising water", VideoOverlayTone::Warning),
                                ("Closed", VideoOverlayTone::Critical),
                            ]
                            .map(|(words, tone)| row().child(Kicker::new(words).tone(tone))),
                        ),
                    )
                    .child(div().w(px(160.0)).child(GroupLabel::new("A title longer than its column is")))
            })
        })
        .light_only(),
        Story::new("Service notice", "Kinds", (560.0, 560.0), |_, cx| {
            still(cx, |_, _| {
                col()
                    .w_full()
                    .gap(px(16.0))
                    .child(
                        ServiceNotice::new("incident", "Harbor to North pier", ServiceNoticeKind::Incident)
                            .from("14:10")
                            .updated("14:32")
                            .default_open(true)
                            .line("R1", KindColor::Blue, Some("Harbor to Outer buoy".into()))
                            .line("L12", KindColor::Green, Some("Harbor to Larkspur by the coast".into()))
                            .stations(["Harbor", "South pier", "North pier"])
                            .link("Tidevann coast boats", "https://boats.tidevann.example")
                            .link("Replacement buses", "https://buses.tidevann.example")
                            .child("A mast is down between South pier and North pier. Boats wait at Harbor, and buses run in their place until it is cleared."),
                    )
                    .child(
                        ServiceNotice::new("work", "Juniper", ServiceNoticeKind::Work)
                            .from("Monday 21 December")
                            .to("Sunday 3 January")
                            .updated("yesterday")
                            .child("The quay is being mended."),
                    )
                    .child(
                        ServiceNotice::new("planned", "Outer buoy to Larkspur and all the piers after it on the coast", ServiceNoticeKind::Planned)
                            .from("12 January 01:00")
                            .to("12 January 05:00")
                            .child("No boats run in the night."),
                    )
            })
        })
        .act("hover", |s| s.hover("Tidevann coast boats (Opens another site)"))
        .act("focus", |s| s.keys("tab tab")),
    ]
}
