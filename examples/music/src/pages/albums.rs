//! Every album as covers, filtered by what is typed and in the order chosen, kept between starts.

use gpui::{AnyElement, App, prelude::*};
use sokkel_gpui::{PageHeader, icons};
use sokkel_gpui_media::MediaGrid;
use tidevann_shared::order::locale_compare;

use super::{clears, filters, shuffle_button, typed};
use crate::app::{Hand, Music};
use crate::catalog::{albums, artist_name, songs};
use crate::data::{AlbumOrder, Source};
use crate::player::Start;
use crate::songs::{album_card, ids, nothing};

const ORDERS: [(AlbumOrder, &str); 4] = [
    (AlbumOrder::Recent, "Recent"),
    (AlbumOrder::Title, "Title"),
    (AlbumOrder::Artist, "Artist"),
    (AlbumOrder::Year, "Year"),
];

pub fn draw(app: &Music, hand: &Hand, cx: &App) -> Vec<AnyElement> {
    let (filter, order) = (&app.filters.albums, app.library.settings.album_order);
    let words = typed(filter, cx);
    let mut shown: Vec<_> = albums()
        .iter()
        .filter(|album| {
            let names = format!("{} {}", album.title, artist_name(&album.artist));
            names.to_lowercase().contains(&words)
        })
        .collect();
    shown.sort_by(|a, b| {
        let title = || locale_compare(&a.title, &b.title, false);
        let newest = b.year.cmp(&a.year);
        match order {
            AlbumOrder::Recent => newest.then_with(title),
            AlbumOrder::Title => title(),
            AlbumOrder::Artist => locale_compare(&artist_name(&a.artist), &artist_name(&b.artist), false).then(newest),
            AlbumOrder::Year => newest.reverse().then_with(title),
        }
    });
    let shuffle = shuffle_button("Shuffle all").on_click(hand.press(|app, _, cx| {
        app.play_songs(&ids(songs()), Source::new("Every song", "tracks"), Start::Shuffled, cx);
    }));
    let put = |app: &mut Music, order| app.library.settings.album_order = order;
    let grid = match shown.is_empty() {
        true => {
            let says = format!(
                "Nothing in the library is called \u{201c}{}\u{201d}.",
                filter.read(cx).value()
            );
            nothing(icons::DISC_3, "No album matches", says, clears(filter)).into_any_element()
        }
        false => {
            let cards = shown.into_iter().map(|album| album_card(app, album, None, hand));
            MediaGrid::new("albums", cards).label("Albums").into_any_element()
        }
    };
    vec![
        PageHeader::new("header", "Albums")
            .count(format!("{} albums", albums().len()))
            .into_any_element(),
        filters(filter, &ORDERS, order, put, Some(shuffle), hand).into_any_element(),
        grid,
    ]
}
