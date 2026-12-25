//! What the listener starred, newest first: songs, played from here as a list, albums and artists.

use gpui::{AnyElement, prelude::*};
use sokkel_gpui::{PageHeader, Section, icons};
use sokkel_gpui_media::MediaGrid;

use super::{leads, play_button, shuffle_button};
use crate::app::{Hand, Music};
use crate::catalog::{Song, album_by_id, artist_by_id};
use crate::data::{FavoriteKind, Source};
use crate::player::Start;
use crate::songs::{Lead, album_card, artist_card, ids, nothing, song_list};

pub fn draw(app: &Music, hand: &Hand) -> Vec<AnyElement> {
    let of = |kind| {
        let rows = app.library.favorites.iter();
        rows.filter(move |row| row.kind == kind).map(|row| &row.of)
    };
    let songs: Vec<Song> = of(FavoriteKind::Song).filter_map(|id| app.library.song(id)).collect();
    let albums: Vec<_> = of(FavoriteKind::Album).filter_map(|id| album_by_id(id)).collect();
    let artists: Vec<_> = of(FavoriteKind::Artist).filter_map(|id| artist_by_id(id)).collect();
    let source = Source::new("Favorites", "favorites");
    let plays = |start| {
        let (ids, source) = (ids(&songs), source.clone());
        hand.press(move |app, _, cx| app.play_songs(&ids, source.clone(), start, cx))
    };
    let mut header = PageHeader::new("header", "Favorites").count(format!(
        "{} songs, {} albums, {} artists",
        songs.len(),
        albums.len(),
        artists.len()
    ));
    if !songs.is_empty() {
        header = header
            .action(shuffle_button("Shuffle").on_click(plays(Start::Shuffled)))
            .action(play_button("Play").on_click(plays(Start::InOrder(0))));
    }
    let mut page = vec![header.into_any_element()];
    if songs.is_empty() && albums.is_empty() && artists.is_empty() {
        let says = "Star a song, an album or an artist and it is kept here.";
        let out = leads("Browse the albums", "albums", hand);
        page.push(nothing(icons::STAR, "Nothing starred yet", says, out).into_any_element());
    }
    let section =
        |id: &'static str, title: &'static str, count: usize| Section::new(id, title).flat().meta(count.to_string());
    if !songs.is_empty() {
        let songs: Vec<&Song> = songs.iter().collect();
        let list = song_list(app, "songs", &songs, Lead::CoverAndAlbum, source, hand);
        page.push(section("songs", "Songs", songs.len()).child(list).into_any_element());
    }
    if !albums.is_empty() {
        let cards = albums.iter().map(|album| album_card(app, album, None, hand));
        let grid = MediaGrid::new("albums", cards).label("Favorite albums");
        page.push(section("albums", "Albums", albums.len()).child(grid).into_any_element());
    }
    if !artists.is_empty() {
        let cards = artists.iter().map(|artist| artist_card(app, artist, hand));
        let grid = MediaGrid::new("artists", cards).label("Favorite artists");
        page.push(
            section("artists", "Artists", artists.len())
                .child(grid)
                .into_any_element(),
        );
    }
    page
}
