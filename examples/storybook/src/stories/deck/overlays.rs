use gpui::{ObjectFit, SharedString, div, img, prelude::*, px, relative};
use sokkel_gpui::{VideoOverlayTone, col, row};
use sokkel_gpui_presentation::{ChapterBadge, LowerThird, VideoOverlaySize};

use super::harbor::harbor;
use crate::{Story, still};

const KICKER: &str = "Same project, new name";
const HEADLINE: &str = "Juniper → Larkspur · 2024";

/// Ten chapters of a short film about Tidevann's harbor; the third plays at 0:24.
const CHAPTERS: [(&str, f64); 10] = [
    ("Before the tide", 0.0),
    ("The old harbor", 8.0),
    ("The harbor at dawn", 17.0),
    ("Pier and breakwater", 27.0),
    ("The lighthouse", 36.0),
    ("Morning boats", 46.0),
    ("Noon on the quay", 55.0),
    ("The weather turns", 66.0),
    ("Low water", 76.0),
    ("Evening harbor", 86.0),
];

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Lower third", "Tones and sizes", (1056.0, 1116.0), |_, cx| {
            still(cx, |_, _| {
                let toned = |tone, kicker: &'static str, headline: &'static str| {
                    let third = LowerThird::new(headline, headline)
                        .kicker(SharedString::from(kicker))
                        .tone(tone);
                    frame(496.0).child(third)
                };
                let sized = |width, size| {
                    let id = SharedString::from(format!("{size:?}-{width}"));
                    let third = LowerThird::new(id, HEADLINE)
                        .kicker(SharedString::from(KICKER))
                        .size(size);
                    frame(width).child(third)
                };
                col()
                    .gap(px(16.0))
                    .child(pair(
                        toned(VideoOverlayTone::Primary, KICKER, HEADLINE),
                        toned(VideoOverlayTone::Neutral, "Recorded", "The north pier, 06:40"),
                    ))
                    .child(pair(
                        toned(VideoOverlayTone::Warning, "Storm warning", "Gale from the north-west"),
                        toned(VideoOverlayTone::Critical, "Closed", "The outer breakwater"),
                    ))
                    .child(
                        row()
                            .items_start()
                            .gap(px(16.0))
                            .child(sized(325.0, VideoOverlaySize::Sm))
                            .child(sized(325.0, VideoOverlaySize::Md))
                            .child(sized(325.0, VideoOverlaySize::Lg)),
                    )
                    .child(pair(
                        frame(496.0).child(LowerThird::new("alone", "No kicker, kept above captions").held(56.0)),
                        frame(496.0).child(
                            LowerThird::new(
                                "long",
                                "A headline longer than the picture leaves room for takes another line",
                            )
                            .kicker(SharedString::from("Long"))
                            .size(VideoOverlaySize::Lg),
                        ),
                    ))
            })
        }),
        Story::new("Chapter badge", "Tones and sizes", (1056.0, 902.0), |_, cx| {
            still(cx, |_, _| {
                let sized = |size| frame(325.0).child(ChapterBadge::at(CHAPTERS, 24.0).size(size));
                col()
                    .gap(px(16.0))
                    .child(pair(
                        frame(496.0).child(ChapterBadge::at(CHAPTERS, 24.0)),
                        frame(496.0)
                            .child(
                                ChapterBadge::new(6, 10)
                                    .title("Noon on the quay")
                                    .tone(VideoOverlayTone::Warning),
                            )
                            .child(
                                LowerThird::new("beside", "Margaret Holm").kicker(SharedString::from("Harbor master")),
                            ),
                    ))
                    .child(
                        row()
                            .items_start()
                            .gap(px(16.0))
                            .child(sized(VideoOverlaySize::Sm))
                            .child(sized(VideoOverlaySize::Md))
                            .child(sized(VideoOverlaySize::Lg)),
                    )
                    .child(pair(
                        frame(640.0).child(ChapterBadge::new(11, 30).title("Spring tide at the harbor wall")),
                        frame(352.0).child(ChapterBadge::new(1, 3).tone(VideoOverlayTone::Critical)),
                    ))
            })
        }),
    ]
}

fn pair(one: gpui::Div, other: gpui::Div) -> gpui::Div {
    row().items_start().gap(px(16.0)).child(one).child(other)
}

/// The harbor as a video's frame, this wide.
fn frame(width: f32) -> gpui::Div {
    let picture = img(harbor()).size_full().object_fit(ObjectFit::Cover);
    div()
        .relative()
        .flex_none()
        .w(px(width))
        .h(px(width * 9.0 / 16.0))
        .overflow_hidden()
        .child(picture.max_w(relative(1.0)))
}
