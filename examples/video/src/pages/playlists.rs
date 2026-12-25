//! The viewer's playlists, Watch later first, and the field that makes a new one.

use std::cmp::Reverse;

use gpui::{Div, SharedString, prelude::*};
use sokkel_gpui::{MenuItem, PageHeader, Toast, Toolbar, icons, now};
use sokkel_gpui_media::{Artwork, MediaCard, MediaGrid};
use tidevann_shared::Demo as _;

use crate::app::{Hand, VideoSite};
use crate::data::{DAY, Playlist};
use crate::dialogs::new_list;
use crate::format::{days_ago, plural};
use crate::parts::page;

/// A playlist as a card: its first video's still, how many videos it has and when it last changed.
pub fn card(app: &VideoSite, list: &Playlist, now: i64, hand: &Hand) -> MediaCard {
    let first = list.first();
    let id = SharedString::from(list.id.clone());
    let play = hand.act({
        let id = id.clone();
        move |app, _, _| {
            if let Some(first) = first {
                app.watch(first, Some(&id));
            }
        }
    });
    let mut menu: Vec<MenuItem> = vec![
        MenuItem::action("Play all", {
            let play = play.clone();
            move |_, window, cx| play(window, cx)
        })
        .icon(icons::PLAY)
        .disabled(first.is_none())
        .into(),
    ];
    if !list.is_later() {
        let id = id.clone();
        menu.push(
            MenuItem::action(
                "Delete",
                hand.press(move |app, window, cx| app.delete_list(&id, window, cx)),
            )
            .icon(icons::TRASH_2)
            .destructive()
            .into(),
        );
    }
    let count = list.videos.len();
    let changed = days_ago((now - list.updated).div_euclid(DAY));
    let path = match list.is_later() {
        true => "later".to_owned(),
        false => format!("playlist/{id}"),
    };
    let cover = first.map_or_else(|| Artwork::new(&list.id).wide(), |video| app.still(video));
    let card = MediaCard::new(id, list.name.clone())
        .wide()
        .subtitle(format!("{}, updated {changed}", plural(count, "video")))
        .cover(cover)
        .badge(count.to_string())
        .menu(menu)
        .on_open(hand.press(move |app, _, _| app.go(&path)));
    match first {
        Some(_) => card.on_play(move |_, window, cx| play(window, cx)),
        None => card,
    }
}

pub fn draw(app: &VideoSite, at: i64, hand: &Hand) -> Div {
    let add = new_list(app, &app.open.new_list, hand, {
        let hand = hand.clone();
        move |app, name, window, cx| {
            if let Some(list) = app.keeps.new_list(name, None, now(cx)) {
                let open = hand.press(move |app, _, _| app.go(&format!("playlist/{}", list.id)));
                Toast::new(format!("{} made", list.name))
                    .action("Open", open)
                    .show(window, cx);
            }
        }
    });
    let lists = app.keeps.lists_by(|list| Reverse(list.updated));
    let cards = lists.into_iter().map(|list| card(app, list, at, hand));
    page()
        .child(PageHeader::new("header", "Playlists").count(plural(app.keeps.own_lists().count(), "playlist")))
        .child(Toolbar::new("bar", []).search(add))
        .child(
            MediaGrid::new("lists", cards.collect::<Vec<_>>())
                .wide()
                .label("Playlists"),
        )
}
