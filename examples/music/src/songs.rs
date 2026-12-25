//! What songs, albums and artists look like in a list or a grid, and the menus they carry.

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, IntoElement, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    Align, Button, ButtonVariant, ControlSize, DragData, Empty, Icon, IconButton, Menu, MenuItem, StarButton, Toast,
    ToastKind, icons, row,
};
use sokkel_gpui_media::{Artwork, MediaCard, QueueWhere, Track, TrackList};

use crate::app::{Hand, Music};
use crate::catalog::{
    Album, Artist, Song, StationKind, album_of, albums_of_artist, artist_name, songs_of_album, songs_of_artist,
};
use crate::data::{FavoriteKind, Source};
use crate::dialogs::Asked;
use crate::player::Start;

/// How long a word about the queue or a playlist stands.
const TOLD: Duration = Duration::from_millis(2500);

const MENU_WIDTH: f32 = 208.0;

/// What a row of songs is dragged as: from a page, from the queue, and from a playlist, whose rows
/// only it puts in order. A row's id is its song's, then its own mark after a `~`.
pub const SONG: &str = "song";
pub const QUEUED: &str = "queued-song";
pub const LISTED: &str = "playlist-song";

/// The song a drag holds, if it holds one.
pub fn song_dragged(drag: &DragData) -> Option<&str> {
    let songs = [SONG, QUEUED, LISTED].contains(&&*drag.kind);
    drag.id.split('~').next().filter(|_| songs)
}

pub fn songs_word(count: usize) -> String {
    format!("{count} {}", if count == 1 { "song" } else { "songs" })
}

pub fn albums_word(count: usize) -> String {
    format!("{count} {}", if count == 1 { "album" } else { "albums" })
}

pub fn ids<'a>(songs: impl IntoIterator<Item = &'a Song>) -> Vec<SharedString> {
    songs.into_iter().map(|song| song.id.clone()).collect()
}

/// What stands before a song's title in a list.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lead {
    /// Its number on its album, whose page the list is on.
    Number,
    Cover,
    /// Its cover, and its album's name in a column of its own.
    CoverAndAlbum,
}

/// A song as a list's row, under a key of its own where a song may stand twice.
pub fn track(app: &Music, key: SharedString, song: &Song, lead: Lead) -> Track {
    let track = Track::new(key, song.title.clone(), song.duration);
    if lead == Lead::Number {
        let track = track.number(song.number).disc(song.disc);
        return match song.with {
            Some(guest) => track.subtitle(format!("with {guest}")),
            None => track,
        };
    }
    let album = album_of(song, app.made());
    let track = track.subtitle(song.by()).artwork(Artwork::of(album.cover));
    if lead == Lead::CoverAndAlbum {
        track.meta(album.title)
    } else {
        track
    }
}

/// A list of songs that plays as one from the row pressed; a press on the song playing pauses it.
pub fn song_list(app: &Music, id: &'static str, songs: &[&Song], lead: Lead, source: Source, hand: &Hand) -> TrackList {
    let rows: Rc<[Track]> = songs
        .iter()
        .map(|song| track(app, song.id.clone(), song, lead))
        .collect();
    let ids = ids(songs.iter().copied());
    let actions = hand.clone();
    TrackList::new(id, rows)
        .current(app.song().map(|song| song.id))
        .playing(app.player.playing)
        .drag(SONG)
        .on_play(hand.hear(move |app, id: &SharedString, _, cx| {
            if app.song().is_some_and(|song| song.id == *id) {
                app.set_playing(!app.player.playing, cx);
            } else if let Some(at) = ids.iter().position(|one| one == id) {
                app.play_songs(&ids, source.clone(), Start::At(at), cx);
            }
        }))
        .actions(move |track, _, cx| {
            let on_album = lead != Lead::Number;
            song_actions(track.id.clone(), &track.id, on_album, None, &actions, cx)
        })
}

