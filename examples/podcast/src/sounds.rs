//! The episodes' sound: made off the window's own thread, the latest two kept.

use std::rc::Rc;

use gpui::{Context, SharedString, Task, Window};
use sokkel_gpui_media::SoundMeter;
use sokkel_gpui_sound::Sound;

use crate::app::Podcast;
use crate::catalog::Episode;
use crate::script::{script_of, spoken_script};
use crate::voice::{LEVELS, RATE, levels_of, render};

/// How many episodes stay made: a minute and a half of one is six megabytes.
const KEEP: usize = 2;

struct Made {
    id: SharedString,
    sound: Sound,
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
    pub fn want(&mut self, id: &SharedString, window: &Window, cx: &mut Context<Podcast>) {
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
            (Sound::mono(samples, RATE), levels)
        });
        let of = id.clone();
        let task = cx.spawn_in(window, async move |app, cx| {
            let (sound, levels) = made.await;
            app.update_in(cx, |app, window, cx| {
                let sounds = &mut app.sounds;
                sounds.made.push(Made {
                    id: of,
                    sound,
                    waveform: levels.into_iter().map(|level| level as f32).collect(),
                });
                let over = sounds.made.len().saturating_sub(KEEP);
                sounds.made.drain(..over);
                sounds.making = None;
                app.follow(window, cx);
                cx.notify();
            })
            .ok();
        });
        self.making = Some((id.clone(), task));
    }

    /// An episode's sound, once it is made.
    pub fn of(&self, id: &str) -> Option<&Sound> {
        Some(&self.made.iter().find(|made| made.id == id)?.sound)
    }

    /// An episode's loudness from start to end, once it is made.
    pub fn waveform(&self, id: &str) -> Option<Rc<[f32]>> {
        Some(self.made.iter().find(|made| made.id == id)?.waveform.clone())
    }
}

/// The sound of an episode's summary read by the show's first host.
pub fn summary_sound(episode: &Episode) -> Sound {
    let script = spoken_script(episode.summary, episode.of().hosts[0], &episode.id);
    Sound::mono(render(&script), RATE)
}
