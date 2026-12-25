//! One playlist: its name and what it is for, edited where they stand, and its songs, each moved by
//! its grip into the order wanted or taken off from its menu.

use std::rc::Rc;

use gpui::{AnyElement, SharedString, prelude::*, px};
use sokkel_gpui::{ButtonVariant, InlineEdit, MenuItem, MetaLine, Moved, PageHeader, RelativeTime, icons, now, row};
use sokkel_gpui_media::{QueueWhere, Track, TrackList};

use super::playlists::{change_items, line_of, plays};
use super::{leads, play_button, shuffle_button};
use crate::app::{Hand, Music};
use crate::data::Source;
use crate::player::Start;
use crate::songs::{LISTED, Lead, more_menu, nothing, queues, song_actions, track};

pub fn draw(app: &Music, id: &str, hand: &Hand) -> Vec<AnyElement> {
    let Some(playlist) = app.library.playlist(id) else {
        let says = "It may have been deleted.";
        let out = leads("Go to the playlists", "playlists", hand);
        return vec![nothing(icons::LIST_MUSIC, "No such playlist", says, out).into_any_element()];
    };
    let (own, name) = (playlist.id.clone(), playlist.name.clone());
    let rows = app.library.listed(playlist);
    let empty = rows.is_empty();

    let of = own.clone();
    let title = InlineEdit::text("name", "Name", name.clone())
        .title()
        .check(|name: &SharedString| name.trim().is_empty().then_some("Give it a name"))
        .on_save(hand.hear(move |app, name: &SharedString, _, cx| {
            app.library.rename_playlist(&of, name.trim(), now(cx));
        }));
    let of = own.clone();
    let description = InlineEdit::text("description", "Description", playlist.description.clone())
        .placeholder("What it is for")
        .on_save(hand.hear(move |app, words: &SharedString, _, cx| {
            app.library.describe_playlist(&of, words.trim(), now(cx));
        }));
    let changed = row()
        .gap(px(4.0))
        .child("Changed")
        .child(RelativeTime::new("changed", playlist.updated));
    let queue = queues(
        rows.iter().map(|(_, song)| song.id.clone()).collect(),
        QueueWhere::End,
        name.clone(),
        hand,
    );
    let queue = MenuItem::action("Add to queue", queue)
        .icon(icons::PLUS)
        .disabled(empty);
    let items = [queue.into()].into_iter().chain(change_items(playlist, hand)).collect();
    let header = PageHeader::new("header", name)
        .on_back(hand.press(|app, _, _| app.back()))
        .title_element(title)
        .description_element(description)
        .meta(MetaLine::new().item(line_of(app, playlist)).item(changed))
        .action(more_menu("more", "More", ButtonVariant::Ghost, items))
        .action(
            shuffle_button("Shuffle")
                .disabled(empty)
                .on_click(plays(playlist, Start::Shuffled, hand)),
        )
        .action(
            play_button("Play")
                .disabled(empty)
                .on_click(plays(playlist, Start::InOrder(0), hand)),
        );
    if empty {
        let says = "Add a song from its menu, or a whole album from its page.";
        let out = leads("Browse the albums", "albums", hand);
        let nothing = nothing(icons::LIST_MUSIC, "Nothing on this playlist yet", says, out);
        return vec![header.into_any_element(), nothing.into_any_element()];
    }

    let path = playlist.path();
    let source = app.player.source.as_ref();
    let here = source.is_some_and(|source| source.path.as_ref() == Some(&path));
    let playing = app.song().filter(|_| here).map(|song| song.id);
    let current = rows
        .iter()
        .find(|(_, song)| Some(&song.id) == playing.as_ref())
        .map(|(key, _)| key.clone());
    let tracks: Rc<[Track]> = rows
        .iter()
        .map(|(key, song)| track(app, key.clone(), song, Lead::CoverAndAlbum))
        .collect();
    let songs: Rc<[(SharedString, SharedString)]> =
        rows.iter().map(|(key, song)| (key.clone(), song.id.clone())).collect();
    let (listed, actions, of) = (songs.clone(), hand.clone(), own.clone());
    let source = Source::new(&playlist.name, path);
    let list = TrackList::new("songs", tracks)
        .current(current.clone())
        .playing(app.player.playing)
        .drag(LISTED)
        .on_play(hand.hear(move |app, key: &SharedString, _, cx| {
            if current.as_ref() == Some(key) {
                app.set_playing(!app.player.playing, cx);
            } else if let Some(at) = songs.iter().position(|(one, _)| one == key) {
                let ids: Vec<_> = songs.iter().map(|(_, song)| song.clone()).collect();
                app.play_songs(&ids, source.clone(), Start::At(at), cx);
            }
        }))
        .on_move(hand.hear(move |app, moved: &Moved, _, cx| {
            app.library.move_in_playlist(&own, moved.from, moved.to, now(cx));
        }))
        .actions(move |track, _, cx| {
            let song = listed.iter().find(|(key, _)| *key == track.id);
            let song = song.map(|(_, song)| song.clone()).unwrap_or_default();
            song_actions(track.id.clone(), &song, true, Some(of.clone()), &actions, cx)
        });
    vec![header.into_any_element(), list.into_any_element()]
}
