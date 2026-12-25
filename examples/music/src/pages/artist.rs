//! One artist: who they are, everything by them played or shuffled, the songs played most, and
//! their albums.

use gpui::{AnyElement, prelude::*};
use sokkel_gpui::{Button, ButtonVariant, ControlSize, MetaLine, PageHeader, Section, StarButton, icons};
use sokkel_gpui_media::MediaGrid;

use super::{leads, play_button, shuffle_button};
use crate::app::{Hand, Music};
use crate::catalog::{StationKind, albums_of_artist, artist_by_id, length_of_songs, minutes, songs_of_artist};
use crate::data::{FavoriteKind, Source};
use crate::player::Start;
use crate::songs::{Lead, album_card, albums_word, nothing, plays_artist, song_list, star};

/// How many of an artist's songs are listed as the most played.
const TOP: usize = 5;

pub fn draw(app: &Music, id: &str, hand: &Hand) -> Vec<AnyElement> {
    let Some(artist) = artist_by_id(id) else {
        let says = "They may have been taken out of the library.";
        let out = leads("Go to the artists", "artists", hand);
        return vec![nothing(icons::MIC_VOCAL, "No such artist", says, out).into_any_element()];
    };
    let (albums, songs) = (albums_of_artist(id), songs_of_artist(id));
    let mut top = songs.clone();
    let plays = |song: &str| app.library.history.iter().filter(|row| row.song == song).count();
    top.sort_by(|a, b| {
        let most = plays(&b.id).cmp(&plays(&a.id));
        most.then(a.number.cmp(&b.number))
    });
    top.truncate(TOP);

    let length = minutes(length_of_songs(songs.iter().copied()));
    let meta = MetaLine::new()
        .item(artist.style.name())
        .item(albums_word(albums.len()))
        .item(format!("{} songs, {length}", songs.len()));
    let starred = app.library.starred(FavoriteKind::Artist, id);
    let of = artist.id.clone();
    let radio = Button::new("radio", "Radio")
        .size(ControlSize::Sm)
        .outline()
        .icon(icons::RADIO)
        .on_click(hand.press(move |app, _, cx| app.start_radio(StationKind::Artist, &of, cx)));
    let header = PageHeader::new("header", artist.name.clone())
        .on_back(hand.press(|app, _, _| app.back()))
        .description(artist.about)
        .meta(meta)
        .action(
            StarButton::new("star", starred)
                .variant(ButtonVariant::Outline)
                .on_change(star(FavoriteKind::Artist, artist.id.clone(), hand)),
        )
        .action(radio)
        .action(shuffle_button("Shuffle").on_click(plays_artist(artist, Start::Shuffled, hand)))
        .action(play_button("Play").on_click(plays_artist(artist, Start::InOrder(0), hand)));
    let source = Source::new(&artist.name, format!("artists/{id}"));
    let cards = albums
        .iter()
        .map(|album| album_card(app, album, Some(album.year.to_string()), hand));
    vec![
        header.into_any_element(),
        Section::new("most-played", "Most played")
            .flat()
            .child(song_list(app, "top", &top, Lead::CoverAndAlbum, source, hand))
            .into_any_element(),
        Section::new("albums", "Albums")
            .flat()
            .meta(albums.len().to_string())
            .child(MediaGrid::new("grid", cards).label(format!("Albums by {}", artist.name)))
            .into_any_element(),
    ]
}
