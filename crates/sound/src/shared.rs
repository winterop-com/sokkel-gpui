//! The data that the app, the feeder and the output share, only in atomics. The callback of the
//! output takes no lock, allocates nothing and never waits.
//!
//! The feeder writes the ring of a voice, and the callback reads it. A voice is one part of a
//! sound. A seek, another song or a crossfade is a new voice, which becomes louder while the
//! earlier voices fade.

use std::sync::Mutex;
use std::sync::atomic::Ordering::{Acquire, Relaxed, Release};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, fence};
use std::time::{Duration, Instant};

use crate::{Sound, SoundSource};

/// The frames a voice's ring holds: a third of a second at 48,000 a second.
pub(crate) const RING: usize = 1 << 14;

/// Two that fade into each other, and room for a seek or two before the last have gone.
pub(crate) const VOICES: usize = 4;

/// The frames kept of what was played, for a picture of the sound: two seconds at 48,000 and more.
const TAP: usize = 1 << 17;

/// How long after the last sample, in nanoseconds, nothing is heard any more.
const QUIET: u64 = 250_000_000;

/// How long a start, a stop, a seek and a change of the volume take, so that none is a click.
pub(crate) const RAMP: f64 = 0.005;

/// The share of the last sample that is left a frame later where a sound breaks off.
const DECAY: f32 = 0.98;

/// A number that is set in one thread and read in another.
pub(crate) struct Real(AtomicU64);

impl Real {
    fn new(value: f64) -> Self {
        Self(AtomicU64::new(value.to_bits()))
    }

    pub(crate) fn get(&self) -> f64 {
        f64::from_bits(self.0.load(Relaxed))
    }

    pub(crate) fn set(&self, value: f64) {
        self.0.store(value.to_bits(), Relaxed);
    }
}

fn number(cell: &AtomicU32) -> f32 {
    f32::from_bits(cell.load(Relaxed))
}

/// Something that rises steadily over a stretch of time, written by one thread and read whole by
/// others: a reader that meets a half-written one reads again.
struct Stamp {
    turn: AtomicUsize,
    from: Real,
    to: Real,
    /// When the stretch is heard, in nanoseconds of the player's clock, and for how long.
    at: AtomicU64,
    lasting: AtomicU64,
}

impl Stamp {
    fn new() -> Self {
        Self {
            turn: AtomicUsize::new(0),
            from: Real::new(0.0),
            to: Real::new(0.0),
            at: AtomicU64::new(0),
            lasting: AtomicU64::new(0),
        }
    }

    fn write(&self, from: f64, to: f64, at: u64, lasting: u64) {
        let turn = self.turn.load(Relaxed);
        self.turn.store(turn + 1, Relaxed);
        fence(Release);
        self.from.set(from);
        self.to.set(to);
        self.at.store(at, Relaxed);
        self.lasting.store(lasting, Relaxed);
        self.turn.store(turn + 2, Release);
    }

    fn read(&self) -> (f64, f64, u64, u64) {
        loop {
            let before = self.turn.load(Acquire);
            let read = (
                self.from.get(),
                self.to.get(),
                self.at.load(Relaxed),
                self.lasting.load(Relaxed),
            );
            fence(Acquire);
            if before.is_multiple_of(2) && self.turn.load(Relaxed) == before {
                return read;
            }
            std::hint::spin_loop();
        }
    }

    /// Where it is at `now`: at its end once the stretch is over, and before its start as far back
    /// as the stretch is still to be heard.
    fn at(&self, now: u64) -> f64 {
        let (from, to, at, lasting) = self.read();
        if now >= at + lasting {
            return to;
        }
        from + (to - from) * (now as f64 - at as f64) / lasting as f64
    }

    fn is_over(&self, now: u64) -> bool {
        let (_, _, at, lasting) = self.read();
        now >= at + lasting
    }
}

/// Two samples and the second of the sound they are from.
struct Frame {
    left: AtomicU32,
    right: AtomicU32,
    at: Real,
}

