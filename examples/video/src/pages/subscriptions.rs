//! The latest from the channels the viewer follows, newest first, narrowed to one by its chip.

use gpui::{Div, IntoElement, SharedString, prelude::*, px};
use sokkel_gpui::{Button, ChipBar, ControlSize, Dialog, DialogClose, DialogConfirm, Empty, PageHeader, Section, col};
use tidevann_shared::Demo as _;

use crate::app::{Hand, VideoSite};
use crate::catalog::{CHANNELS, Channel, VIDEOS, Video, channel_by_id};
use crate::data::Keeps;
use crate::format::plural;
use crate::parts::page;

/// How new a video is to be this week's, in days.
const WEEK: i64 = 7;

/// The videos of the channels followed, or of one of them: this week's, and those before it.
pub fn latest(keeps: &Keeps, chosen: Option<&Channel>) -> (Vec<&'static Video>, Vec<&'static Video>) {
    let mut videos: Vec<_> = VIDEOS
        .iter()
        .filter(|video| match chosen {
            Some(channel) => video.channel().id == channel.id,
            None => keeps.follows(video.channel()),
        })
        .collect();
    videos.sort_by_key(|video| video.days);
    videos.into_iter().partition(|video| video.days < WEEK)
}

pub fn draw(app: &VideoSite, hand: &Hand) -> Div {
    let channels = app.keeps.followed();
    let manage = Button::new("manage", "Manage")
        .size(ControlSize::Sm)
        .outline()
        .on_click(hand.press(|app, _, _| app.open.managing = true));
    let header = PageHeader::new("header", "Subscriptions")
        .count(plural(channels.len(), "channel"))
        .action(manage);
    let page = page().child(header);
    if channels.is_empty() {
        let find = Button::new("find", "Find channels")
            .size(ControlSize::Sm)
            .on_click(hand.press(|app, _, _| app.open.managing = true));
        return page.child(
            Empty::new("nobody", "You follow no channels yet")
                .description("Follow a channel and its newest videos land here.")
                .action(find),
        );
    }
    let chosen = app.open.channel.and_then(channel_by_id);
    let chosen = chosen.filter(|channel| app.keeps.follows(channel));
    let all = std::iter::once(("all", "All"));
    let chips = all.chain(channels.iter().map(|channel| (channel.id, channel.name)));
    let chips = ChipBar::new("channels", "Channels", chips, chosen.map_or("all", |one| one.id)).on_change(
        hand.hear(|app, to: &SharedString, _, _| app.open.channel = channel_by_id(to).map(|channel| channel.id)),
    );
    let (week, earlier) = latest(&app.keeps, chosen);
    let page = page.child(chips);
    if let (true, true, Some(channel)) = (week.is_empty(), earlier.is_empty(), chosen) {
        let open = Button::new("open", "Open the channel")
            .size(ControlSize::Sm)
            .outline()
            .on_click(hand.press(move |app, _, _| app.go(&format!("channel/{}", channel.id))));
        return page.child(
            Empty::new("nothing", "No videos yet")
                .description("This channel has put up nothing yet.")
                .action(open),
        );
    }
    let sections = [("This week", week), ("Earlier", earlier)];
    let sections = sections.into_iter().filter(|(_, videos)| !videos.is_empty());
    page.children(sections.map(|(title, videos)| Section::new(title, title).child(app.grid(title, videos, hand))))
}

/// Every channel, with Follow beside each.
pub fn manage(app: &VideoSite, hand: &Hand) -> impl IntoElement + use<> {
    let rows = CHANNELS.iter().map(|channel| {
        let videos = plural(channel.videos().count(), "video");
        app.channel(channel, hand).detail(SharedString::from(videos))
    });
    let done = hand.press(|app, _, _| app.open.managing = false);
    Dialog::new("manage", "Channels")
        .description("Follow a channel and its videos land in Subscriptions.")
        .confirm(DialogConfirm::new("Done", done))
        .on_close(hand.hear(|app, _: &DialogClose, _, _| app.open.managing = false))
        .child(col().w_full().gap(px(12.0)).children(rows.collect::<Vec<_>>()))
}
