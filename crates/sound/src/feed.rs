//! A sound on its way to a voice. The feed reads it from its position, and stretches it to the
//! requested speed at the same pitch. It then changes it to the rate of the output. Each frame has
//! its second in the sound.

use std::num::{NonZeroU16, NonZeroU32};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

use wsola::TimeStretch;

use crate::kernel::Kernel;
use crate::shared::Voice;
use crate::source::Input;

/// Frames read of a sound at a time.
const BLOCK: usize = 256;

/// The most frames made at a time.
pub(crate) const MOST: usize = 4096;

/// Frames with the second of the sound they are from.
type Frames = Vec<([f32; 2], f64)>;

pub(crate) struct Feed {
    /// None once a later voice reads the same source.
    input: Option<Input>,
    /// The next frame of the sound that is read.
    next: usize,
    stretch: Option<Stretch>,
    /// It has given frames to its voice.
    begun: bool,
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
    pub(crate) fn new(input: Input, from: f64, kernel: Option<Arc<Kernel>>) -> Self {
        let next = input.nearest(from);
        // what the kernel reads before the first frame
        let before = kernel.as_ref().map_or(0, |kernel| kernel.reach - 1);
        let start = input.second(next);
        Self {
            input: Some(input),
            next,
            stretch: None,
            begun: false,
            read: false,
            closed: false,
            done: false,
            kernel,
            held: vec![([0.0; 2], start); before],
            place: before as f64,
            made: Vec::new(),
        }
    }

    /// Lets go of what it reads. Its voice gets nothing more.
    pub(crate) fn take_input(&mut self) -> Option<Input> {
        self.done = true;
        self.input.take()
    }

    /// Writes to a voice until `ahead` frames wait there, the sound is at its end, or its source
    /// has nothing yet.
    pub(crate) fn fill(&mut self, voice: &Voice, ahead: usize, speed: f64) {
        while !self.done && voice.ahead() < ahead {
            let waits = !self.make(speed);
            if let Some((_, at)) = self.made.first().filter(|_| !self.begun) {
                self.begun = true;
                if matches!(self.input, Some(Input::Stream(_))) {
                    voice.starts_at(*at);
                }
            }
            voice.write(&self.made);
            voice.waiting.store(waits, Relaxed);
            if self.done {
                voice.finish();
            }
            if waits {
                return;
            }
        }
    }

    /// Makes the next few frames at the output's rate. Says false where the source has none yet.
    fn make(&mut self, speed: f64) -> bool {
        self.made.clear();
        let Some(kernel) = self.kernel.clone() else {
            let more = self.read_on(speed);
            self.made.append(&mut self.held);
            self.done = self.read;
            return more;
        };
        while !self.reaches(&kernel) {
            if !self.read {
                if !self.read_on(speed) {
                    return false;
                }
            } else if !self.closed {
                // silence after the last frame, for the kernel to read
                let input = self.input.as_ref();
                let end = input.map_or(0.0, |input| input.second(input.end().unwrap_or(self.next)));
                self.held.extend(std::iter::repeat_n(([0.0; 2], end), kernel.reach));
                self.closed = true;
            } else {
                self.done = true;
                return true;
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
        true
    }

    /// Whether all is there that the output's next frame is read from.
    fn reaches(&self, kernel: &Kernel) -> bool {
        self.place as usize + kernel.reach < self.held.len()
    }

    /// Reads on in the sound, at the speed asked for, into `held`. Says false where the source has
    /// nothing yet.
    fn read_on(&mut self, speed: f64) -> bool {
        let (Some(input), held) = (self.input.as_mut().filter(|_| !self.read), &mut self.held) else {
            return true;
        };
        let to = (self.next + BLOCK).min(input.read_to(self.next + BLOCK));
        if to == self.next && input.end().is_none() && self.stretch.is_none() {
            return false;
        }
        if speed != 1.0 && self.stretch.is_none() {
            self.stretch = Stretch::new(input, self.next);
        }
        // back at its own speed it stays stretched, by nothing, until it is cued anew: leaving off
        // in the middle could be heard
        if let Some(stretch) = &mut self.stretch {
            let step = stretch.read_on(input, speed, held);
            self.read = step == Step::Last;
            return step != Step::Waiting;
        }
        held.extend((self.next..to).map(|at| (input.frame(at), input.second(at))));
        self.next = to;
        self.read = input.end() == Some(to);
        true
    }
}

/// What came of one step of a stretched sound.
#[derive(PartialEq, Eq)]
enum Step {
    More,
    Last,
    /// The source has too little for a step yet.
    Waiting,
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
    fn new(input: &Input, from: usize) -> Option<Self> {
        let channels = input.channels();
        let pieces = TimeStretch::new(NonZeroU32::new(input.rate())?, NonZeroU16::new(channels as u16)?).ok()?;
        let hop = pieces.min_output_buff_size() / channels;
        Some(Self {
            pieces,
            hop,
            began: from,
            pushed: from,
            ideal: 0.0,
            first: true,
            at: input.second(from),
            given: Vec::new(),
            out: vec![0.0; hop * channels],
        })
    }

    /// Reads one step on.
    fn read_on(&mut self, input: &mut Input, speed: f64, held: &mut Frames) -> Step {
        let least = self.began + self.hop * 2;
        if self.first && input.read_to(least) < least && input.end().is_none() {
            return Step::Waiting;
        }
        self.pieces.set_tempo(speed as f32);
        while self.pieces.pull(&mut self.out).is_err() {
            let there = input.read_to(self.pushed + self.hop);
            let Some(end) = input.end() else {
                if there < self.pushed + self.hop {
                    return Step::Waiting;
                }
                self.push(input, there);
                continue;
            };
            if self.pushed < end {
                self.push(input, end);
            } else if self.first && end - self.began < self.hop * 2 {
                // too short a rest to be cut in pieces
                held.extend((self.began..end).map(|at| (input.frame(at), input.second(at))));
                return Step::Last;
            } else {
                self.pieces.set_draining();
            }
        }
        // a piece is laid over the end of the one before it, so a step ends where its piece's own
        // first half does
        let end = input.second(self.began + self.hop) + self.ideal / f64::from(input.rate());
        let last = input.end().map_or(f64::INFINITY, |end| input.second(end));
        let end = end.min(last).max(self.at);
        let channels = input.channels();
        for (nth, sample) in self.out.chunks_exact(channels).enumerate() {
            let share = nth as f64 / self.hop as f64;
            let mut frame = [sample[0], sample[channels - 1]];
            if self.first {
                // the first piece comes up from nothing: under it goes the sound itself, so that
                // where a change of speed begins cannot be heard
                let under = 0.5 + 0.5 * (std::f64::consts::PI * share).cos();
                let own = input.frame(self.began + nth);
                frame = [0, 1].map(|side| frame[side] + own[side] * under as f32);
            }
            held.push((frame, self.at + (end - self.at) * share));
        }
        self.at = end;
        self.first = false;
        self.ideal += self.hop as f64 * f64::from(self.pieces.tempo());
        // the last pull of a drained one gives its tail and leaves nothing
        match input.end() {
            Some(end) if self.pushed >= end && self.pieces.buffered() == 0 => Step::Last,
            _ => Step::More,
        }
    }

    /// Hands on the next frames of the `there` that there are.
    fn push(&mut self, input: &Input, there: usize) {
        let to = (self.pushed + self.hop).min(there);
        self.given.clear();
        for at in self.pushed..to {
            let frame = input.frame(at);
            self.given.extend(&frame[..input.channels()]);
        }
        self.pieces.push(&self.given);
        self.pushed = to;
    }
}
