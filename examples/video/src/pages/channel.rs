//! A channel's own page: its banner and name with Follow, then its videos in order, or what it is
//! about.

use std::cmp::Reverse;

use gpui::{Div, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    Button, ControlSize, CopyButton, DescriptionList, Fact, Segment, Segmented, Tabs, TextExt as _, TextRole, Tokens,
    Toolbar, icons, row,
};
use sokkel_gpui_media::{Artwork, MediaGrid};
use tidevann_shared::Demo as _;

use crate::app::{Hand, VideoSite};
use crate::catalog::{Channel, Video};
use crate::dialogs::SITE;
use crate::format::{days_ago, plural, short};
use crate::parts::{Stands, page};

/// How a channel's videos are put in order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Latest,
    Popular,
    Oldest,
}

impl Sort {
    pub const EACH: [(Self, &'static str, &'static str); 3] = [
        (Self::Latest, "latest", "Latest"),
        (Self::Popular, "popular", "Popular"),
        (Self::Oldest, "oldest", "Oldest"),
    ];

    pub fn put(self, videos: &mut [&'static Video]) {
        match self {
            Self::Latest => videos.sort_by_key(|video| video.days),
            Self::Popular => videos.sort_by_key(|video| Reverse(video.views)),
            Self::Oldest => videos.sort_by_key(|video| Reverse(video.days)),
        }
    }
}

pub fn draw(app: &VideoSite, channel: &'static Channel, about: bool, hand: &Hand, t: &Tokens) -> Div {
    let banner = div().w_full().aspect_ratio(6.0).child(
        Artwork::new(&format!("{}-banner", channel.id))
            .wide()
            .rounded(t.radius("surface")),
    );
    let count = plural(channel.videos().count(), "video");
    let followers = short(app.keeps.followers(channel));
    let head = app.channel(channel, hand).large().detail(SharedString::from(format!(
        "{}, {followers} followers, {count}",
        channel.handle
    )));
    let id = channel.id;
    let tabs = Tabs::new(
        "tabs",
        channel.name,
        [("videos", "Videos"), ("about", "About")],
        if about { "about" } else { "videos" },
    )
    .on_change(hand.hear(move |app, to: &SharedString, _, _| {
        let under = if to == "about" { "/about" } else { "" };
        app.go(&format!("channel/{id}{under}"));
    }));
    let page = page().child(banner).child(head).child(tabs);
    if about {
        page.child(told(app, channel, t))
    } else {
        page.children(videos(app, channel, hand))
    }
}

fn videos(app: &VideoSite, channel: &'static Channel, hand: &Hand) -> [gpui::AnyElement; 2] {
    let mut videos: Vec<_> = channel.videos().collect();
    app.open.sort.put(&mut videos);
    let first = videos.first().copied();
    let play = first.map(|video| {
        Button::new("play", "Play")
            .size(ControlSize::Sm)
            .outline()
            .icon(icons::PLAY)
            .on_click(hand.press(move |app, _, _| app.watch(video, None)))
    });
    let chosen = Sort::EACH.into_iter().find(|(sort, ..)| *sort == app.open.sort);
    let sort = Segmented::new(
        "sort",
        "Sort by",
        Sort::EACH.map(|(_, key, word)| Segment::new(key, word)),
    )
    .value(chosen.map(|(_, key, _)| SharedString::from(key)))
    .on_change(hand.hear(|app, to: &SharedString, _, _| {
        if let Some((sort, ..)) = Sort::EACH.into_iter().find(|(_, key, _)| to == key) {
            app.open.sort = sort;
        }
    }));
    let bar = Toolbar::new("bar", []).child(sort);
    let bar = play.into_iter().fold(bar, Toolbar::end);
    let cards = videos.into_iter().map(|video| {
        let stands = Stands {
            bare: true,
            ..Stands::default()
        };
        app.card(video, stands, hand)
    });
    let grid = MediaGrid::new("videos", cards)
        .wide()
        .label(format!("Videos of {}", channel.name));
    [bar.into_any_element(), grid.into_any_element()]
}

fn told(app: &VideoSite, channel: &'static Channel, t: &Tokens) -> Div {
    let views = channel.videos().map(|video| app.keeps.views(video)).sum();
    let newest = channel.videos().min_by_key(|video| video.days);
    let newest = newest.map_or("None yet".to_owned(), |video| {
        format!("{}, {}", video.title, days_ago(video.days))
    });
    let link = row()
        .gap(px(6.0))
        .min_w_0()
        .child(div().truncate().child(channel.handle))
        .child(CopyButton::new("copy", format!("{SITE}/channel/{}", channel.id)).size(ControlSize::Xs));
    let facts = [
        Fact::new("Where it films", channel.region),
        Fact::new("Started", days_ago(channel.started)),
        Fact::new("Videos", channel.videos().count().to_string()),
        Fact::new("Views", format!("{} in all", short(views))),
        Fact::new("Latest video", newest),
        Fact::element("Link", link),
    ];
    // as wide as reads well
    let about = div().max_w(px(600.0)).text_role(t, TextRole::Body).child(channel.about);
    page().child(about).child(DescriptionList::new(facts))
}
