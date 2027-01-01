//! Recordings on one line: a clip in a message, a voice note, an answer read aloud.

use std::f32::consts::PI;
use std::rc::Rc;

use gpui::{AnyView, App, Context, Render, Window, prelude::*, px};
use sokkel_gpui::col;
use sokkel_gpui_media::{AudioChange, AudioPlayer};

use crate::{Stage, Story, page};

/// The loudness of a recording, which comes from `seed` alone.
pub(in crate::stories) fn loudness(seed: f32, count: usize) -> Rc<[f32]> {
    let level = |nth: usize| {
        let (at, nth) = (nth as f32 / count as f32, nth as f32);
        let fade = (at * 12.0).min(1.0) * ((1.0 - at) * 16.0).min(1.0);
        let section = 0.7 + 0.3 * (at * PI * 5.0 + seed).sin();
        let beat = 0.45 + 0.55 * ((nth * 1.7 + seed * 3.0).sin() * (nth * 0.37 + seed).cos()).abs();
        (fade * section * beat).max(0.08)
    };
    (0..count).map(level).collect()
}

/// A recording of a story: its name, where it starts, its length, and its look.
struct Recording {
    name: &'static str,
    at: f64,
    length: f64,
    playing: bool,
    look: fn(AudioPlayer) -> AudioPlayer,
}

impl Recording {
    fn new(name: &'static str, at: f64, length: f64, look: fn(AudioPlayer) -> AudioPlayer) -> Self {
        Self {
            name,
            at,
            length,
            playing: false,
            look,
        }
    }

    fn playing(mut self) -> Self {
        self.playing = true;
        self
    }
}

/// The recordings of a story in a column `wide` pixels wide. Only one plays at a time.
struct Recordings {
    all: Vec<Recording>,
    wide: f32,
}

impl Recordings {
    fn view(cx: &mut App, wide: f32, all: Vec<Recording>) -> AnyView {
        cx.new(|_| Self { all, wide }).into()
    }

    fn hear(&mut self, nth: usize, change: AudioChange) {
        match change {
            AudioChange::Playing(playing) => {
                for one in &mut self.all {
                    one.playing = false;
                }
                self.all[nth].playing = playing;
            }
            AudioChange::Seek(to) => self.all[nth].at = to,
        }
    }
}

impl Render for Recordings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let players = self.all.iter().enumerate().map(|(nth, one)| {
            let hear = cx.listener(move |this, change: &AudioChange, _, cx| {
                this.hear(nth, *change);
                cx.notify();
            });
            let player = AudioPlayer::new(("recording", nth), one.name)
                .playing(one.playing)
                .position(one.at, one.length)
                .on_change(hear);
            (one.look)(player)
        });
        page().child(col().w_full().max_w(px(self.wide)).gap(px(12.0)).children(players))
    }
}

fn plain(player: AudioPlayer) -> AudioPlayer {
    player
}

fn wave(player: AudioPlayer) -> AudioPlayer {
    player.waveform(loudness(3.0, 64))
}

fn card(player: AudioPlayer) -> AudioPlayer {
    player.card()
}

fn wave_card(player: AudioPlayer) -> AudioPlayer {
    player.waveform(loudness(5.0, 64)).card()
}

/// The two looks with and without the loudness, of a recording that is longer than one hour.
fn long() -> Vec<Recording> {
    vec![
        Recording::new("harbor-meeting.m4a", 4000.0, 5025.0, wave_card).playing(),
        Recording::new("tide-lecture.m4a", 62.0, 36_300.0, card),
    ]
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Audio player", "Slider", (680.0, 172.0), |_, cx| {
            let all = vec![
                Recording::new("nightly-export.wav", 0.0, 8.0, plain),
                Recording::new("standup-note.m4a", 12.0, 42.0, plain).playing(),
                // the length is not known yet
                Recording::new("pier-walk.m4a", 0.0, 0.0, plain),
            ];
            Recordings::view(cx, 632.0, all)
        })
        .act("focus", |s: &mut Stage| s.keys("tab tab")),
        Story::new("Audio player", "Waveform", (680.0, 172.0), |_, cx| {
            let all = vec![
                Recording::new("voice-note.wav", 0.0, 8.0, wave),
                Recording::new("standup-note.m4a", 12.0, 42.0, wave).playing(),
                Recording::new("pier-walk.m4a", 0.0, 0.0, wave),
            ];
            Recordings::view(cx, 632.0, all)
        })
        .act("focus", |s: &mut Stage| s.keys("tab tab")),
        Story::new("Audio player", "Card", (432.0, 148.0), |_, cx| {
            let all = vec![
                Recording::new("voice-note.wav", 0.0, 8.0, wave_card),
                Recording::new("Read aloud", 0.0, 8.0, card),
            ];
            Recordings::view(cx, 384.0, all)
        }),
        Story::new("Audio player", "Hours", (432.0, 148.0), |_, cx| {
            Recordings::view(cx, 384.0, long())
        })
        .light_only(),
        Story::new("Audio player", "Phone", (390.0, 300.0), |_, cx| {
            let mut all = vec![
                Recording::new("voice-note.wav", 3.0, 8.0, wave_card),
                Recording::new("nightly-export.wav", 3.0, 8.0, plain),
            ];
            all.extend(long());
            Recordings::view(cx, 342.0, all)
        })
        .phone()
        .light_only(),
    ]
}