/// A song row's own controls: its star and its menu, which ends in taking it off a playlist where
/// `off` names the playlist it is on.
pub fn song_actions(
    key: SharedString,
    song: &str,
    on_album: bool,
    off: Option<SharedString>,
    hand: &Hand,
    cx: &App,
) -> impl IntoElement + use<> {
    let id: SharedString = song.to_owned().into();
    let found = hand.read(cx, |app| {
        let song = app.library.song(&id)?;
        let mut items = song_menu(app, &song, on_album, hand);
        if let Some(playlist) = off {
            let key = key.clone();
            let remove = hand.press(move |app, _, cx| {
                app.library.remove_from_playlist(&playlist, &key, sokkel_gpui::now(cx));
            });
            items.push(MenuItem::Separator);
            let item = MenuItem::action("Remove from this playlist", remove);
            items.push(item.icon(icons::TRASH_2).destructive().into());
        }
        let starred = app.library.starred(FavoriteKind::Song, &id);
        Some((format!("More for {}", song.title), items, starred))
    });
    let more = found.flatten().map(|(label, items, starred)| {
        let star = StarButton::new("star", starred).on_change(star(FavoriteKind::Song, id, hand));
        (star, more_menu("more", label, ButtonVariant::Ghost, items))
    });
    let (star, more) = more.unzip();
    row().id(key).gap(px(2.0)).children(star).children(more)
}

/// Stars a thing, or takes its star off.
pub fn star(kind: FavoriteKind, id: SharedString, hand: &Hand) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
    hand.hear(move |app, on: &bool, _, _| app.library.star(kind, &id, *on))
}

/// A menu behind a button of three dots.
pub fn more_menu(
    id: &'static str,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    items: Vec<MenuItem>,
) -> Menu {
    let label = label.into();
    Menu::new(id, items)
        .align(Align::End)
        .min_width(px(MENU_WIDTH))
        .trigger(move |menu, _, cx| {
            IconButton::new(id, icons::ELLIPSIS, label)
                .tooltip("More")
                .variant(variant)
                .size(ControlSize::Sm)
                .menu(menu.is_open(cx))
                .on_click(menu.toggles())
        })
}

/// The button that opens an album's or a list's "Add to playlist" on its own.
pub fn playlist_menu(app: &Music, songs: Vec<SharedString>, what: String, hand: &Hand) -> Menu {
    Menu::new("add", playlist_items(app, songs, what, hand))
        .align(Align::End)
        .min_width(px(MENU_WIDTH))
        .trigger(|menu, _, cx| {
            Button::new("add", "Add to playlist")
                .size(ControlSize::Sm)
                .outline()
                .icon(icons::LIST_PLUS)
                .menu(menu.is_open(cx))
                .on_click(menu.toggles())
        })
}

/// Says what was done to the queue or a playlist.
fn tell(
    title: impl Into<SharedString>,
    kind: Option<ToastKind>,
    what: SharedString,
    window: &mut Window,
    cx: &mut App,
) {
    let toast = Toast::new(title).description(what).timeout(TOLD);
    match kind {
        Some(kind) => toast.kind(kind),
        None => toast,
    }
    .show(window, cx);
}

/// Puts songs in the queue and says so.
pub fn queues(
    songs: Vec<SharedString>,
    place: QueueWhere,
    what: SharedString,
    hand: &Hand,
) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
    hand.press(move |app, window, cx| {
        app.play(cx, |player, library, now| player.enqueue(library, &songs, place, now));
        let title = match place {
            QueueWhere::Next => "Playing next",
            QueueWhere::End => "Added to the queue",
        };
        tell(title, None, what.clone(), window, cx);
    })
}

/// Adds songs at a playlist's end and says so.
pub fn add_to_playlist(
    app: &mut Music,
    playlist: &str,
    songs: &[SharedString],
    what: SharedString,
    window: &mut Window,
    cx: &mut App,
) {
    app.library.add_to_playlist(playlist, songs, sokkel_gpui::now(cx));
    if let Some(playlist) = app.library.playlist(playlist) {
        let title = format!("Added to {}", playlist.name);
        tell(title, Some(ToastKind::Success), what, window, cx);
    }
}