pub(crate) struct Voice {
    ring: Box<[Frame]>,
    /// How many frames the feeder has written and the output has read since the voice began.
    written: AtomicUsize,
    read: AtomicUsize,
    /// How many there are in all, once the feeder has come to the sound's end.
    total: AtomicUsize,
    /// Its source had no more frames when it was last asked.
    pub(crate) waiting: AtomicBool,
    /// It is the output's until the output lets it go, and then the feeder's.
    live: AtomicBool,
    /// Which of the app's cues it plays.
    pub(crate) cue: AtomicU64,
    /// The second it began at, or went on from last.
    from: Real,
    /// How loud it is, where that is going, and how far it moves in a frame.
    gain: Real,
    pub(crate) target: Real,
    pub(crate) step: Real,
    /// Comes up again after the feeder fell behind, and what was heard last, to die away from.
    soft: Real,
    last: [Real; 2],
    clock: Stamp,
}

impl Voice {
    fn new() -> Self {
        let frame = || Frame {
            left: AtomicU32::new(0),
            right: AtomicU32::new(0),
            at: Real::new(0.0),
        };
        Self {
            ring: std::iter::repeat_with(frame).take(RING).collect(),
            written: AtomicUsize::new(0),
            read: AtomicUsize::new(0),
            total: AtomicUsize::new(usize::MAX),
            waiting: AtomicBool::new(false),
            live: AtomicBool::new(false),
            cue: AtomicU64::new(0),
            from: Real::new(0.0),
            gain: Real::new(0.0),
            target: Real::new(0.0),
            step: Real::new(1.0),
            soft: Real::new(1.0),
            last: [Real::new(0.0), Real::new(0.0)],
            clock: Stamp::new(),
        }
    }

    pub(crate) fn is_live(&self) -> bool {
        self.live.load(Acquire)
    }

    /// Empties it for a sound from second `from` on. The feeder's, while nothing reads the voice.
    pub(crate) fn begin(&self, from: f64) {
        self.written.store(0, Relaxed);
        self.read.store(0, Relaxed);
        self.total.store(usize::MAX, Relaxed);
        self.waiting.store(false, Relaxed);
        self.from.set(from);
        self.soft.set(1.0);
        self.last.iter().for_each(|last| last.set(0.0));
        self.clock.write(from, from, 0, 0);
    }

    /// Its first frame is from second `at`, which may be before the one that was asked for. Said
    /// before that frame is written.
    pub(crate) fn starts_at(&self, at: f64) {
        self.from.set(at.min(self.from.get()));
    }

    /// Hands a voice that was begun and filled to the output.
    pub(crate) fn go(&self, cue: u64, step: f64) {
        self.cue.store(cue, Relaxed);
        self.gain.set(0.0);
        self.target.set(1.0);
        self.step.set(step);
        self.live.store(true, Release);
    }

    /// How many frames wait to be read.
    pub(crate) fn ahead(&self) -> usize {
        self.written.load(Relaxed) - self.read.load(Acquire)
    }

    pub(crate) fn write(&self, frames: &[([f32; 2], f64)]) {
        let written = self.written.load(Relaxed);
        for (nth, ([left, right], at)) in frames.iter().enumerate() {
            let frame = &self.ring[(written + nth) % RING];
            frame.left.store(left.to_bits(), Relaxed);
            frame.right.store(right.to_bits(), Relaxed);
            frame.at.set(*at);
        }
        self.written.store(written + frames.len(), Release);
    }

    /// The feeder has written all there is.
    pub(crate) fn finish(&self) {
        self.total.store(self.written.load(Relaxed), Release);
    }

    /// The second of the sound that is heard at `now`.
    pub(crate) fn position(&self, now: u64) -> f64 {
        self.clock.at(now).max(self.from.get())
    }

    /// Whether the last of it has been heard.
    pub(crate) fn is_over(&self, now: u64) -> bool {
        self.read.load(Acquire) == self.total.load(Acquire) && self.clock.is_over(now)
    }

    /// Whether all has been heard that its source has given so far.
    pub(crate) fn is_dry(&self, now: u64) -> bool {
        self.waiting.load(Relaxed) && self.ahead() == 0 && self.clock.is_over(now)
    }
}

/// What a cue plays.
pub(crate) enum What {
    Silence,
    Sound(Sound),
    Source(Box<dyn SoundSource>),
    /// The source that plays already, from another place.
    Again,
}

/// What the app asks the feeder to play next.
pub(crate) struct Cue {
    pub(crate) id: u64,
    pub(crate) what: What,
    pub(crate) from: f64,
    /// How long it comes up and the one before it goes, in seconds.
    pub(crate) fade: f64,
}

