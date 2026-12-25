//! The songs' sound: made off the window's own thread, a few of the latest kept.

use std::rc::Rc;

use gpui::{Context, SharedString, Task};
use sokkel_gpui_media::SoundMeter;
use sokkel_gpui_sound::Sound;

use crate::app::Music;
use crate::catalog::Song;
use crate::synth::{RATE, WAVEFORM_BINS, render, waveform_of};

/// How many songs stay made: a minute of one is five megabytes.
const KEEP: usize = 4;

struct Made {
    id: SharedString,
    sound: Sound,
    waveform: Rc<[f32]>,
}

pub struct Sounds {
    /// The one asked for last comes last.
    made: Vec<Made>,
    making: Vec<(SharedString, Task<()>)>,
    /// What is heard now, for the visualizer.
    pub meter: SoundMeter,
}

impl Default for Sounds {
    fn default() -> Self {
        Self {
            made: Vec::new(),
            making: Vec::new(),
            meter: SoundMeter::new(),
        }
    }
}

impl Sounds {
    /// Has a song's sound made unless it is there or on its way.
    pub fn want(&mut self, song: &Song, cx: &mut Context<Music>) {
        if let Some(at) = self.made.iter().position(|made| made.id == song.id) {
            let made = self.made.remove(at);
            self.made.push(made);
            return;
        }
        if self.making.iter().any(|(id, _)| *id == song.id) {
            return;
        }
        let (id, seed, style) = (song.id.clone(), song.seed, song.style);
        let made = cx.background_executor().spawn(async move {
            let samples = render(seed, style);
            let waveform = waveform_of(&samples, WAVEFORM_BINS);
            (Sound::mono(samples, RATE), waveform)
        });
        let task = cx.spawn(async move |app, cx| {
            let (sound, waveform) = made.await;
            let told = app.update(cx, |app, cx| {
                let sounds = &mut app.sounds;
                sounds.making.retain(|(making, _)| *making != id);
                sounds.made.push(Made {
                    id,
                    sound,
                    waveform: waveform.into_iter().map(|level| level as f32).collect(),
                });
                let over = sounds.made.len().saturating_sub(KEEP);
                sounds.made.drain(..over);
                app.follow(cx);
                cx.notify();
            });
            told.ok();
        });
        self.making.push((song.id.clone(), task));
    }

    /// A song's sound, once it is made.
    pub fn of(&self, song: &str) -> Option<&Sound> {
        Some(&self.made.iter().find(|made| made.id == song)?.sound)
    }

    /// A song's loudness from start to end, once it is made.
    pub fn waveform(&self, song: &str) -> Option<Rc<[f32]>> {
        Some(self.made.iter().find(|made| made.id == song)?.waveform.clone())
    }
}
