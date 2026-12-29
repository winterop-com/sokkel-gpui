//! The feeder. It takes the sounds that the app cues, and keeps the rings of the voices full. It
//! opens the output, and opens it again after a failure.
//!
//! It runs on its own thread. When nothing plays aloud, it runs on the app's clock. It then makes
//! the sound itself and discards it.

use std::any::Any;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

use crate::feed::{Feed, MOST};
use crate::kernel::Kernel;
use crate::shared::{Cue, RAMP, RING, Shared, VOICES, Voice, What};
use crate::source::{Input, Stream};

/// The rate where no output has one.
pub(crate) const RATE: u32 = 48_000;

/// How much sound is made ahead of the output, in seconds: a slow moment of the machine passes
/// unheard, and a change of speed is heard as soon as that is played.
const AHEAD: f64 = 0.15;

/// The frames made at a time where there is no output.
const PIECE: usize = 480;

const SECOND: u64 = 1_000_000_000;

/// How long the output stays open once nothing plays.
const IDLE: u64 = 20 * SECOND;

/// How long until an output that could not be opened is tried again while something plays.
const RETRY: u64 = 3 * SECOND;

/// How long an open output may ask for nothing before it is opened anew, as after a sleep.
const STALLED: u64 = 2 * SECOND;

/// What can be opened to be heard.
pub(crate) trait Outputs {
    fn open(&mut self, shared: &Arc<Shared>) -> Option<Opened>;
}

pub(crate) struct Opened {
    pub(crate) rate: u32,
    /// Lets the output ask for sound; false where it will not.
    pub(crate) start: Box<dyn FnOnce() -> bool>,
    /// Closes the output as it is dropped.
    pub(crate) held: Box<dyn Any>,
}

pub(crate) struct Engine {
    shared: Arc<Shared>,
    /// None on the app's clock.
    outputs: Option<Box<dyn Outputs>>,
    output: Option<Box<dyn Any>>,
    feeds: [Option<Feed>; VOICES],
    /// The cue that was started last.
    cue: u64,
    kernels: Vec<Arc<Kernel>>,
    rate: u32,
    /// How far the sound is made where no output asks for it.
    made_to: u64,
    /// When something last played, and when the output was opened or failed to.
    active_at: u64,
    opened_at: u64,
}

impl Engine {
    pub(crate) fn new(shared: Arc<Shared>, outputs: Option<Box<dyn Outputs>>) -> Self {
        Self {
            shared,
            outputs,
            output: None,
            feeds: std::array::from_fn(|_| None),
            cue: 0,
            kernels: Vec::new(),
            rate: RATE,
            made_to: 0,
            active_at: 0,
            opened_at: 0,
        }
    }

    /// Does what is due at `now`.
    pub(crate) fn turn(&mut self, now: u64) {
        let playing = self.shared.is_playing();
        if playing {
            self.active_at = now;
        }
        self.mind_the_output(now, playing);
        if self.output.is_none() {
            self.play_to(now);
        }
        self.take_cue();
        self.fill();
    }

    /// Whether nothing is left to do until the app asks for something.
    pub(crate) fn rests(&self) -> bool {
        self.output.is_none() && self.shared.is_still() && self.shared.cue.lock().unwrap().is_none()
    }

    fn mind_the_output(&mut self, now: u64, playing: bool) {
        if self.outputs.is_none() {
            return;
        }
        let asked_at = self.shared.asked_at.load(Relaxed).max(self.opened_at);
        let stalled = playing && now > asked_at + STALLED;
        let broken = self.shared.take_broken();
        if self.output.is_some() && (broken || stalled || now > self.active_at + IDLE) {
            self.output = None;
            self.made_to = now;
            // at once, but not over and over where it breaks as it opens
            if now > self.opened_at + SECOND {
                self.opened_at = 0;
            }
        }
        let due = self.opened_at == 0 || now > self.opened_at + RETRY;
        if self.output.is_none() && playing && due {
            self.open(now);
        }
    }

    fn open(&mut self, now: u64) {
        self.opened_at = now.max(1);
        let opened = self.outputs.as_mut().and_then(|outputs| outputs.open(&self.shared));
        if let Some(opened) = opened {
            self.rate = opened.rate;
            self.shared.rate.store(opened.rate, Relaxed);
            // what the last output was still to play is lost with it, and the rate may differ
            self.wind_back(now);
            if (opened.start)() {
                self.output = Some(opened.held);
                return;
            }
        }
        self.made_to = now;
        self.shared.silent.store(true, Relaxed);
    }

