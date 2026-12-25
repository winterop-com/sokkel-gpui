//! Every song in the library, filtered and ordered, played from the one pressed through the rest.

use std::sync::OnceLock;

use gpui::{AnyElement, App, SharedString, prelude::*};
use sokkel_gpui::{PageHeader, icons};
use tidevann_shared::order::locale_compare;

use super::{clears, filters, shuffle_button, typed};
use crate::app::{Hand, Music};
use crate::catalog::{Song, album_by_id, artist_name, length_of_songs, minutes, songs};
use crate::data::Source;
use crate::player::Start;
use crate::songs::{Lead, ids, nothing, song_list};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrackOrder {
    #[default]
    Artist,
    Title,
    Album,
    Longest,
}

const ORDERS: [(TrackOrder, &str); 4] = [
    (TrackOrder::Artist, "Artist"),
    (TrackOrder::Title, "Title"),
    (TrackOrder::Album, "Album"),
    (TrackOrder::Longest, "Longest"),
];

fn album_title(song: &Song) -> &'static str {
    album_by_id(&song.album).map_or("", |album| album.title.as_str())
}

/// Every song in an order. Sorting by the rules of the language takes longer than a frame has, so
/// each order is made once.
fn sorted(order: TrackOrder) -> &'static [&'static Song] {
    static SORTED: [OnceLock<Vec<&'static Song>>; ORDERS.len()] = [const { OnceLock::new() }; ORDERS.len()];
    SORTED[order as usize].get_or_init(|| {
        let mut all: Vec<_> = songs().iter().collect();
        all.sort_by(|a, b| {
            let title = || locale_compare(&a.title, &b.title, false);
            match order {
                TrackOrder::Title => title(),
                TrackOrder::Longest => b.duration.total_cmp(&a.duration),
                TrackOrder::Album => locale_compare(album_title(a), album_title(b), false)
                    .then_with(|| (a.disc, a.number).cmp(&(b.disc, b.number))),
                TrackOrder::Artist => {
                    locale_compare(&artist_name(&a.artist), &artist_name(&b.artist), false).then_with(title)
                }
            }
        });
        all
    })
}

/// The songs whose names hold what is typed, in an order.
fn listed(words: &str, order: TrackOrder) -> Vec<&'static Song> {
    let names = |song: &Song| format!("{} {} {}", song.title, artist_name(&song.artist), album_title(song));
    sorted(order)
        .iter()
        .copied()
        .filter(|song| words.is_empty() || names(song).to_lowercase().contains(words))
        .collect()
}

pub fn draw(app: &Music, hand: &Hand, cx: &App) -> Vec<AnyElement> {
    let filter = &app.filters.tracks;
    let shown = listed(&typed(filter, cx), app.track_order);
    let words = filter.read(cx).value();
    let source = match words.trim() {
        "" => Source::new("Every song", "tracks"),
        words => Source::new(format!("Songs matching \u{201c}{words}\u{201d}"), "tracks"),
    };
    let ids = ids(shown.iter().copied());
    let shuffle = {
        let (ids, source) = (ids.clone(), source.clone());
        shuffle_button("Shuffle")
            .disabled(ids.is_empty())
            .on_click(hand.press(move |app, _, cx| app.play_songs(&ids, source.clone(), Start::Shuffled, cx)))
    };
    let list = match shown.is_empty() {
        true => {
            let says = format!("No song, artist or album in the library is called \u{201c}{words}\u{201d}.");
            nothing(icons::MUSIC_2, "No song matches", says, clears(filter)).into_any_element()
        }
        false => song_list(app, "tracks", &shown, Lead::CoverAndAlbum, source.clone(), hand)
            .on_play(hand.hear(move |app, id: &SharedString, _, cx| {
                if let Some(at) = ids.iter().position(|one| one == id) {
                    app.play_songs(&ids, source.clone(), Start::At(at), cx);
                }
            }))
            .into_any_element(),
    };
    let put = |app: &mut Music, order| app.track_order = order;
    let length = minutes(length_of_songs(songs()));
    vec![
        PageHeader::new("header", "Tracks")
            .count(format!("{} songs, {length}", songs().len()))
            .into_any_element(),
        filters(filter, &ORDERS, app.track_order, put, Some(shuffle), hand).into_any_element(),
        list,
    ]
}
