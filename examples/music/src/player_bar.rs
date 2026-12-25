//! The player along the window's foot: what plays, the transport, the volume and the queue's
//! button, grown from its top edge into the layout the settings pick, and the same over the whole
//! window with its looks, the words and a star.

use gpui::{App, Context};
use sokkel_gpui::{IconButton, StarButton, icons};
use sokkel_gpui_media::{Artwork, Lyrics, MediaBar, MediaBarLayout, MediaChange};

use crate::app::{Hand, Music};
use crate::catalog::album_of;
use crate::data::{FavoriteKind, Layout};
use crate::look::{LOOKS, dressed};
use crate::songs::star;

fn hear(app: &mut Music, change: MediaChange, cx: &mut Context<Music>) {
    let settings = &mut app.library.settings;
    match change {
        MediaChange::Playing(on) => app.set_playing(on, cx),
        MediaChange::Seek(to) => app.play(cx, |player, library, now| player.seek(library, to, now)),
        MediaChange::Skip(by) => app.play(cx, |player, library, now| player.seek_by(library, by, now)),
        MediaChange::Previous => app.play(cx, |player, library, now| player.previous(library, now)),
        MediaChange::Next => app.play(cx, |player, library, now| player.next(library, now)),
        MediaChange::Volume(volume) => (settings.volume, settings.muted) = (f64::from(volume), false),
        MediaChange::Muted(muted) => settings.muted = muted,
        MediaChange::Rate(rate) => settings.rate = rate,
        MediaChange::Shuffle(on) => app.shuffle(on, cx),
        MediaChange::Repeat(mode) => app.play(cx, |player, library, now| player.repeat(library, mode, now)),
        MediaChange::Size(size) => settings.bar_size = Some(f64::from(size.round())),
        MediaChange::Fullscreen(on) => app.fullscreen = on,
        MediaChange::Lyrics(shown) => settings.lyrics = shown,
        MediaChange::Look(nth) => settings.look = LOOKS[nth].0,
    }
    // the volume and the speed as they are dragged
    app.follow(cx);
}

/// The bar, while there is a song in the queue.
pub fn draw(app: &mut Music, hand: &Hand) -> Option<MediaBar> {
    let song = app.song()?;
    let words = app.words_of(&song);
    let app = &*app;
    let settings = &app.library.settings;
    let (player, album) = (&app.player, album_of(&song, app.made()));
    let radio = player.radio.is_some();

    let open = settings.queue_open;
    let label = if open { "Hide the queue" } else { "Show the queue" };
    let toggle = hand.clone();
    let queue = move |_: &mut gpui::Window, _: &mut App| {
        IconButton::new("queue", icons::LIST_MUSIC, label)
            .pressed(open)
            .on_click(toggle.press(|app, _, _| {
                let settings = &mut app.library.settings;
                settings.queue_open = !settings.queue_open;
            }))
    };
    let (starred, id, hands) = (
        app.library.starred(FavoriteKind::Song, &song.id),
        song.id.clone(),
        hand.clone(),
    );
    let look = LOOKS.iter().position(|(look, _)| *look == settings.look).unwrap_or(0);
    let bar = MediaBar::new("player", song.title.clone())
        .artist(song.by())
        .album(album.title)
        .artwork(Artwork::of(album.cover))
        .playing(player.playing)
        .position(player.position, song.duration)
        .volume(settings.volume as f32)
        .muted(settings.muted)
        .steps(!radio, player.queue.next().is_some())
        .extra(queue)
        .layout(match settings.layout {
            Layout::Rows => MediaBarLayout::Rows,
            Layout::Panel => MediaBarLayout::Panel,
            Layout::Stage => MediaBarLayout::Stage,
        })
        // nothing is its one line, the least it is dragged to
        .size(settings.bar_size.unwrap_or(0.0) as f32)
        .fullscreen(app.fullscreen)
        .lyrics_shown(settings.lyrics && words.is_some())
        .actions(move |_, _| StarButton::new("star", starred).on_change(star(FavoriteKind::Song, id.clone(), &hands)))
        .looks(LOOKS.map(|(_, label)| label), look)
        .on_change(hand.hear(|app, change: &MediaChange, _, cx| hear(app, *change, cx)));
    let bar = match radio {
        true => bar.live(),
        false => bar
            .year(album.year.to_string())
            .number(player.queue.at() as usize + 1, player.queue.order().len())
            .rate(settings.rate)
            .shuffle(player.queue.shuffle())
            .repeat(player.queue.repeat()),
    };
    let bar = match app.sounds.waveform(&song.id) {
        Some(levels) => bar.waveform(levels),
        None => bar,
    };
    let bar = match settings.bar_visualizer || app.fullscreen {
        true => {
            let (look, ramp, effect) = (settings.look, settings.ramp, settings.effect);
            let meter = app.sounds.meter.clone();
            bar.sound(move |_, _| dressed(look, ramp, effect).meter(&meter).label("What is playing"))
        }
        false => bar,
    };
    Some(match words {
        Some(words) => {
            let (at, seeks) = (player.position, hand.clone());
            bar.lyrics(move |_, _| {
                Lyrics::new("words", words.clone())
                    .position(at)
                    .on_seek(seeks.hear(|app, to: &f64, _, cx| hear(app, MediaChange::Seek(*to), cx)))
            })
        }
        None => bar,
    })
}
