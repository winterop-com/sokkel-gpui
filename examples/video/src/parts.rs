//! What several pages draw: a video's card, a channel's row, a list of cards, and pages that hold
//! nothing.

use gpui::{Div, IntoElement, SharedString, prelude::*, px};
use sokkel_gpui::{Button, ControlSize, Empty, MenuAction, MenuItem, col, icons};
use sokkel_gpui_media::{Artwork, ChannelRow, MediaCard, MediaGrid};
use tidevann_shared::Demo as _;

use crate::app::{Hand, VideoSite};
use crate::catalog::{Channel, Video};
use crate::dialogs::Sharing;
use crate::format::{clock_of, days_ago, views_of};

/// How a video's card stands on a page.
#[derive(Default)]
pub struct Stands<'a> {
    /// Beside its picture, as in a list, not under it.
    pub beside: bool,
    /// Without its channel, as on the channel's own page.
    pub bare: bool,
    /// Inside a playlist, which then plays in order.
    pub list: Option<&'a str>,
    /// It is the one that plays.
    pub playing: bool,
    /// More entries for its menu.
    pub more: Vec<MenuItem>,
}

impl VideoSite {
    pub fn still(&self, video: &'static Video) -> Artwork {
        Artwork::picture(self.stills.of(video)).wide()
    }

    /// A video: its still, how far the viewer got, its channel, views and age, and its menu.
    pub fn card(&self, video: &'static Video, stands: Stands, hand: &Hand) -> MediaCard {
        let channel = video.channel().name;
        let facts = format!("{} \u{b7} {}", views_of(self.keeps.views(video)), days_ago(video.days));
        let says = match (stands.bare, stands.beside) {
            (true, _) => facts,
            (false, true) => format!("{channel}\n{facts}"),
            (false, false) => format!("{channel} \u{b7} {facts}"),
        };
        let list = stands.list.map(str::to_owned);
        let card = MediaCard::new(video.id, video.title)
            .wide()
            .subtitle(says)
            .cover(self.still(video))
            .badge(clock_of(video.duration))
            .playing(stands.playing)
            .menu(self.entries(video, stands.more, hand))
            .on_open(hand.press(move |app, _, _| app.watch(video, list.as_deref())));
        let card = if stands.beside { card.beside() } else { card };
        match self.keeps.progress(video) {
            Some(share) => card.progress(share as f32),
            None => card,
        }
    }

    fn entries(&self, video: &'static Video, more: Vec<MenuItem>, hand: &Hand) -> Vec<MenuItem> {
        let saved = self.keeps.later().is_some_and(|list| list.holds(video));
        let later = if saved {
            "Remove from Watch later"
        } else {
            "Save to Watch later"
        };
        let channel = video.channel();
        let mut entries: Vec<MenuItem> = vec![
            MenuItem::action(
                later,
                hand.press(move |app, window, cx| app.toggle_later(video, window, cx)),
            )
            .icon(icons::CLOCK)
            .into(),
            MenuItem::action(
                "Save to playlist",
                hand.press(move |app, _, _| app.saving = Some(video)),
            )
            .icon(icons::LIST_PLUS)
            .into(),
            MenuItem::action(
                "Share",
                hand.press(move |app, _, _| app.sharing = Some(Sharing::of(video, None))),
            )
            .icon(icons::SHARE_2)
            .into(),
            MenuItem::action(
                format!("Go to {}", channel.name),
                hand.press(move |app, _, _| app.go(&format!("channel/{}", channel.id))),
            )
            .icon(icons::USER)
            .into(),
        ];
        if !more.is_empty() {
            entries.push(MenuItem::Separator);
            entries.extend(more);
        }
        entries
    }

    /// Videos in as many columns as fit.
    pub fn grid(
        &self,
        label: &'static str,
        videos: impl IntoIterator<Item = &'static Video>,
        hand: &Hand,
    ) -> MediaGrid {
        let cards = videos
            .into_iter()
            .map(|video| self.card(video, Stands::default(), hand));
        MediaGrid::new(label, cards.collect::<Vec<_>>()).wide().label(label)
    }

    /// A channel with Follow; its name opens its page.
    pub fn channel(&self, channel: &'static Channel, hand: &Hand) -> ChannelRow {
        ChannelRow::new(channel.id, channel.name)
            .color(channel.color)
            .following(self.keeps.follows(channel))
            .on_open(hand.press(move |app, _, _| app.go(&format!("channel/{}", channel.id))))
            .on_follow(hand.hear(|app, on: &bool, window, cx| app.follow(channel, *on, window, cx)))
    }
}

/// Cards under each other, each beside its picture.
pub fn listed(id: &'static str, cards: impl IntoIterator<Item = impl IntoElement>) -> impl IntoElement {
    col().id(id).w_full().gap(px(12.0)).children(cards)
}

/// A menu entry that takes a video out of a list.
pub fn removes(
    label: impl Into<SharedString>,
    hand: &Hand,
    remove: impl Fn(&mut VideoSite, &mut gpui::Window, &mut gpui::Context<VideoSite>) + 'static,
) -> MenuAction {
    MenuItem::action(label, hand.press(remove))
        .icon(icons::TRASH_2)
        .destructive()
}

/// The page's parts under each other.
pub fn page() -> Div {
    col().w_full().min_w_0().gap(px(16.0))
}

/// An address that leads nowhere: `what` is what is not there.
pub fn nowhere(what: &str, address: &str, hand: &Hand) -> Empty {
    let home = Button::new("home", "Go home")
        .outline()
        .size(ControlSize::Sm)
        .on_click(hand.press(move |app, _, _| app.go("")));
    let says = match what {
        "video" => "There is no video at this address. It may have been taken down.".into(),
        _ => format!("There is no {what} at #/{address}. It may have been removed."),
    };
    Empty::new("nowhere", format!("No such {what}"))
        .description(says)
        .action(home)
}
