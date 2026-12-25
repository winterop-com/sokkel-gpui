//! Every playlist as a card, the one changed last first, and New to make one.

use gpui::{AnyElement, App, ClickEvent, Window, prelude::*};
use sokkel_gpui::{Button, ControlSize, MenuItem, PageHeader, icons};
use sokkel_gpui_media::{Artwork, MediaCard, MediaGrid};

use crate::app::{Hand, Music};
use crate::catalog::{length_of_songs, minutes};
use crate::data::{Playlist, Source};
use crate::dialogs::Asked;
use crate::player::Start;
use crate::songs::{nothing, songs_word};

/// Plays a playlist's songs in its order, or shuffled.
pub fn plays(playlist: &Playlist, start: Start, hand: &Hand) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let songs: Vec<_> = playlist.entries.iter().map(|entry| entry.song.clone()).collect();
    let source = Source::new(&playlist.name, playlist.path());
    hand.press(move |app, _, cx| app.play_songs(&songs, source.clone(), start, cx))
}

/// How many songs a playlist has and how long they are.
pub fn line_of(app: &Music, playlist: &Playlist) -> String {
    let songs: Vec<_> = app.library.listed(playlist).into_iter().map(|(_, song)| song).collect();
    if songs.is_empty() {
        return "No songs yet".to_owned();
    }
    format!("{}, {}", songs_word(songs.len()), minutes(length_of_songs(&songs)))
}

/// The items to rename a playlist and, after a rule, to delete it.
pub fn change_items(playlist: &Playlist, hand: &Hand) -> [MenuItem; 3] {
    let ask = |asked: Asked| hand.press(move |app, _, _| app.asked = Some(asked.clone()));
    [
        MenuItem::action("Rename", ask(Asked::Rename(playlist.id.clone())))
            .icon(icons::PENCIL)
            .into(),
        MenuItem::Separator,
        MenuItem::action("Delete", ask(Asked::Delete(playlist.id.clone())))
            .icon(icons::TRASH_2)
            .destructive()
            .into(),
    ]
}

fn card(app: &Music, playlist: &Playlist, hand: &Hand) -> MediaCard {
    let (path, empty) = (playlist.path(), playlist.entries.is_empty());
    let source = app.player.source.as_ref();
    let here = source.is_some_and(|source| source.path.as_ref() == Some(&path));
    let go = hand.go(path);
    let shuffle = MenuItem::action("Shuffle", plays(playlist, Start::Shuffled, hand))
        .icon(icons::SHUFFLE)
        .disabled(empty);
    let card = MediaCard::new(playlist.id.clone(), playlist.name.clone())
        .subtitle(line_of(app, playlist))
        .cover(Artwork::new(&format!("playlist:{}", playlist.id)))
        .playing(app.player.playing && here)
        .on_open(move |_, window, cx| go(window, cx))
        .menu([shuffle.into()].into_iter().chain(change_items(playlist, hand)));
    if empty {
        card
    } else {
        // in its own order unless the player shuffles
        card.on_play(plays(playlist, Start::At(0), hand))
    }
}

pub fn draw(app: &Music, hand: &Hand) -> Vec<AnyElement> {
    let mut rows: Vec<_> = app.library.playlists.iter().collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.updated));
    let ask = || hand.act(|app, _, _| app.asked = Some(Asked::new_playlist()));
    let new = ask();
    let header = PageHeader::new("header", "Playlists")
        .count(format!("{} playlists", rows.len()))
        .action(
            Button::new("new", "New")
                .size(ControlSize::Sm)
                .icon(icons::PLUS)
                .on_click(move |_, window, cx| new(window, cx)),
        );
    let list = match rows.is_empty() {
        true => {
            let says = "Make one here, or add an album or a song to one from its menu.";
            let make: Box<dyn Fn(&mut Window, &mut App)> = Box::new(ask());
            nothing(
                icons::LIST_MUSIC,
                "No playlists yet",
                says,
                Some(("New playlist", make)),
            )
            .into_any_element()
        }
        false => {
            let cards = rows.into_iter().map(|playlist| card(app, playlist, hand));
            MediaGrid::new("playlists", cards).label("Playlists").into_any_element()
        }
    };
    vec![header.into_any_element(), list]
}