/// A new playlist with the songs, then each playlist to add them to.
fn playlist_items(app: &Music, songs: Vec<SharedString>, what: String, hand: &Hand) -> Vec<MenuItem> {
    let what = SharedString::from(what);
    let make = {
        let (songs, what) = (songs.clone(), what.clone());
        hand.press(move |app, _, _| {
            app.asked = Some(Asked::New {
                songs: songs.clone(),
                what: what.clone(),
            });
        })
    };
    let mut items = vec![MenuItem::action("New playlist", make).icon(icons::PLUS).into()];
    if !app.library.playlists.is_empty() {
        items.push(MenuItem::Separator);
    }
    items.extend(app.library.playlists.iter().map(|playlist| {
        let (id, songs, what) = (playlist.id.clone(), songs.clone(), what.clone());
        let add = hand.press(move |app, window, cx| add_to_playlist(app, &id, &songs, what.clone(), window, cx));
        MenuItem::action(playlist.name.clone(), add)
            .icon(icons::LIST_MUSIC)
            .into()
    }));
    items
}

/// Play next, Add to queue and Add to playlist, as a song and an album offer them.
fn list_items(app: &Music, songs: Vec<SharedString>, title: &SharedString, what: String, hand: &Hand) -> [MenuItem; 3] {
    let queue = |place| queues(songs.clone(), place, title.clone(), hand);
    [
        MenuItem::action("Play next", queue(QueueWhere::Next))
            .icon(icons::LIST_START)
            .into(),
        MenuItem::action("Add to queue", queue(QueueWhere::End))
            .icon(icons::LIST_END)
            .into(),
        MenuItem::sub("Add to playlist", playlist_items(app, songs.clone(), what, hand))
            .icon(icons::LIST_PLUS)
            .min_width(px(MENU_WIDTH)),
    ]
}

fn to_artist(artist: &SharedString, hand: &Hand) -> MenuItem {
    let go = hand.go(format!("artists/{artist}"));
    MenuItem::action(format!("Go to {}", artist_name(artist)), move |_, window, cx| {
        go(window, cx)
    })
    .icon(icons::MIC_VOCAL)
    .into()
}

fn radio(kind: StationKind, of: SharedString, hand: &Hand) -> MenuItem {
    let start = hand.press(move |app, _, cx| app.start_radio(kind, &of, cx));
    MenuItem::action("Start radio", start).icon(icons::RADIO).into()
}

fn star_item(app: &Music, kind: FavoriteKind, id: &SharedString, hand: &Hand) -> MenuItem {
    let on = app.library.starred(kind, id);
    let id = id.clone();
    let turn = hand.press(move |app, _, _| app.library.star(kind, &id, !on));
    let label = if on {
        "Remove from favorites"
    } else {
        "Add to favorites"
    };
    MenuItem::action(label, turn).icon(icons::STAR).into()
}

/// What a song offers: the queue, a playlist, its album and artist, and a station from it.
fn song_menu(app: &Music, song: &Song, on_album: bool, hand: &Hand) -> Vec<MenuItem> {
    let title = song.title.to_string();
    let mut items = Vec::from(list_items(app, vec![song.id.clone()], &song.title, title, hand));
    items.push(MenuItem::Separator);
    if on_album && !song.of_radio() {
        let go = hand.go(format!("albums/{}", song.album));
        let item = MenuItem::action("Go to album", move |_, window, cx| go(window, cx));
        items.push(item.icon(icons::DISC_3).into());
    }
    items.push(to_artist(&song.artist, hand));
    if !song.of_radio() {
        items.push(radio(StationKind::Song, song.id.clone(), hand));
    }
    items
}

