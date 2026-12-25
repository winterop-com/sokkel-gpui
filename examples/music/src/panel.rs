//! The queue beside the page: what plays now, what comes after it, dragged into another order or
//! taken out, where it came from, and what was played lately.

use std::rc::Rc;

use gpui::{AnyElement, App, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Button, ControlSize, IconButton, MetaLine, Moved, PaneTab, PanelSection, SidePanel, TextExt, TextLink, TextRole,
    Weight, col, icons, row, tokens,
};
use sokkel_gpui_media::{Artwork, Track, TrackList, format_length};

use crate::app::{Hand, Music};
use crate::catalog::{album_of, artist_name, length_of_songs, minutes};
use crate::data::Source;
use crate::player::Start;
use crate::songs::{Lead, QUEUED, nothing, songs_word, track};

fn clear(id: &'static str, act: impl Fn(&mut Music, &mut gpui::Context<Music>) + 'static, hand: &Hand) -> Button {
    Button::new(id, "Clear")
        .size(ControlSize::Xs)
        .ghost()
        .on_click(hand.press(move |app, _, cx| act(app, cx)))
}

/// Rows that reach a little past the words around them, as their wash does.
fn rows(list: TrackList) -> impl IntoElement {
    div().mx(px(-8.0)).child(list)
}

fn now_playing(app: &Music, window: &Window, cx: &App) -> Option<PanelSection> {
    let t = tokens(window, cx);
    let song = app.song()?;
    let album = album_of(&song, app.made());
    let at = format_length(app.player.position);
    let time = match app.player.radio {
        None => format!("{at} of {}", format_length(song.duration)),
        Some(_) => at,
    };
    let cover = Artwork::of(album.cover).rounded(t.radius("mini")).framed();
    let words = col()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .truncate()
                .text_role(&t, TextRole::Sm)
                .weight(&t, Weight::Medium)
                .child(song.title.clone()),
        )
        .child(MetaLine::new().item(artist_name(&song.artist)).item(album.title))
        .child(
            div()
                .code_role(&t, TextRole::Xs)
                .text_color(t.color("faint"))
                .child(time),
        );
    let line = row()
        .min_w_0()
        .gap(px(12.0))
        .child(div().size(px(56.0)).flex_none().child(cover))
        .child(words);
    Some(PanelSection::new("Now playing").child(line))
}

fn up_next(app: &Music, hand: &Hand, window: &Window, cx: &App) -> PanelSection {
    let t = tokens(window, cx);
    let next = app.player.queue.up_next();
    if next.is_empty() {
        let words = "Nothing after this song. Add songs from their menus, or play an album.";
        let words = div()
            .text_role(&t, TextRole::Sm)
            .text_color(t.color("muted-foreground"))
            .child(words);
        return PanelSection::new("Up next").child(words);
    }
    let songs: Vec<_> = next
        .iter()
        .filter_map(|next| Some((next, app.library.song(&next.item.song)?)))
        .collect();
    let first = next[0].position;
    let length = minutes(length_of_songs(songs.iter().map(|(_, song)| song)));
    let title = format!("Up next, {}, {length}", songs_word(next.len()));
    let tracks: Rc<[Track]> = songs
        .iter()
        .map(|(next, song)| track(app, next.item.key.clone(), song, Lead::Cover))
        .collect();
    let places: Rc<[(SharedString, usize)]> = next.iter().map(|one| (one.item.key.clone(), one.position)).collect();
    let place_of = move |key: &str| places.iter().find(|(one, _)| one == key).map(|(_, place)| *place);
    let (plays, takes, hands) = (place_of.clone(), place_of, hand.clone());
    let list = TrackList::new("up-next", tracks)
        .plain()
        .drag(QUEUED)
        .on_play(hand.hear(move |app, key: &SharedString, _, cx| {
            if let Some(place) = plays(key) {
                app.play(cx, |player, library, now| player.play_at(library, place, now));
            }
        }))
        .on_move(hand.hear(move |app, moved: &Moved, _, cx| {
            let (from, to) = (first + moved.from, first + moved.to);
            app.play(cx, |player, library, now| player.move_in_queue(library, from, to, now));
        }))
        .actions(move |track, _, _| {
            let place = takes(&track.id);
            let remove = hands.press(move |app, _, cx| {
                app.play(cx, |player, library, now| {
                    player.dequeue(library, place.as_slice(), now)
                });
            });
            let id = SharedString::from(format!("remove-{}", track.id));
            IconButton::new(id, icons::X, "Remove from the queue").on_click(remove)
        });
    let section = PanelSection::new(title).child(rows(list));
    if app.player.radio.is_some() {
        return section;
    }
    section.action(clear(
        "clear-next",
        |app, cx| app.play(cx, |player, library, now| player.clear_up_next(library, now)),
        hand,
    ))
}

fn queue(app: &Music, hand: &Hand, window: &Window, cx: &App) -> AnyElement {
    let t = tokens(window, cx);
    let from = app.player.source.as_ref().map(|source| {
        let section = PanelSection::new("Playing from");
        match &source.path {
            Some(path) => {
                let go = hand.go(path.clone());
                section
                    .child(TextLink::new("source", source.label.clone()).on_click(move |_, window, cx| go(window, cx)))
            }
            None => section.child(div().text_role(&t, TextRole::Sm).child(source.label.clone())),
        }
    });
    col()
        .children(now_playing(app, window, cx))
        .child(up_next(app, hand, window, cx))
        .children(from)
        .into_any_element()
}

fn history(app: &Music, hand: &Hand) -> AnyElement {
    let played = app.library.history.iter();
    let songs: Vec<_> = played
        .filter_map(|row| Some((row.id.clone(), app.library.song(&row.song)?)))
        .collect();
    let section = PanelSection::new("Played lately");
    if songs.is_empty() {
        let nothing = nothing(
            icons::HISTORY,
            "Nothing played yet",
            "What you play is listed here.",
            None,
        );
        return section.child(nothing).into_any_element();
    }
    let tracks: Rc<[Track]> = songs
        .iter()
        .map(|(key, song)| track(app, key.clone(), song, Lead::Cover))
        .collect();
    let list = TrackList::new("played", tracks)
        .plain()
        .on_play(hand.hear(move |app, key: &SharedString, _, cx| {
            if let Some(at) = songs.iter().position(|(one, _)| one == key) {
                let ids: Vec<_> = songs.iter().map(|(_, song)| song.id.clone()).collect();
                let source = Source {
                    label: "Played lately".into(),
                    path: None,
                };
                app.play_songs(&ids, source, Start::At(at), cx);
            }
        }));
    section
        .action(clear("clear-played", |app, _| app.library.history.clear(), hand))
        .child(rows(list))
        .into_any_element()
}

pub fn draw(app: &Music, hand: &Hand, window: &Window, cx: &App) -> SidePanel {
    let tab = app.panel_tab.clone();
    let shown = |id: &str| tab == id;
    let queue = shown("queue").then(|| queue(app, hand, window, cx));
    let history = shown("history").then(|| history(app, hand));
    let with = |tab: PaneTab, content: Option<AnyElement>| match content {
        Some(content) => tab.content(content),
        None => tab,
    };
    let tabs = [
        with(PaneTab::new("queue", "Queue"), queue),
        with(PaneTab::new("history", "History"), history),
    ];
    SidePanel::new("queue", tabs)
        .value(tab)
        .on_change(hand.hear(|app, to: &SharedString, _, _| app.panel_tab = to.clone()))
}
