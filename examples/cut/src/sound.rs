//! An edit's sound, mixed for the export and to be heard as the edit plays. The preview is heard at
//! its own speed only, as on the web; at any other the picture goes by the clock.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use gpui::{App, Context, Task};
use sokkel_gpui_sound::{Sound, SoundEvent, SoundPlayer};
use tidevann_shared::clips::SOUND_RATE;
use tidevann_shared::say_silent;

use crate::app::Cut;
use crate::media::Source;
use crate::model::{Edit, TrackKind, round};
use crate::playback::Playback;

/// The clips that are heard, those on a track of sound that is not muted, and how long the edit is:
/// two edits with the same score sound the same.
#[derive(Clone, PartialEq)]
struct Score {
    length: f64,
    parts: Vec<Part>,
}

#[derive(Clone, PartialEq)]
struct Part {
    source: &'static Source,
    start: f64,
    in_point: f64,
    duration: f64,
    volume: f64,
}

/// The sources' own sounds, each made once.
type Takes = Mutex<HashMap<&'static str, Arc<(Vec<f32>, Vec<f32>)>>>;

impl Score {
    fn of(edit: &Edit) -> Self {
        let heard = edit.clips.iter().filter(|clip| {
            let track = edit.track(&clip.track);
            track.is_some_and(|track| track.kind == TrackKind::Audio && !track.muted)
        });
        let parts = heard.filter_map(|clip| {
            Some(Part {
                source: clip.source()?,
                start: clip.start,
                in_point: clip.in_point,
                duration: clip.duration,
                volume: clip.volume.unwrap_or(1.0),
            })
        });
        Self {
            length: edit.length(),
            parts: parts.collect(),
        }
    }

    fn mix(&self, takes: &Takes) -> (Vec<f32>, Vec<f32>) {
        let rate = f64::from(SOUND_RATE);
        let frames = (self.length * rate).ceil() as usize;
        let mut mix = (vec![0.0f32; frames], vec![0.0f32; frames]);
        for part in &self.parts {
            let source = part.source;
            let take = takes.lock().unwrap().get(source.id).cloned();
            let take = take.unwrap_or_else(|| {
                let take = Arc::new(source.sound());
                takes.lock().unwrap().insert(source.id, take.clone());
                take
            });
            let [at, from, count] = [part.start, part.in_point, part.duration].map(|t| round(t * rate) as usize);
            for (mix, sound) in [(&mut mix.0, &take.0), (&mut mix.1, &take.1)] {
                let to = mix.iter_mut().skip(at).take(count);
                for (to, of) in to.zip(sound.iter().skip(from)) {
                    *to = (f64::from(*to) + f64::from(*of) * part.volume) as f32;
                }
            }
        }
        for sample in mix.0.iter_mut().chain(&mut mix.1) {
            *sample = sample.clamp(-1.0, 1.0);
        }
        mix
    }
}

/// Its two channels, [`SOUND_RATE`] samples a second.
pub fn mixdown(edit: &Edit) -> (Vec<f32>, Vec<f32>) {
    Score::of(edit).mix(&Takes::default())
}

/// What is heard of the project that is open.
pub struct Preview {
    pub output: SoundPlayer,
    takes: Arc<Takes>,
    /// The mix made last, and whether it is the one that plays.
    mixed: Option<(Score, Sound)>,
    laid: bool,
    mixing: Option<Task<()>>,
}

impl Preview {
    pub fn new(cx: &App) -> Self {
        Self {
            output: SoundPlayer::new(cx),
            takes: Arc::default(),
            mixed: None,
            laid: false,
            mixing: None,
        }
    }

    /// Moves the playhead to where it is at `now`: by what is heard, and by the clock while the edit
    /// is mixed or plays at another speed. Then has the output play on from there.
    pub fn follow(&mut self, playback: &mut Playback, edit: &Edit, muted: bool, now: f64, cx: &mut Context<Cut>) {
        let told = self.output.tick();
        if told.contains(&SoundEvent::NoOutput) {
            say_silent(cx);
        }
        let score = (playback.rate == 1.0).then(|| Score::of(edit));
        let ready = score.is_some() && self.mixed.as_ref().map(|(mixed, _)| mixed) == score.as_ref();
        if score.is_some() && !playback.placed {
            match told.contains(&SoundEvent::Ended) {
                true if ready => playback.heard(f64::INFINITY, now),
                // the edit is longer than what was mixed of it
                true => playback.placed = true,
                false => playback.heard(self.output.position(), now),
            }
        }
        playback.advance(now);

        self.output.set_muted(muted);
        let Some(score) = score.filter(|_| playback.rate == 1.0) else {
            self.output.set_playing(false);
            return;
        };
        match &self.mixed {
            Some((_, sound)) if ready => {
                if playback.placed || !self.laid {
                    self.output.cue(sound, playback.playhead);
                    (playback.placed, self.laid) = (false, true);
                }
                self.output.set_playing(true);
            }
            _ => {
                // what is mixed of the edit as it was plays on, but not from another place
                if playback.placed {
                    self.output.set_playing(false);
                }
                if self.mixing.is_none() {
                    self.mixing = Some(self.mix(score, cx));
                }
            }
        }
    }

    fn mix(&self, score: Score, cx: &mut Context<Cut>) -> Task<()> {
        let takes = self.takes.clone();
        let made = cx.background_executor().spawn(async move {
            let (left, right) = score.mix(&takes);
            (score, Sound::stereo(left, right, SOUND_RATE))
        });
        cx.spawn(async move |app, cx| {
            let mixed = made.await;
            app.update(cx, |app, cx| {
                // the editor whose sound it is holds this task
                if let Some(editor) = &mut app.editor {
                    let sound = &mut editor.sound;
                    (sound.mixed, sound.laid, sound.mixing) = (Some(mixed), false, None);
                    cx.notify();
                }
            })
            .ok();
        })
    }
}