    /// Has each voice go on from what was heard of it last.
    fn wind_back(&mut self, now: u64) {
        for nth in 0..VOICES {
            let voice = &self.shared.voices[nth];
            let Some(mut feed) = self.feeds[nth].take().filter(|_| voice.is_live()) else {
                continue;
            };
            let at = voice.position(now);
            voice.begin(at);
            self.feeds[nth] = feed.take_input().map(|input| self.feed(input, at));
        }
        self.fill();
    }

    /// Makes the sound up to `now` that no output asks for, as if one had.
    fn play_to(&mut self, now: u64) {
        let shared = self.shared.clone();
        if !shared.is_playing() {
            // to its stop at once
            shared.render((RAMP * f64::from(self.rate)) as usize + 1, self.rate, now, |_, _, _| {});
            self.made_to = now;
            return;
        }
        let nanos_each = SECOND as f64 / f64::from(self.rate);
        let due = (now.saturating_sub(self.made_to) as f64 / nanos_each).round();
        let (mut left, mut made) = (due as usize, 0);
        while left > 0 {
            self.fill();
            let piece = left.min(PIECE);
            shared.render(
                piece,
                self.rate,
                self.made_to + (made as f64 * nanos_each) as u64,
                |_, _, _| {},
            );
            (left, made) = (left - piece, made + piece);
        }
        self.made_to = now;
    }

    /// Starts what the app asked for last, once a voice is free.
    fn take_cue(&mut self) {
        let shared = self.shared.clone();
        let free = shared.voices.iter().position(|voice| !voice.is_live());
        let Some(cue) = free.and_then(|_| shared.cue.lock().unwrap().take()) else {
            return;
        };
        let Cue { id, what, from, fade } = cue;
        let input = match what {
            What::Silence => None,
            What::Sound(sound) => Some(Input::Whole(sound)),
            What::Source(source) => Some(Input::Stream(Stream::new(source, from))),
            What::Again => self.take_stream(from),
        };
        self.cue = id;
        let step = 1.0 / (fade.max(RAMP) * f64::from(self.rate));
        for voice in shared.voices.iter().filter(|voice| voice.is_live()) {
            let going = voice.target.get() <= 0.0;
            // one that is on its way out already goes no slower for it
            voice.step.set(if going { voice.step.get().max(step) } else { step });
            voice.target.set(0.0);
        }
        if let (Some(nth), Some(input)) = (free, input) {
            let mut feed = self.feed(input, from);
            let voice = &shared.voices[nth];
            voice.begin(from);
            feed.fill(voice, self.ahead(), shared.speed.get());
            voice.go(id, step);
            self.feeds[nth] = Some(feed);
        }
    }

    /// Takes the source from the voice of the last cue, which fades with what it has, and has it go
    /// to second `to`.
    fn take_stream(&mut self, to: f64) -> Option<Input> {
        let last = |voice: &Voice| voice.is_live() && voice.cue.load(Relaxed) == self.cue;
        let nth = self.shared.voices.iter().position(last)?;
        let Some(Input::Stream(mut stream)) = self.feeds[nth].as_mut()?.take_input() else {
            return None;
        };
        stream.seek(to);
        Some(Input::Stream(stream))
    }

    fn feed(&mut self, input: Input, from: f64) -> Feed {
        let rates = (input.rate(), self.rate);
        if rates.0 == rates.1 {
            return Feed::new(input, from, None);
        }
        let known = self.kernels.iter().find(|kernel| kernel.rates == rates).cloned();
        let kernel = known.unwrap_or_else(|| {
            let kernel = Arc::new(Kernel::new(rates.0, rates.1));
            self.kernels.push(kernel.clone());
            kernel
        });
        Feed::new(input, from, Some(kernel))
    }

    fn ahead(&self) -> usize {
        let most = self.shared.most.load(Relaxed);
        ((AHEAD * f64::from(self.rate)) as usize).max(most * 3).min(RING - MOST)
    }

    fn fill(&mut self) {
        let (ahead, speed) = (self.ahead(), self.shared.speed.get());
        for (voice, feed) in self.shared.voices.iter().zip(&mut self.feeds) {
            if !voice.is_live() {
                *feed = None;
            } else if let Some(feed) = feed {
                feed.fill(voice, ahead, speed);
            }
        }
    }
}
