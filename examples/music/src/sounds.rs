//! The songs' sound: made off the window's own thread, a few of the latest kept, and read at the
//! playhead for the visualizer.

use std::rc::Rc;
use std::time::Duration;

use gpui::{Context, SharedString, Task};
use sokkel_gpui_media::SoundMeter;

use crate::app::Music;
use crate::catalog::Song;
use crate::synth::{RATE, WAVEFORM_BINS, render, waveform_of};

/// How many songs stay made: a minute of one is five megabytes.
const KEEP: usize = 4;

/// The samples the visualizer hears at a time.
const WINDOW: usize = 2048;

struct Made {
    id: SharedString,
    samples: Vec<f32>,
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
            (samples, waveform)
        });
        let task = cx.spawn(async move |app, cx| {
            let (samples, waveform) = made.await;
            let told = app.update(cx, |app, cx| {
                let sounds = &mut app.sounds;
                sounds.making.retain(|(making, _)| *making != id);
                sounds.made.push(Made {
                    id,
                    samples,
                    waveform: waveform.into_iter().map(|level| level as f32).collect(),
                });
                let over = sounds.made.len().saturating_sub(KEEP);
                sounds.made.drain(..over);
                cx.notify();
            });
            told.ok();
        });
        self.making.push((song.id.clone(), task));
    }

    fn of(&self, song: &str) -> Option<&Made> {
        self.made.iter().find(|made| made.id == song)
    }

    /// A song's loudness from start to end, once it is made.
    pub fn waveform(&self, song: &str) -> Option<Rc<[f32]>> {
        Some(self.of(song)?.waveform.clone())
    }

    /// Hears what sounds `at` seconds into a song as loud as it plays, or silence without one. Says
    /// whether the picture still moves.
    pub fn hear(&mut self, song: Option<(&str, f64)>, volume: f32, elapsed: Duration) -> bool {
        let samples = song.and_then(|(id, at)| {
            let samples = &self.of(id)?.samples;
            let end = ((at.max(0.0) * f64::from(RATE)) as usize).min(samples.len());
            Some(&samples[end.saturating_sub(WINDOW)..end])
        });
        let heard: Vec<f32> = samples.unwrap_or_default().iter().map(|one| one * volume).collect();
        self.meter.hear(&heard, RATE as f32, elapsed)
    }
}