/// Nothing is wrong with the output; it has to be opened anew.
const SOUND: u8 = 0;
const BROKEN: u8 = 1;

pub(crate) struct Shared {
    began: Instant,
    pub(crate) voices: [Voice; VOICES],
    /// Between the app and the feeder; the output never looks at it.
    pub(crate) cue: Mutex<Option<Cue>>,
    pub(crate) playing: AtomicBool,
    pub(crate) closing: AtomicBool,
    pub(crate) volume: Real,
    pub(crate) speed: Real,
    /// 1 while it plays, 0 once it stands still, and between the two as it starts and stops.
    gate: Real,
    /// The volume as it is heard, on its way to the one that is set.
    loud: Real,
    state: AtomicU8,
    /// No output could be opened; set until the app has heard of it.
    pub(crate) silent: AtomicBool,
    /// When the output last asked for sound, and the most frames it asked for at a time.
    pub(crate) asked_at: AtomicU64,
    pub(crate) most: AtomicUsize,
    /// What was played, at its volume.
    tap: Box<[AtomicU32]>,
    /// The same before the volume.
    full: Box<[AtomicU32]>,
    tapped: AtomicUsize,
    tap_clock: Stamp,
    pub(crate) rate: AtomicU32,
}

impl Shared {
    pub(crate) fn new(began: Instant) -> Self {
        let kept = || std::iter::repeat_with(|| AtomicU32::new(0)).take(TAP).collect();
        Self {
            began,
            voices: std::array::from_fn(|_| Voice::new()),
            cue: Mutex::new(None),
            playing: AtomicBool::new(false),
            closing: AtomicBool::new(false),
            volume: Real::new(1.0),
            speed: Real::new(1.0),
            gate: Real::new(0.0),
            loud: Real::new(1.0),
            state: AtomicU8::new(SOUND),
            silent: AtomicBool::new(false),
            asked_at: AtomicU64::new(0),
            most: AtomicUsize::new(0),
            tap: kept(),
            full: kept(),
            tapped: AtomicUsize::new(0),
            tap_clock: Stamp::new(),
            rate: AtomicU32::new(crate::engine::RATE),
        }
    }

    /// A moment on the player's clock, in nanoseconds.
    pub(crate) fn nanos(&self, now: Instant) -> u64 {
        now.saturating_duration_since(self.began).as_nanos() as u64
    }

    /// The output has to be opened anew.
    pub(crate) fn broken(&self) {
        self.state.store(BROKEN, Relaxed);
    }

    pub(crate) fn take_broken(&self) -> bool {
        self.state.swap(SOUND, Relaxed) == BROKEN
    }

    pub(crate) fn is_playing(&self) -> bool {
        self.playing.load(Relaxed)
    }

    /// Whether it has come to a stop.
    pub(crate) fn is_still(&self) -> bool {
        !self.is_playing() && self.gate.get() <= 0.0
    }

    /// Makes the next `frames` frames at `rate` a second, which are heard from `at` on, and gives
    /// each to `put` by its place, left and right.
    pub(crate) fn render(&self, frames: usize, rate: u32, at: u64, mut put: impl FnMut(usize, f32, f32)) {
        let playing = self.is_playing();
        let step = 1.0 / (RAMP * f64::from(rate));
        let toward = |value: f64, target: f64| value + (target - value).clamp(-step, step);
        let (mut gate, mut loud) = (self.gate.get(), self.loud.get());
        let (volume, was_still) = (self.volume.get(), gate <= 0.0);
        if was_still {
            loud = volume;
        }
        let mut voices: [Option<Reading>; VOICES] = std::array::from_fn(|nth| Reading::of(&self.voices[nth]));
        let tapped = self.tapped.load(Relaxed);
        for nth in 0..frames {
            gate = toward(gate, f64::from(u8::from(playing)));
            loud = toward(loud, volume);
            let mut mixed = [0.0f32; 2];
            if gate > 0.0 {
                for voice in voices.iter_mut().flatten() {
                    let heard = voice.next(step);
                    mixed = [mixed[0] + heard[0], mixed[1] + heard[1]];
                }
            }
            let gain = (gate * loud) as f32;
            let [left, right] = mixed.map(|sample| (sample * gain).clamp(-1.0, 1.0));
            put(nth, left, right);
            let one = |left: f32, right: f32| ((left + right) / 2.0).to_bits();
            let place = (tapped + nth) % TAP;
            self.tap[place].store(one(left, right), Relaxed);
            let [left, right] = mixed.map(|sample| (sample * gate as f32).clamp(-1.0, 1.0));
            self.full[place].store(one(left, right), Relaxed);
        }
        let nanos = |frames: usize| (frames as f64 * 1e9 / f64::from(rate)) as u64;
        for voice in voices.into_iter().flatten() {
            voice.leave(at, nanos, was_still, gate <= 0.0);
        }
        self.gate.set(gate);
        self.loud.set(loud);
        self.tapped.store(tapped + frames, Relaxed);
        self.tap_clock
            .write(tapped as f64, (tapped + frames) as f64, at, nanos(frames));
    }

