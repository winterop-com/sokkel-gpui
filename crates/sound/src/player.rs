//! The player that an app uses.

use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

use gpui::{App, BackgroundExecutor, Global};

use crate::device::SystemOutput;
use crate::engine::{Engine, Outputs};
use crate::shared::{Cue, Shared, What};
use crate::{Sound, SoundSource};

/// Set where an app's players are to be heard.
struct Aloud;

impl Global for Aloud {}

/// Makes all new players play through the output of the system. Each opens the output when it
/// plays. Call this when the app opens its window, and never in a test.
pub fn play_aloud(cx: &mut App) {
    cx.set_global(Aloud);
}

/// An event of a player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundEvent {
    /// The sound played to its end. The player reports this one time.
    Ended,
    /// The player played all that its [`SoundSource`] gave, and now waits for more.
    Waiting,
    /// The player plays again after [`Waiting`](Self::Waiting).
    Resumed,
    /// There is no output. The player continues in silence, by the clock. The sound is audible
    /// again when there is an output. The player reports this one time.
    NoOutput,
}

/// Plays a [`Sound`] or a [`SoundSource`] and gives its position. Use one player for each thing
/// that can make sound by itself. Call [`tick`](Self::tick) regularly while it plays.
pub struct SoundPlayer {
    shared: Arc<Shared>,
    feeder: Feeder,
    loaded: Option<Loaded>,
    cues: u64,
    volume: f32,
    muted: bool,
    told_silent: bool,
    told_waiting: bool,
}

struct Loaded {
    /// None for a source.
    sound: Option<Sound>,
    from: f64,
    /// The second it ended at.
    ended: Option<f64>,
}

enum Feeder {
    Thread(Thread),
    Clock(Box<Engine>, BackgroundExecutor),
}

/// How often the feeder looks after its voices while an output is open, and while none plays.
const EVERY: Duration = Duration::from_millis(10);
const STILL_EVERY: Duration = Duration::from_millis(500);

/// How long the feeder waits for the last sound to fade as the player goes.
const LAST: Duration = Duration::from_millis(60);

pub(crate) fn run(shared: &Arc<Shared>, outputs: Box<dyn Outputs>) {
    let mut engine = Engine::new(shared.clone(), Some(outputs));
    while !shared.closing.load(Relaxed) {
        engine.turn(shared.nanos(Instant::now()));
        match shared.is_still() {
            true if engine.rests() => thread::park(),
            true => thread::park_timeout(STILL_EVERY),
            false => thread::park_timeout(EVERY),
        }
    }
    let until = Instant::now() + LAST;
    while !shared.is_still() && Instant::now() < until {
        thread::sleep(Duration::from_millis(2));
    }
}

impl SoundPlayer {
    pub fn new(cx: &App) -> Self {
        if cx.has_global::<Aloud>() {
            let shared = Arc::new(Shared::new(Instant::now()));
            let fed = shared.clone();
            let feeder = thread::Builder::new().name("sound".to_owned());
            // without a thread to feed it the player runs on the app's clock
            if let Ok(feeder) = feeder.spawn(move || run(&fed, Box::new(SystemOutput))) {
                return Self::with(shared, Feeder::Thread(feeder.thread().clone()));
            }
        }
        Self::on_clock(cx.background_executor().clone())
    }

    pub(crate) fn on_clock(clock: BackgroundExecutor) -> Self {
        let shared = Arc::new(Shared::new(clock.now()));
        let engine = Engine::new(shared.clone(), None);
        Self::with(shared, Feeder::Clock(Box::new(engine), clock))
    }

    #[cfg(test)]
    pub(crate) fn is_on_clock(&self) -> bool {
        matches!(self.feeder, Feeder::Clock(..))
    }

    fn with(shared: Arc<Shared>, feeder: Feeder) -> Self {
        Self {
            shared,
            feeder,
            loaded: None,
            cues: 0,
            volume: 1.0,
            muted: false,
            told_silent: false,
            told_waiting: false,
        }
    }

    fn now(&self) -> u64 {
        match &self.feeder {
            Feeder::Thread(_) => self.shared.nanos(Instant::now()),
            Feeder::Clock(_, clock) => self.shared.nanos(clock.now()),
        }
    }

    /// Has the feeder do what was just asked for, or first what was due before it.
    fn turn(&mut self) {
        let now = self.now();
        match &mut self.feeder {
            Feeder::Thread(thread) => thread.unpark(),
            Feeder::Clock(engine, _) => engine.turn(now),
        }
    }

    fn place(&mut self, what: What, from: f64, fade: f64) {
        self.turn();
        self.cues += 1;
        self.loaded = match &what {
            What::Silence => None,
            What::Sound(sound) => Some(Some(sound.clone())),
            What::Source(_) | What::Again => Some(None),
        }
        .map(|sound| Loaded {
            sound,
            from,
            ended: None,
        });
        self.told_waiting &= self.loaded.is_some();
        let mut next = self.shared.cue.lock().unwrap();
        let what = match (what, next.take().map(|cue| cue.what)) {
            // the source has not started yet
            (What::Again, Some(What::Source(mut source))) => {
                source.seek(from);
                What::Source(source)
            }
            (what, _) => what,
        };
        *next = Some(Cue {
            id: self.cues,
            what,
            from,
            fade,
        });
        drop(next);
        self.turn();
    }

    /// Replaces the current sound with another, at second `from`. It plays if the player plays.
    pub fn cue(&mut self, sound: &Sound, from: f64) {
        self.place(What::Sound(sound.clone()), from.clamp(0.0, sound.duration()), 0.0);
    }