/// What an album offers; its own page has the star and the download beside the menu.
pub fn album_menu(app: &Music, album: &Album, on_page: bool, hand: &Hand) -> Vec<MenuItem> {
    let songs = ids(songs_of_album(&album.id));
    let what = format!("{}, {} songs", album.title, songs.len());
    let shuffle = plays_album(album, Start::Shuffled, hand);
    let mut items = vec![MenuItem::action("Shuffle", shuffle).icon(icons::SHUFFLE).into()];
    items.extend(list_items(app, songs, &album.title, what, hand));
    items.push(MenuItem::Separator);
    if !on_page {
        items.push(star_item(app, FavoriteKind::Album, &album.id, hand));
        if app.library.download_of(&album.id).is_none() {
            let id = album.id.clone();
            let fetch = hand.press(move |app, _, cx| download(app, &id, cx));
            items.push(MenuItem::action("Download", fetch).icon(icons::DOWNLOAD).into());
        }
    }
    items.push(to_artist(&album.artist, hand));
    items.push(radio(StationKind::Album, album.id.clone(), hand));
    items
}

/// Keeps an album on this device, its songs coming in one by one.
pub fn download(app: &mut Music, album: &str, cx: &mut gpui::Context<Music>) {
    app.library.download(album, sokkel_gpui::now(cx));
    app.download_on(cx);
}

pub fn plays_album(
    album: &Album,
    start: Start,
    hand: &Hand,
) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
    let id = album.id.clone();
    hand.press(move |app, _, cx| app.play_album(&id, start, cx))
}

pub fn plays_artist(
    artist: &Artist,
    start: Start,
    hand: &Hand,
) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
    let songs = ids(songs_of_artist(&artist.id));
    let source = Source::new(&artist.name, format!("artists/{}", artist.id));
    hand.press(move |app, _, cx| app.play_songs(&songs, source.clone(), start, cx))
}

/// An album's card, with the line under its title: its artist and year without one.
pub fn album_card(app: &Music, album: &Album, line: Option<String>, hand: &Hand) -> MediaCard {
    let playing = app.player.playing && app.song().is_some_and(|song| song.album == album.id);
    let line = line.unwrap_or_else(|| format!("{} \u{b7} {}", artist_name(&album.artist), album.year));
    let go = hand.go(format!("albums/{}", album.id));
    MediaCard::new(album.id.clone(), album.title.clone())
        .subtitle(line)
        .cover(Artwork::of(album.cover))
        .playing(playing)
        .on_open(move |_, window, cx| go(window, cx))
        .on_play(plays_album(album, Start::InOrder(0), hand))
        .menu(album_menu(app, album, false, hand))
}

pub fn artist_card(app: &Music, artist: &Artist, hand: &Hand) -> MediaCard {
    let by = |song: Song| song.artist == artist.id && !song.of_radio();
    let playing = app.player.playing && app.song().is_some_and(by);
    let go = hand.go(format!("artists/{}", artist.id));
    MediaCard::new(artist.id.clone(), artist.name.clone())
        .subtitle(albums_word(albums_of_artist(&artist.id).len()))
        .cover(Artwork::of(artist.cover))
        .playing(playing)
        .on_open(move |_, window, cx| go(window, cx))
        .on_play(plays_artist(artist, Start::InOrder(0), hand))
        .menu([
            MenuItem::action("Shuffle", plays_artist(artist, Start::Shuffled, hand))
                .icon(icons::SHUFFLE)
                .into(),
            star_item(app, FavoriteKind::Artist, &artist.id, hand),
            radio(StationKind::Artist, artist.id.clone(), hand),
        ])
}

/// What a page with nothing in it says, and the way to fill it.
pub fn nothing(
    icon: Icon,
    title: &'static str,
    says: impl Into<SharedString>,
    action: Option<(&'static str, Box<dyn Fn(&mut Window, &mut App)>)>,
) -> Empty {
    let empty = Empty::new("nothing", title).icon(icon).description(says);
    match action {
        Some((label, act)) => empty.action(
            Button::new("fill", label)
                .size(ControlSize::Sm)
                .outline()
                .on_click(move |_, window, cx| act(window, cx)),
        ),
        None => empty,
    }
}
