use std::time::Duration;

use gpui::{AnyView, App, Context, IntoElement, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    ControlSize, DownloadButton, DownloadProgress, DownloadState, MenuItem, TextExt, TextRole, ToolbarItem, col, icons,
    tokens,
};
use sokkel_gpui_media::{
    Artwork, ChannelRow, ChapterList, MediaActions, MediaCard, MediaChapter, MediaRating, TrackProgress, Transcript,
    TranscriptLine, UpNext, VideoStats, VideoStatsOverlay, VideoStatsTone, WatchLayout,
};

use super::street;
use crate::{Stage, Story, page, still};

const TITLE: &str = "A Day at the Harbor Export Desk";

fn stats() -> VideoStats {
    VideoStats {
        resolution: Some((1920, 1080)),
        bitrate: Some(4_240_000.0),
        bandwidth: Some(18_600_000.0),
        buffer_ahead: 12.4,
        dropped_frames: Some(3),
        total_frames: Some(12_480),
        level: Some((1, 4)),
    }
}

/// A watch page, which keeps what is pressed.
struct Watch {
    theater: bool,
    following: bool,
    rating: Option<MediaRating>,
    saved: bool,
}

impl Watch {
    fn view(cx: &mut App, theater: bool) -> AnyView {
        cx.new(|_| Self {
            theater,
            following: false,
            rating: Some(MediaRating::Like),
            saved: true,
        })
        .into()
    }

    fn channel(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let act = |icon, id: &'static str, label: &'static str| ToolbarItem::new(id, label, |_, _| {}).icon(icon);
        let save = ToolbarItem::new("save", if self.saved { "Saved" } else { "Save" }, {
            let view = view.clone();
            move |_, cx| {
                view.update(cx, |this, cx| {
                    this.saved = !this.saved;
                    cx.notify();
                })
            }
        })
        .icon(if self.saved {
            icons::BOOKMARK.filled()
        } else {
            icons::BOOKMARK
        })
        .pressed(self.saved);
        let actions = [
            act(icons::SHARE_2, "share", "Share"),
            save,
            act(icons::DOWNLOAD, "download", "Download"),
            act(icons::CLOCK, "later", "Watch later"),
        ];
        let actions = MediaActions::new("actions", actions)
            .rating(self.rating)
            .likes(
                4_120.0
                    + if self.rating == Some(MediaRating::Like) {
                        1.0
                    } else {
                        0.0
                    },
            )
            .menu([MenuItem::check("Stats", false, |_, _, _| {})])
            .on_rating(cx.listener(|this, rating, _, cx| {
                this.rating = *rating;
                cx.notify();
            }));
        ChannelRow::new("channel", "Tidevann Works")
            .followers(48_200.0)
            .following(self.following)
            .on_open(|_, _, _| {})
            .on_follow(cx.listener(|this, following, _, cx| {
                this.following = *following;
                cx.notify();
            }))
            .actions(actions)
    }
}

impl Render for Watch {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let radius = t.radius("surface");
        let picture = div()
            .relative()
            .w_full()
            .aspect_ratio(16.0 / 9.0)
            .overflow_hidden()
            .rounded(radius)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Artwork::picture(street::frame(&t, 4.0)).wide().rounded(radius)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(12.0))
                    .left(px(12.0))
                    .child(VideoStatsOverlay::new("stats", stats()).on_close(|_, _| {})),
            );
        let title = div().text_role(&t, TextRole::SectionTitle).child(TITLE);
        let next = ["Low Tide, Explained", "Nightly Runs", "The Old Pier"].map(|title| {
            MediaCard::new(title, title)
                .subtitle("Tidevann Works")
                .wide()
                .beside()
                .on_open(|_, _, _| {})
        });
        let page = WatchLayout::new("watch", picture)
            .theater(self.theater)
            .under(col().gap(px(12.0)).child(title).child(self.channel(cx)))
            .aside(col().gap(px(12.0)).children(next));
        div()
            .id("page")
            .size_full()
            .overflow_y_scroll()
            .p(px(24.0))
            .bg(t.color("background"))
            .text_color(t.color("foreground"))
            .child(page)
    }
}

fn channels(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let row = |id: &'static str, name: &'static str| ChannelRow::new(id, name).on_open(|_, _, _| {});
    page()
        .child(
            row("head", "Tidevann Works")
                .large()
                .detail(SharedString::from("48.2K followers, 24 videos"))
                .on_follow(|_, _, _| {}),
        )
        .child(
            row("followed", "Harbor Notes")
                .followers(912.0)
                .following(true)
                .on_follow(|_, _, _| {}),
        )
        .child(row("one", "Pier Seven").followers(1.0).on_follow(|_, _, _| {}))
        .child(row("plain", "Low Water").detail(SharedString::from("6 videos")))
}

fn dimmed(card: UpNext, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    div()
        .size_full()
        .relative()
        .overflow_hidden()
        .child(Artwork::picture(street::frame(&t, 4.0)).wide())
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .p(px(24.0))
                .bg(t.color_at("terminal", 0.75))
                .child(card),
        )
}

