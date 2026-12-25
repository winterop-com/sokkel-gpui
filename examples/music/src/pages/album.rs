//! One album: its header with Download, the star, Add to playlist and More; its cover with Play and
//! Shuffle beside its songs; and more by the artist under them.

use gpui::{AnyElement, Context, IntoElement, Window, div, prelude::*, px};
use sokkel_gpui::parts::own_width;
use sokkel_gpui::{
    ButtonVariant, ControlSize, DownloadButton, DownloadProgress, DownloadState, MetaLine, PageHeader, PaintExt,
    Section, StarButton, TextLink, col, icons, row, sticky, tokens,
};
use sokkel_gpui_media::{Artwork, MediaGrid};

use super::{leads, play_button, shuffle_button};
use crate::app::{Hand, Music};
use crate::catalog::{
    Album, album_by_id, albums_of_artist, artist_name, format_bytes, length_of_songs, minutes, songs_of_album,
};
use crate::data::{FavoriteKind, Source};
use crate::player::Start;
use crate::songs::{
    Lead, album_card, album_menu, download, ids, more_menu, nothing, playlist_menu, plays_album, song_list, star,
};

/// The page's widths from which the cover stands beside the songs, and from which it is large.
const BESIDE_FROM: f32 = 672.0;
const LARGE_FROM: f32 = 896.0;

fn download_button(app: &Music, album: &Album, hand: &Hand) -> DownloadButton {
    let row = app.library.download_of(&album.id);
    let state = match row {
        None => DownloadState::Idle,
        Some(row) if row.kept() => DownloadState::Kept,
        Some(row) => DownloadState::Running(DownloadProgress::Parts {
            count: row.done,
            total: row.total,
        }),
    };
    let detail = row
        .filter(|row| row.kept())
        .map(|row| format!("On this device, {}", format_bytes(row.bytes)).into());
    let fetch = album.id.clone();
    let remove = || {
        let id = album.id.clone();
        hand.press(move |app, _, _| app.library.remove_download(&id))
    };
    DownloadButton::new("download", state)
        .compact_on_phone()
        .size(ControlSize::Sm)
        .kept_detail(detail)
        .on_download(hand.press(move |app, _, cx| download(app, &fetch, cx)))
        .on_cancel(remove())
        .on_remove(remove())
}

pub fn draw(app: &Music, id: &str, hand: &Hand, window: &mut Window, cx: &mut Context<Music>) -> Vec<AnyElement> {
    let Some(album) = album_by_id(id) else {
        let says = "It may have been taken out of the library.";
        let out = leads("Go to the albums", "albums", hand);
        return vec![nothing(icons::DISC_3, "No such album", says, out).into_any_element()];
    };
    let t = tokens(window, cx);
    let (width, ruler) = own_width("album", window, cx);
    let width = width.map_or(LARGE_FROM, f32::from);
    let beside = width >= BESIDE_FROM;

    let songs = songs_of_album(id);
    let artist = artist_name(&album.artist);
    let here = app.song().is_some_and(|song| song.album == album.id);
    let length = minutes(length_of_songs(songs.iter().copied()));
    let to_artist = hand.go(format!("artists/{}", album.artist));
    let to_artist = TextLink::new("artist", artist.clone()).on_click(move |_, window, cx| to_artist(window, cx));
    let meta = MetaLine::new()
        .item(to_artist)
        .item(album.year.to_string())
        .item(format!("{} songs, {length}", songs.len()));
    let what = format!("{}, {} songs", album.title, songs.len());
    let songs_ids = ids(songs.iter().copied());
    let starred = app.library.starred(FavoriteKind::Album, id);
    let header = PageHeader::new("header", album.title.clone())
        .on_back(hand.press(|app, _, _| app.back()))
        .meta(meta)
        .action(download_button(app, album, hand))
        .action(
            StarButton::new("star", starred)
                .variant(ButtonVariant::Outline)
                .on_change(star(FavoriteKind::Album, album.id.clone(), hand)),
        )
        .action(playlist_menu(app, songs_ids, what, hand))
        .action(more_menu(
            "more",
            "More",
            ButtonVariant::Outline,
            album_menu(app, album, true, hand),
        ));

    let play = if here && app.player.playing {
        play_button("Pause").on_click(hand.press(|app, _, cx| app.set_playing(false, cx)))
    } else if here {
        play_button("Resume").on_click(hand.press(|app, _, cx| app.set_playing(true, cx)))
    } else {
        play_button("Play").on_click(plays_album(album, Start::InOrder(0), hand))
    };
    let shuffle = shuffle_button("Shuffle").on_click(plays_album(album, Start::Shuffled, hand));
    let side = match (beside, width >= LARGE_FROM) {
        (false, _) => px(128.0),
        (true, false) => px(176.0),
        (true, true) => px(240.0),
    };
    let cover = div()
        .size(side)
        .flex_none()
        .corner(&t, "surface")
        .elevation(&t, "xs")
        .child(Artwork::of(album.cover).rounded(t.radius("surface")).framed());
    let presses = row().gap(px(8.0)).child(play).child(shuffle);

    let source = Source::new(&album.title, format!("albums/{id}"));
    let list = song_list(app, "songs", &songs, Lead::Number, source, hand);
    let others = albums_of_artist(&album.artist);
    let others: Vec<_> = others.into_iter().filter(|other| other.id != album.id).collect();
    let more = (!others.is_empty()).then(|| {
        let title = format!("More by {artist}");
        let cards = others
            .into_iter()
            .map(|other| album_card(app, other, Some(other.year.to_string()), hand));
        Section::new("more-by", title.clone())
            .flat()
            .child(MediaGrid::new("others", cards).label(title))
    });
    let lists = col().flex_1().min_w_0().gap(px(24.0)).child(list).children(more);
    let body = match beside {
        // the cover stays in view while its songs scroll by
        true => row().items_stretch().gap(px(24.0)).child(
            div()
                .relative()
                .flex_none()
                .w(side)
                .child(sticky(col().gap(px(16.0)).child(cover).child(presses))),
        ),
        false => col()
            .gap(px(24.0))
            .child(row().items_end().flex_wrap().gap(px(16.0)).child(cover).child(presses)),
    };
    vec![
        header.into_any_element(),
        body.relative().w_full().child(lists).child(ruler).into_any_element(),
    ]
}
