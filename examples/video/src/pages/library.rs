//! Everything the viewer keeps on one page: the latest of each kind, with See all beside it.

use gpui::{Div, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{Button, ControlSize, PageHeader, Section, TextExt as _, TextRole, tokens};
use sokkel_gpui_media::MediaGrid;
use tidevann_shared::Demo as _;

use crate::app::{Hand, VideoSite};
use crate::catalog::Video;
use crate::data::videos_of;
use crate::format::plural;
use crate::pages::playlists;
use crate::parts::page;

/// How many cards each part shows before See all.
const SHOWN: usize = 4;

/// What stands in a part that holds nothing.
#[derive(IntoElement)]
struct Nothing(&'static str);

impl RenderOnce for Nothing {
    fn render(self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let t = tokens(window, cx);
        div()
            .text_role(&t, TextRole::Help)
            .text_color(t.color("muted-foreground"))
            .child(self.0)
    }
}

pub fn draw(app: &VideoSite, now: i64, hand: &Hand) -> Div {
    let part = |title: &'static str, meta: String, to: &'static str| {
        let all = Button::new(SharedString::from(format!("all-{to}")), "See all")
            .named(format!("See all: {title}"))
            .size(ControlSize::Sm)
            .ghost()
            .on_click(hand.press(move |app, _, _| app.go(to)));
        Section::new(to, title).meta(meta).action(all)
    };
    let videos = |title: &'static str, videos: Vec<&'static Video>, to, nothing| {
        let part = part(title, plural(videos.len(), "video"), to);
        match videos.is_empty() {
            true => part.child(Nothing(nothing)),
            false => part.child(app.grid(title, videos.into_iter().take(SHOWN), hand)),
        }
    };
    let recent = app.keeps.recent().into_iter().map(|(_, video)| video).collect();
    let later = app.keeps.later().map(|list| list.shown()).unwrap_or_default();
    let own: Vec<_> = app.keeps.own_lists().collect();
    let lists = part("Playlists", plural(own.len(), "playlist"), "playlists");
    let lists = if own.is_empty() {
        lists.child(Nothing("Make a playlist from Save on any video."))
    } else {
        let cards = own.into_iter().take(SHOWN);
        let cards = cards.map(|list| playlists::card(app, list, now, hand));
        lists.child(
            MediaGrid::new("lists", cards.collect::<Vec<_>>())
                .wide()
                .label("Playlists"),
        )
    };
    let kept = app.keeps.downloads.rows().iter().map(|row| row.id.as_str());
    page()
        .gap(px(24.0))
        .child(PageHeader::new("header", "Library"))
        .child(videos("History", recent, "history", "Videos you watch land here."))
        .child(videos(
            "Watch later",
            later,
            "later",
            "Save a video for later from its menu.",
        ))
        .child(lists)
        .child(videos(
            "Liked videos",
            app.keeps.liked(),
            "liked",
            "Videos you like land here.",
        ))
        .child(videos(
            "Downloads",
            videos_of(kept),
            "downloads",
            "Download a video from its page to keep it on this device.",
        ))
}