fn up_next(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let card = UpNext::new(
        "next",
        "Low Tide, Explained: What the Harbor Does When the Water Leaves",
    )
    .subtitle(SharedString::from("Tidevann Works"))
    .countdown(Duration::from_secs(8))
    .on_play(|_, _| {})
    .on_cancel(SharedString::from("Stay here"), |_, _| {});
    dimmed(card, window, cx)
}

fn overlays(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let verdict = VideoStatsOverlay::new("verdict", stats())
        .headline(
            "Buffering often: the link is slower than the stream",
            VideoStatsTone::Warning,
        )
        .fact("Encoder", "h264, 1.8x")
        .on_close(|_, _| {});
    let waiting = VideoStatsOverlay::new("waiting", None).fact("Clip", "42% made");
    let unknown =
        VideoStatsOverlay::new("unknown", VideoStats::default()).headline("Playing smoothly", VideoStatsTone::Good);
    div()
        .size_full()
        .relative()
        .overflow_hidden()
        .child(Artwork::picture(street::frame(&t, 4.0)).wide())
        .child(
            div()
                .absolute()
                .inset_0()
                .p(px(16.0))
                .flex()
                .items_start()
                .gap(px(16.0))
                .children([verdict, unknown, waiting]),
        )
}

fn drawn_actions(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let actions = |id: &'static str| {
        let download = ToolbarItem::new("download", "Download", |_, _| {})
            .icon(icons::DOWNLOAD)
            .drawn(|_, _| {
                let half = DownloadProgress::Share(0.42);
                DownloadButton::new("download", DownloadState::Running(half))
                    .size(ControlSize::Sm)
                    .on_cancel(|_, _, _| {})
            });
        MediaActions::new(
            id,
            [
                ToolbarItem::new("share", "Share", |_, _| {}).icon(icons::SHARE_2),
                download,
            ],
        )
        .likes(4_120.0)
        .on_rating(|_, _, _| {})
    };
    page()
        .child(actions("wide"))
        .child(div().w(px(230.0)).child(actions("narrow")))
}

pub fn chapters() -> Vec<MediaChapter> {
    [
        ("The desk opens", 0.0),
        ("Forty exports before noon", 312.0),
        ("What the tide has to do with it", 1_045.0),
        ("Questions", 2_710.0),
    ]
    .map(|(title, start)| MediaChapter::new(title, start))
    .to_vec()
}

fn chapter_lists(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let list = |id: &'static str| {
        ChapterList::new(id, chapters(), 3_420.0)
            .position(1_400.0)
            .on_seek(|_, _, _| {})
    };
    let t = tokens(window, cx);
    page()
        .child(list("boxed").playing(true).progress(TrackProgress::Bar))
        .child(
            div()
                .w_full()
                .border_t_1()
                .border_color(t.color("border"))
                .pt(px(16.0))
                .child(list("plain").plain().progress(TrackProgress::Left)),
        )
}

fn said() -> Vec<TranscriptLine> {
    let said = [
        (
            "Ada",
            "Welcome back. Today we are at the export desk, a little before the morning tide.",
        ),
        ("Ada", "Grace runs it. How many exports is a usual day?"),
        (
            "Grace",
            "Forty before noon, and then the ones that were waiting for somebody to say yes.",
        ),
        ("Grace", "Most of them run by themselves. The rest want a person."),
        ("Ada", "And when the water is out?"),
        (
            "Grace",
            "Then nobody is in a hurry, and we fix what broke while they were.",
        ),
        ("Ada", "So low tide is when the work gets done."),
        ("Grace", "That is one way to put it, yes."),
        ("Ada", "What breaks the most?"),
        ("Grace", "Dates. It is always dates."),
    ];
    let line = |(nth, (speaker, text)): (usize, &(&'static str, &'static str))| {
        TranscriptLine::new(nth as f64 * 6.5, *text).speaker(*speaker)
    };
    said.iter().enumerate().map(line).collect()
}

fn transcript(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    div()
        .size_full()
        .bg(t.color("card"))
        .child(Transcript::new("said", said()).position(28.0).on_seek(|_, _, _| {}))
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Watch layout", "beside", (1180.0, 760.0), |_, cx| {
            Watch::view(cx, false)
        })
        .act("more", |s: &mut Stage| s.click("More")),
        Story::new("Watch layout", "theater", (1180.0, 860.0), |_, cx| {
            Watch::view(cx, true)
        })
        .light_only(),
        Story::new("Watch layout", "narrow", (560.0, 860.0), |_, cx| Watch::view(cx, false)).light_only(),
        Story::new("Channel row", "kinds", (560.0, 380.0), |_, cx| still(cx, channels)),
        Story::new("Media actions", "drawn", (520.0, 178.0), |_, cx| {
            still(cx, drawn_actions)
        })
        .light_only(),
        Story::new("Up next", "counting", (840.0, 420.0), |_, cx| still(cx, up_next)).light_only(),
        Story::new("Up next", "small", (400.0, 260.0), |_, cx| still(cx, up_next)).light_only(),
        Story::new("Video stats overlay", "kinds", (860.0, 300.0), |_, cx| {
            still(cx, overlays)
        }),
        Story::new("Chapter list", "kinds", (520.0, 560.0), |_, cx| {
            still(cx, chapter_lists)
        }),
        Story::new("Transcript", "follows", (520.0, 420.0), |_, cx| still(cx, transcript)),
    ]
}
