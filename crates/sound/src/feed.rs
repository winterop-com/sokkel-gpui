//! A sound on its way to a voice. The feed reads it from its position, and stretches it to the
//! requested speed at the same pitch. It then changes it to the rate of the output. Each frame has
//! its second in the sound.

use std::num::{NonZeroU16, NonZeroU32};
use std::sync::Arc;

use wsola::TimeStretch;

use crate::Sound;
use crate::kernel::Kernel;
use crate::shared::Voice;

/// Frames read of a sound at a time.
const BLOCK: usize = 256;

/// The most frames made at a time.
pub(crate) const MOST: usize = 4096;

/// Frames with the second of the sound they are from.
type Frames = Vec<([f32; 2], f64)>;

pub(crate) struct Feed {
    sound: Sound,
    /// The next frame of the sound that is read.
    next: usize,
    stretch: Option<Stretch>,
    /// All of the sound is in `held`.
    read: bool,
    /// So is the silence after it.
    closed: bool,
    done: bool,
    /// None where the output has the sound's own rate.
    kernel: Option<Arc<Kernel>>,
    /// Frames at the sound's rate, and the place in them of the output's next.
    held: Frames,
    place: f64,
    made: Frames,
}

impl Feed {
    pub(crate) fn new(sound: Sound, from: f64, kernel: Option<Arc<Kernel>>) -> Self {
        let next = (from.max(0.0) * f64::from(sound.rate)).round() as usize;
        let next = next.min(sound.len());
        // what the kernel reads before the first frame
        let before = kernel.as_ref().map_or(0, |kernel| kernel.reach - 1);
        let start = next as f64 / f64::from(sound.rate);
        Self {
            sound,
            next,
            stretch: None,
            read: false,
            closed: false,
            done: false,
            kernel,
            held: vec![([0.0; 2], start); before],
            place: before as f64,
            made: Vec::new(),
        }
    }

    pub(crate) fn sound(&self) -> &Sound {
        &self.sound
    }

    /// Writes to a voice until `ahead` frames wait there, or the sound is at its end.
    pub(crate) fn fill(&mut self, voice: &Voice, ahead: usize, speed: f64) {
        while !self.done && voice.ahead() < ahead {
            self.make(speed);
            voice.write(&self.made);
            if self.done {
                voice.finish();
            }
        }
    }

    /// Makes the next few frames at the output's rate.
    fn make(&mut self, speed: f64) {
        self.made.clear();
        let Some(kernel) = self.kernel.clone() else {
            self.read_on(speed);
            self.made.append(&mut self.held);
            self.done = self.read;
            return;
        };
        while !self.reaches(&kernel) {
            if !self.read {
                self.read_on(speed);
            } else if !self.closed {
                // silence after the last frame, for the kernel to read
                let end = ([0.0; 2], self.sound.duration());
                self.held.extend(std::iter::repeat_n(end, kernel.reach));
                self.closed = true;
            } else {
                self.done = true;
                return;
            }
        }
        let (from, to) = kernel.rates;
        let stride = f64::from(from) / f64::from(to);
        while self.reaches(&kernel) && self.made.len() < MOST {
            let at = self.place as usize;
            let around = &self.held[at + 1 - kernel.reach..=at + kernel.reach];
            let sample = kernel.read(around, self.place - at as f64);
            self.made.push((sample, self.held[at].1));
            self.place += stride;
        }
        let past = (self.place as usize + 1 - kernel.reach).min(self.held.len());
        self.held.drain(..past);
        self.place -= past as f64;
    }

    /// Whether all is there that the output's next frame is read from.
    fn reaches(&self, kernel: &Kernel) -> bool {
        self.place as usize + kernel.reach < self.held.len()
    }

    /// Reads on in the sound, at the speed asked for, into `held`.
    fn read_on(&mut self, speed: f64) {
        if self.read {
            return;
        }
        let (sound, held) = (&self.sound, &mut self.held);
        if speed != 1.0 && self.stretch.is_none() {
            self.stretch = Stretch::new(sound, self.next);
        }
        // back at its own speed it stays stretched, by nothing, until it is cued anew: leaving off
        // in the middle could be heard
        if let Some(stretch) = &mut self.stretch {
            self.read = !stretch.read_on(sound, speed, held);
            return;
        }
        let to = (self.next + BLOCK).min(sound.len());
        let rate = f64::from(sound.rate);
        held.extend((self.next..to).map(|at| (sound.frame(at), at as f64 / rate)));
        self.next = to;
        self.read = to == sound.len();
    }
}

/// The sound from one frame on, laid closer or further apart by overlapping pieces that fit.
struct Stretch {
    pieces: TimeStretch,
    /// The frames of one step, what a pull gives.
    hop: usize,
    began: usize,
    pushed: usize,
    /// Where in the sound the next piece belongs, from where it began.
    ideal: f64,
    first: bool,
    /// The second the last step ended at.
    at: f64,
    given: Vec<f32>,
    out: Vec<f32>,
}

impl Stretch {
    fn new(sound: &Sound, from: usize) -> Option<Self> {
        let channels = sound.channels();
        let pieces = TimeStretch::new(NonZeroU32::new(sound.rate)?, NonZeroU16::new(channels as u16)?).ok()?;
        let hop = pieces.min_output_buff_size() / channels;
        Some(Self {
            pieces,
            hop,
            began: from,
            pushed: from,
            ideal: 0.0,
            first: true,
            at: from as f64 / f64::from(sound.rate),
            given: Vec::new(),
            out: vec![0.0; hop * channels],
        })
    }

    /// Reads one step on. Says whether there is more.
    fn read_on(&mut self, sound: &Sound, speed: f64, held: &mut Frames) -> bool {
        self.pieces.set_tempo(speed as f32);
        while self.pieces.pull(&mut self.out).is_err() {
            if self.pushed < sound.len() {
                self.push(sound);
            } else if self.first && sound.len() - self.began < self.hop * 2 {
                // too short a rest to be cut in pieces
                let rate = f64::from(sound.rate);
                held.extend((self.began..sound.len()).map(|at| (sound.frame(at), at as f64 / rate)));
                return false;
            } else {
                self.pieces.set_draining();
            }
        }
        let rate = f64::from(sound.rate);
        // a piece is laid over the end of the one before it, so a step ends where its piece's own
        // first half does
        let end = ((self.began + self.hop) as f64 + self.ideal) / rate;
        let end = end.min(sound.duration()).max(self.at);
        let channels = sound.channels();
        for (nth, sample) in self.out.chunks_exact(channels).enumerate() {
            let share = nth as f64 / self.hop as f64;
            let mut frame = [sample[0], sample[channels - 1]];
            if self.first {
                // the first piece comes up from nothing: under it goes the sound itself, so that
                // where a change of speed begins cannot be heard
                let under = 0.5 + 0.5 * (std::f64::consts::PI * share).cos();
                let own = sound.frame(self.began + nth);
                frame = [0, 1].map(|side| frame[side] + own[side] * under as f32);
            }
            held.push((frame, self.at + (end - self.at) * share));
        }
        self.at = end;
        self.first = false;
        self.ideal += self.hop as f64 * f64::from(self.pieces.tempo());
        // the last pull of a drained one gives its tail and leaves nothing
        self.pushed < sound.len() || self.pieces.buffered() > 0
    }

    fn push(&mut self, sound: &Sound) {
        let to = (self.pushed + self.hop).min(sound.len());
        self.given.clear();
        for at in self.pushed..to {
            let frame = sound.frame(at);
            self.given.extend(&frame[..sound.channels()]);
        }
        self.pieces.push(&self.given);
        self.pushed = to;
    }
}
