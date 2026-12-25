//! The videos the viewer liked, the latest liked first.

use gpui::{Div, prelude::*};
use sokkel_gpui::{Button, ControlSize, Empty, PageHeader, icons};

use crate::app::{Hand, VideoSite, say};
use crate::format::plural;
use crate::parts::{Stands, listed, page, removes};

pub fn draw(app: &VideoSite, hand: &Hand) -> Div {
    let videos = app.keeps.liked();
    let first = videos.first().copied();
    let play = Button::new("play", "Play the latest")
        .size(ControlSize::Sm)
        .icon(icons::PLAY)
        .disabled(first.is_none())
        .on_click(hand.press(move |app, _, _| {
            if let Some(first) = first {
                app.watch(first, None);
            }
        }));
    let header = PageHeader::new("header", "Liked videos")
        .count(plural(videos.len(), "video"))
        .action(play);
    let page = page().child(header);
    if videos.is_empty() {
        return page.child(
            Empty::new("nothing", "No liked videos")
                .description("Videos you like land here, so they are easy to find again."),
        );
    }
    page.child(listed(
        "liked",
        videos.into_iter().map(|video| {
            let remove = removes("Remove from Liked videos", hand, move |app, window, cx| {
                app.keeps.rate(video, None);
                say("Removed from Liked videos", window, cx);
            });
            let stands = Stands {
                beside: true,
                more: vec![remove.into()],
                ..Stands::default()
            };
            app.card(video, stands, hand)
        }),
    ))
}