    /// The last `count` samples that were heard `ago` before `now`, both channels as one; none
    /// where nothing was played just then. With `full`, they are those before the volume.
    pub(crate) fn heard(&self, now: u64, ago: Duration, count: usize, full: bool) -> Vec<f32> {
        let tap = if full { &self.full } else { &self.tap };
        let (_, _, at, lasting) = self.tap_clock.read();
        if now > at + lasting + QUIET {
            return Vec::new();
        }
        let now = now.saturating_sub(ago.as_nanos() as u64);
        let end = self.tap_clock.at(now).max(0.0) as usize;
        let oldest = self.tapped.load(Relaxed).saturating_sub(TAP / 2);
        let from = end.saturating_sub(count).max(oldest);
        (from..end).map(|at| number(&tap[at % TAP])).collect()
    }
}

/// A voice as the output reads it, for one call of the callback.
struct Reading<'a> {
    voice: &'a Voice,
    read: usize,
    written: usize,
    total: usize,
    gain: f64,
    target: f64,
    step: f64,
    soft: f64,
    last: [f32; 2],
    /// The first and the last second read.
    span: Option<(f64, f64)>,
}

impl<'a> Reading<'a> {
    fn of(voice: &'a Voice) -> Option<Self> {
        voice.is_live().then(|| Self {
            voice,
            read: voice.read.load(Relaxed),
            // the total first: once it is there, so is every frame of it
            total: voice.total.load(Acquire),
            written: voice.written.load(Acquire),
            gain: voice.gain.get(),
            target: voice.target.get(),
            step: voice.step.get(),
            soft: voice.soft.get(),
            last: [voice.last[0].get() as f32, voice.last[1].get() as f32],
            span: None,
        })
    }

    fn next(&mut self, step: f64) -> [f32; 2] {
        // also with nothing to play, or one that waits for its source would never fade out
        self.gain += (self.target - self.gain).clamp(-self.step, self.step);
        if self.read == self.written {
            // at its end, or the feeder is late: what was heard last dies away
            self.soft = 0.0;
            self.last = self.last.map(|last| last * DECAY);
            return self.last;
        }
        let frame = &self.voice.ring[self.read % RING];
        self.read += 1;
        self.soft = (self.soft + step).min(1.0);
        let gain = (self.gain * self.soft) as f32;
        let at = frame.at.get();
        self.span = Some((self.span.map_or(at, |(from, _)| from), at));
        self.last = [number(&frame.left) * gain, number(&frame.right) * gain];
        self.last
    }

    /// Writes down how far it was read, and lets the voice go once it has faded out.
    fn leave(self, at: u64, nanos: impl Fn(usize) -> u64, was_still: bool, still: bool) {
        let voice = self.voice;
        if let Some((from, to)) = self.span {
            let frames = self.read - voice.read.load(Relaxed);
            // to where the frame after the last one is
            let to = to + (to - from) / (frames.max(2) - 1) as f64;
            voice.clock.write(from, to, at, nanos(frames));
            if was_still {
                // it stands there until that is heard
                voice.from.set(from);
            }
        }
        voice.gain.set(self.gain);
        voice.soft.set(self.soft);
        voice.last[0].set(self.last[0].into());
        voice.last[1].set(self.last[1].into());
        voice.read.store(self.read, Release);
        let quiet = self.last.iter().all(|last| last.abs() < 1e-4);
        let gone = still || (quiet && (self.gain <= 0.0 || self.read == self.total));
        if self.target <= 0.0 && gone {
            voice.live.store(false, Release);
        }
    }
}
