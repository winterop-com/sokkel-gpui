//! Everything in the library that answers a search, the songs played as a list.

use gpui::{AnyElement, prelude::*};
use sokkel_gpui::{PageHeader, Section, icons};
use sokkel_gpui_media::MediaGrid;

use crate::app::{Hand, Music};
use crate::data::Source;
use crate::search::find;
use crate::songs::{Lead, album_card, artist_card, nothing, song_list};

pub fn draw(app: &Music, query: &str, hand: &Hand) -> Vec<AnyElement> {
    let found = find(query);
    let total = found.artists.len() + found.albums.len() + found.songs.len();
    let quoted = format!("\u{201c}{query}\u{201d}");
    let header = PageHeader::new("header", quoted.clone()).count(format!("{total} found"));
    let mut page = vec![header.into_any_element()];
    if total == 0 {
        let says = format!("No artist, album or song in the library is called {quoted}.");
        page.push(nothing(icons::SEARCH, "Nothing answers to that", says, None).into_any_element());
    }
    let section =
        |id: &'static str, title: &'static str, count: usize| Section::new(id, title).flat().meta(count.to_string());
    if !found.artists.is_empty() {
        let cards = found.artists.iter().map(|artist| artist_card(app, artist, hand));
        let grid = MediaGrid::new("artists", cards).label("Artists found");
        let count = found.artists.len();
        page.push(section("artists", "Artists", count).child(grid).into_any_element());
    }
    if !found.albums.is_empty() {
        let cards = found.albums.iter().map(|album| album_card(app, album, None, hand));
        let grid = MediaGrid::new("albums", cards).label("Albums found");
        let count = found.albums.len();
        page.push(section("albums", "Albums", count).child(grid).into_any_element());
    }
    if !found.songs.is_empty() {
        let source = Source::new(format!("Songs matching {quoted}"), format!("search/{query}"));
        let list = song_list(app, "songs", &found.songs, Lead::CoverAndAlbum, source, hand);
        let count = found.songs.len();
        page.push(section("songs", "Songs", count).child(list).into_any_element());
    }
    page
}
