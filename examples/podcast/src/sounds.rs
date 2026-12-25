//! The episodes' sound: made off the window's own thread, the latest two kept, and read at the
//! playhead for the visualizer.

use std::rc::Rc;
use std::time::Duration;

use gpui::{Context, SharedString, Task};
use sokkel_gpui_media::SoundMeter;

use crate::app::Podcast;
use crate::catalog::Episode;
use crate::script::{script_of, spoken_script};
use crate::voice::{LEVELS, RATE, levels_of, render};

/// How many episodes stay made: a minute and a half of one is six megabytes.
const KEEP: usize = 2;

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
    making: Option<(SharedString, Task<()>)>,
    /// What is heard now, for the visualizer.
    pub meter: SoundMeter,
}

impl Default for Sounds {
    fn default() -> Self {
        Self {
            made: Vec::new(),
            making: None,
            meter: SoundMeter::new(),
        }
    }
}

impl Sounds {
    /// Has an episode's sound made unless it is there or on its way; one no longer wanted is let go.
    pub fn want(&mut self, id: &SharedString, cx: &mut Context<Podcast>) {
        if let Some(at) = self.made.iter().position(|made| made.id == *id) {
            let made = self.made.remove(at);
            self.made.push(made);
            return;
        }
        if self.making.as_ref().is_some_and(|(making, _)| making == id) {
            return;
        }
        let Some(script) = script_of(id) else { return };
        let made = cx.background_executor().spawn(async move {
            let samples = render(&script);
            let levels = levels_of(&samples, LEVELS);
            (samples, levels)
        });
        let of = id.clone();
        let task = cx.spawn(async move |app, cx| {
            let (samples, levels) = made.await;
            app.update(cx, |app, cx| {
                let sounds = &mut app.sounds;
                sounds.made.push(Made {
                    id: of,
                    samples,
                    waveform: levels.into_iter().map(|level| level as f32).collect(),
                });
                let over = sounds.made.len().saturating_sub(KEEP);
                sounds.made.drain(..over);
                sounds.making = None;
                cx.notify();
            })
            .ok();
        });
        self.making = Some((id.clone(), task));
    }

    fn of(&self, id: &str) -> Option<&Made> {
        self.made.iter().find(|made| made.id == id)
    }

    /// An episode's loudness from start to end, once it is made.
    pub fn waveform(&self, id: &str) -> Option<Rc<[f32]>> {
        Some(self.of(id)?.waveform.clone())
    }

    /// Hears what sounds `at` seconds into an episode as loud as it plays, or silence without one.
    /// Says whether the picture still moves.
    pub fn hear(&mut self, episode: Option<(&str, f64)>, volume: f32, elapsed: Duration) -> bool {
        let samples = episode.and_then(|(id, at)| {
            let samples = &self.of(id)?.samples;
            let end = ((at.max(0.0) * f64::from(RATE)) as usize).min(samples.len());
            Some(&samples[end.saturating_sub(WINDOW)..end])
        });
        let heard: Vec<f32> = samples.unwrap_or_default().iter().map(|one| one * volume).collect();
        self.meter.hear(&heard, RATE as f32, elapsed)
    }
}

/// Makes the sound of an episode's summary read by the show's first host, and says how long it is.
pub fn summary_length(episode: &Episode) -> Duration {
    let samples = render(&spoken_script(episode.summary, episode.of().hosts[0], &episode.id));
    Duration::from_secs_f64(samples.len() as f64 / f64::from(RATE))
}