    /// Fades from the current sound to another, which starts now. The fade takes `seconds`.
    pub fn fade_to(&mut self, sound: &Sound, seconds: f64) {
        self.place(What::Sound(sound.clone()), 0.0, seconds);
    }

    /// Replaces the current sound with a source. `from` is the second that the source is at: the
    /// player does not call [`SoundSource::seek`] for it. If the source has no frames yet, the
    /// player waits for them.
    pub fn cue_source(&mut self, source: impl SoundSource, from: f64) {
        self.place(What::Source(Box::new(source)), from.max(0.0), 0.0);
    }

    /// Fades from the current sound to a source, which starts now. The fade takes `seconds`, also
    /// while the source has no frames. Thus call this when the source has its first frames.
    pub fn fade_to_source(&mut self, source: impl SoundSource, seconds: f64) {
        self.place(What::Source(Box::new(source)), 0.0, seconds);
    }

    /// Moves to second `to` of the sound. A source gets a [`SoundSource::seek`].
    pub fn seek(&mut self, to: f64) {
        match self.loaded.as_ref().map(|loaded| loaded.sound.clone()) {
            Some(Some(sound)) => self.cue(&sound, to),
            Some(None) => self.place(What::Again, to.max(0.0), 0.0),
            None => {}
        }
    }

    /// Removes the sound.
    pub fn clear(&mut self) {
        if self.loaded.is_some() {
            self.place(What::Silence, 0.0, 0.0);
        }
    }

    /// Plays or pauses. At the end of the sound, it plays from the start.
    pub fn set_playing(&mut self, on: bool) {
        if on != self.shared.is_playing() {
            if on && self.loaded.as_ref().is_some_and(|loaded| loaded.ended.is_some()) {
                self.seek(0.0);
            }
            self.turn();
            self.shared.playing.store(on, Relaxed);
            self.turn();
        }
    }

    /// Whether the player has a sound.
    pub fn is_loaded(&self) -> bool {
        self.loaded.is_some()
    }

    pub fn is_playing(&self) -> bool {
        self.shared.is_playing()
    }

    /// Sets the volume, from 0 to 1.
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        self.apply_volume();
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        self.apply_volume();
    }

    fn apply_volume(&self) {
        let volume = if self.muted { 0.0 } else { self.volume };
        self.shared.volume.set(volume.into());
    }

    /// Sets the speed at the same pitch. 1 is the normal speed. The limits are a quarter and four.
    pub fn set_speed(&mut self, speed: f64) {
        if speed.is_finite() {
            self.shared.speed.set(speed.clamp(0.25, 4.0));
        }
    }

    /// The second of the sound that the user hears now. After a seek it is the new place, also while
    /// a source has no frames from there yet.
    pub fn position(&self) -> f64 {
        let Some(loaded) = &self.loaded else { return 0.0 };
        if let Some(ended) = loaded.ended {
            return ended;
        }
        let position = self.voice().map(|voice| voice.position(self.now()));
        let last = loaded.sound.as_ref().map_or(f64::INFINITY, Sound::duration);
        position.unwrap_or(loaded.from).min(last)
    }

    /// The voice of what was cued last, once the feeder has started it.
    fn voice(&self) -> Option<&crate::shared::Voice> {
        let mut voices = self.shared.voices.iter();
        voices.find(|voice| voice.is_live() && voice.cue.load(Relaxed) == self.cues)
    }

    /// Gives the events since the last call. Call it each time the app reads
    /// [`position`](Self::position). On the app's clock, this call moves the sound forward.
    pub fn tick(&mut self) -> Vec<SoundEvent> {
        let now = self.now();
        // a thread needs no reminding
        if let Feeder::Clock(engine, _) = &mut self.feeder {
            engine.turn(now);
        }
        let mut events = Vec::new();
        let voice = self.voice().filter(|_| self.is_playing());
        let heard = voice.map(|voice| (voice.is_dry(now), voice.is_over(now)));
        if let Some((dry, over)) = heard {
            if std::mem::replace(&mut self.told_waiting, dry) != dry {
                events.push(if dry { SoundEvent::Waiting } else { SoundEvent::Resumed });
            }
            let at = self.position();
            if let Some(loaded) = self.loaded.as_mut().filter(|loaded| over && loaded.ended.is_none()) {
                loaded.ended = Some(loaded.sound.as_ref().map_or(at, Sound::duration));
                events.push(SoundEvent::Ended);
            }
        }
        if self.shared.silent.swap(false, Relaxed) && !std::mem::replace(&mut self.told_silent, true) {
            events.push(SoundEvent::NoOutput);
        }
        events
    }

    /// The last 2048 samples that the user heard, `ago` before now, at their volume. Use them to
    /// draw a picture of the sound. The result is empty while nothing plays.
    pub fn heard(&self, ago: Duration) -> Vec<f32> {
        self.shared.heard(self.now(), ago, 2048, false)
    }

    /// As [`heard`](Self::heard), but before the volume and the mute. Use them for a picture that has the
    /// same height at each volume, and that also moves while the sound is off. The fades at a start, at a
    /// stop and between two sounds stay in them.
    pub fn heard_at_full_volume(&self, ago: Duration) -> Vec<f32> {
        self.shared.heard(self.now(), ago, 2048, true)
    }

    /// The number of samples per second in [`heard`](Self::heard) and
    /// [`heard_at_full_volume`](Self::heard_at_full_volume).
    pub fn heard_rate(&self) -> f32 {
        self.shared.rate.load(Relaxed) as f32
    }
}

impl Drop for SoundPlayer {
    fn drop(&mut self) {
        self.shared.playing.store(false, Relaxed);
        self.shared.closing.store(true, Relaxed);
        if let Feeder::Thread(thread) = &self.feeder {
            thread.unpark();
        }
    }
}
