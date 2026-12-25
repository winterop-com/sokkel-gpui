//! The player along the window's foot: what plays, its chapters, speed, sleep timer and transcript.

use gpui::{Context, SharedString, Window, prelude::*, px};
use sokkel_gpui::{IconButton, icons, row, tokens};
use sokkel_gpui_media::{
    Artwork, MediaBar, MediaChange, SleepTimer, SleepTimerMenu, SoundVisualizer, Transcript, TranscriptLine,
    chapter_starts,
};
use tidevann_shared::Demo as _;

use crate::app::{Hand, Podcast};
use crate::catalog::episode_by_id;
use crate::pages::Page;
use crate::parts::{episode_star, wide};
use crate::script::script_of;

/// The speeds the player offers.
pub const RATES: [f64; 6] = [0.8, 1.0, 1.2, 1.5, 1.8, 2.0];

fn hear(app: &mut Podcast, change: MediaChange, window: &mut Window, cx: &mut Context<Podcast>) {
    app.act(window, cx, |podcasts| match change {
        MediaChange::Playing(on) => podcasts.set_playing(on),
        MediaChange::Seek(to) => podcasts.seek(to),
        MediaChange::Skip(by) => podcasts.skip(by),
        MediaChange::Rate(rate) => podcasts.set_rate(rate),
        MediaChange::Volume(volume) => podcasts.set_volume(f64::from(volume)),
        MediaChange::Muted(muted) => podcasts.player.muted = muted,
        _ => {}
    });
    match change {
        MediaChange::Size(size) => app.bar_size = size,
        MediaChange::Fullscreen(on) => app.fullscreen = on,
        _ => {}
    }
}

/// The transcript of what plays, a press on a line playing from it.
pub fn transcript(lines: Vec<TranscriptLine>, position: f64, hand: &Hand) -> Transcript {
    Transcript::new("transcript", lines)
        .position(position)
        .on_seek(hand.hear(|app, to: &f64, window, cx| app.act(window, cx, |podcasts| podcasts.seek(*to))))
}

/// The bar, while there is an episode in it.
pub fn draw(app: &Podcast, page: &Page, hand: &Hand, window: &Window) -> Option<MediaBar> {
    let podcasts = &app.podcasts;
    let episode = episode_by_id(podcasts.current()?)?;
    let (show, script) = (episode.of(), script_of(&episode.id)?);
    let (player, position) = (&podcasts.player, podcasts.position());

    let sleep = podcasts.sleep();
    let (timer, remaining, chapters) = (sleep.timer(), sleep.remaining(), script.chapters.len() > 1);
    // a phone's line has no room for the queue, which the navigation holds
    let queue = wide(window).then_some(player.queue.len());
    let open = *page == Page::Queue;
    let hands = hand.clone();
    let extra = move |window: &mut Window, cx: &mut gpui::App| {
        let ink = tokens(window, cx).color(if open { "primary-ink" } else { "muted-foreground" });
        let sets = hands.hear(|app, timer: &Option<SleepTimer>, window, cx| {
            app.act(window, cx, |podcasts| podcasts.set_sleep(*timer));
        });
        let queue = queue.map(|count| {
            IconButton::new("queue", icons::LIST_ORDERED, format!("Queue, {count} up next"))
                .pressed(open)
                .ink(ink)
                .on_click(hands.press(move |app, _, _| app.go(if open { "home" } else { "queue" })))
        });
        row()
            .gap(px(4.0))
            .child(
                SleepTimerMenu::new("sleep")
                    .value(timer)
                    .remaining(remaining)
                    .chapters(chapters)
                    .on_change(sets),
            )
            .children(queue)
    };

    let id: SharedString = episode.id.clone();
    let stars = hand.clone();
    let (lines, reads) = (script.lines.clone(), hand.clone());
    let bar = MediaBar::new("player", episode.title)
        .on_title(hand.go(format!("episode/{id}")))
        .subtitle(show.title)
        .on_subtitle(hand.go(format!("show/{}", show.id)))
        .artist(show.hosts_said())
        .album(show.title)
        .artwork(Artwork::of(show.cover))
        .playing(podcasts.playing)
        .position(position, script.duration)
        .chapters(chapter_starts(&script.chapters))
        .skip(podcasts.prefs.skip, podcasts.prefs.skip)
        .rate(player.rate)
        .rates(RATES)
        .volume(player.volume as f32)
        .muted(player.muted)
        .size(app.bar_size)
        .fullscreen(app.fullscreen)
        .extra(extra)
        .lyrics(move |_, _| transcript(lines.clone(), position, &reads))
        .lyrics_name("Transcript")
        .actions(move |_, cx| {
            let star = stars.read(cx, |app| episode_star(app, &id, &stars));
            row().children(star)
        })
        .on_change(hand.hear(|app, change: &MediaChange, window, cx| hear(app, *change, window, cx)));
    if !podcasts.sounds() {
        return Some(bar);
    }
    let meter = app.sounds.meter.clone();
    let bar = bar.sound(move |_, _| SoundVisualizer::new().meter(&meter).label("What is playing"));
    Some(match app.sounds.waveform(&episode.id) {
        Some(levels) => bar.waveform(levels),
        None => bar,
    })
}
