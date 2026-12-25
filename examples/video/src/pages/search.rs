//! What a search finds: channels with Follow, and videos, narrowed to one kind and put in order.

use gpui::{Div, SharedString, prelude::*, px};
use sokkel_gpui::{ChipBar, Empty, PageHeader, SearchField, Section, Segment, Segmented, Toolbar, col};

use crate::app::{Hand, VideoSite};
use crate::format::{plural, short};
use crate::parts::{Stands, listed, page};
use crate::search::{self, Order};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    All,
    Videos,
    Channels,
}

impl Kind {
    fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Videos => "videos",
            Self::Channels => "channels",
        }
    }
}

pub fn draw(app: &VideoSite, hand: &Hand) -> Div {
    let (query, kind, order) = (app.asked(), app.open.kind, app.open.order);
    let videos = search::videos(query, order);
    let channels = search::channels(query);
    let title = match query {
        "" => "Search".to_owned(),
        query => format!("Results for \"{query}\""),
    };
    let header = PageHeader::new("header", title).count(plural(videos.len() + channels.len(), "result"));
    let orders = Order::ALL.map(|order| Segment::new(order.key(), order.word()));
    let orders = Segmented::new("order", "Sort by", orders)
        .value(SharedString::from(order.key()))
        .on_change(hand.hear(|app, to: &SharedString, _, _| {
            let order = Order::ALL.into_iter().find(|order| *to == order.key());
            app.open.order = order.unwrap_or_default();
        }));
    let bar = Toolbar::new("bar", [])
        .search(SearchField::new(&app.open.search).placeholder("Search videos and channels"))
        .end(orders);
    let chips = [
        (Kind::All.key(), "All".to_owned()),
        (Kind::Videos.key(), format!("Videos {}", videos.len())),
        (Kind::Channels.key(), format!("Channels {}", channels.len())),
    ];
    let chips =
        ChipBar::new("kinds", "Show", chips, kind.key()).on_change(hand.hear(|app, to: &SharedString, _, _| {
            let kinds = [Kind::All, Kind::Videos, Kind::Channels];
            app.open.kind = kinds.into_iter().find(|kind| *to == kind.key()).unwrap_or_default();
        }));
    let page = page().child(header).child(bar).child(chips);
    let channels = Some(channels).filter(|found| kind != Kind::Videos && !found.is_empty());
    let videos = Some(videos).filter(|found| kind != Kind::Channels && !found.is_empty());
    if channels.is_none() && videos.is_none() {
        let sought = match kind {
            Kind::All => "videos or channels",
            kind => kind.key(),
        };
        let (title, says) = match query {
            "" => ("Search the site", "Type a few words above and press Enter.".to_owned()),
            query => (
                "Nothing found",
                format!("No {sought} match \"{query}\". Try fewer or other words."),
            ),
        };
        return page.child(Empty::new("nothing", title).description(says));
    }
    let channels = channels.map(|channels| {
        let rows = channels.into_iter().map(|channel| {
            let (followers, count) = (short(channel.followers), plural(channel.videos().count(), "video"));
            let says = format!("{}, {followers} followers, {count}", channel.handle);
            app.channel(channel, hand).detail(SharedString::from(says))
        });
        Section::new("channels", "Channels").child(listed("channel-rows", rows.collect::<Vec<_>>()))
    });
    let videos = videos.map(|videos| {
        let cards = videos.into_iter().map(|video| {
            let stands = Stands {
                beside: true,
                ..Stands::default()
            };
            app.card(video, stands, hand)
        });
        Section::new("videos", "Videos").child(listed("video-rows", cards.collect::<Vec<_>>()))
    });
    page.child(col().w_full().gap(px(24.0)).children(channels).children(videos))
}
