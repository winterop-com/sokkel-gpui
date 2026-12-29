//! Sound that the app gives in pieces while it plays, and the frames of it that the feeder holds.

use std::collections::VecDeque;

use crate::Sound;

/// Sound that comes in pieces while it plays: a long recording, a file from the network or a radio
/// station. The player holds only a few seconds of it.
///
/// The thread that feeds the output calls these functions, so none of them may wait. The app gets
/// and decodes the sound on a thread of its own, and puts it in a buffer that [`read`](Self::read)
/// empties. In a test, the app's own thread calls them.
pub trait SoundSource: Send + 'static {
    /// The number of frames per second. It stays the same.
    fn rate(&self) -> u32;

    /// 1 or 2. It stays the same.
    fn channels(&self) -> usize;

    /// Writes the next frames to the start of `out`, as many as there are room and data for. A
    /// frame has one sample for each channel, the left one first.
    fn read(&mut self, out: &mut [f32]) -> SoundRead;

    /// Goes to second `to`. The next [`read`](Self::read) gives frames from there, or
    /// [`SoundRead::Waiting`] until they are ready, but no frames from before the call. The player
    /// calls this only for [`SoundPlayer::seek`](crate::SoundPlayer::seek) and for a start after
    /// the end.
    fn seek(&mut self, to: f64);

    /// The second of the first frame that [`read`](Self::read) gave after the last
    /// [`seek`](Self::seek), or since the start. A source needs this only if it can be at a
    /// different place than the one asked for, such as the start of a packet.
    fn starts_at(&self) -> Option<f64> {
        None
    }
}

/// The answer of a [`SoundSource`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundRead {
    /// The number of frames that it wrote.
    Frames(usize),
    /// There are no frames yet. The player asks again after a few milliseconds.
    Waiting,
    /// There are no more frames.
    End,
}

/// The frames asked of a source at a time.
const BLOCK: usize = 512;

/// The seconds held of what a source gave. Where the output is opened anew, the player goes back to
/// what was heard last. That is enough for the highest speed and for slow headphones.
const HELD: f64 = 3.0;

/// A source, with the last frames that it gave. They are counted from its last seek.
pub(crate) struct Stream {
    source: Box<dyn SoundSource>,
    rate: u32,
    channels: usize,
    /// The second of frame 0.
    starts: f64,
    held: VecDeque<[f32; 2]>,
    /// How many frames came before those that are held.
    gone: usize,
    over: bool,
    given: Vec<f32>,
}

impl Stream {
    pub(crate) fn new(source: Box<dyn SoundSource>, from: f64) -> Self {
        let channels = source.channels().clamp(1, 2);
        Self {
            rate: source.rate().max(1),
            source,
            channels,
            starts: from,
            held: VecDeque::new(),
            gone: 0,
            over: false,
            given: vec![0.0; BLOCK * channels],
        }
    }

    pub(crate) fn seek(&mut self, to: f64) {
        self.source.seek(to);
        self.starts = to;
        self.held.clear();
        self.gone = 0;
        self.over = false;
    }

    fn len(&self) -> usize {
        self.gone + self.held.len()
    }

    #[cfg(test)]
    pub(crate) fn held_after(&mut self, count: usize) -> usize {
        self.read_to(count);
        self.held.len()
    }

    /// Asks the source until there are `count` frames, or it has no more for now.
    fn read_to(&mut self, count: usize) {
        while !self.over && self.len() < count {
            let frames = match self.source.read(&mut self.given) {
                SoundRead::Frames(frames) => frames.min(BLOCK),
                SoundRead::Waiting => 0,
                SoundRead::End => {
                    self.over = true;
                    0
                }
            };
            if frames == 0 {
                return;
            }
            if self.len() == 0 {
                self.starts = self.source.starts_at().unwrap_or(self.starts);
            }
            // a sample that is no number would never fade
            let sound = |sample: f32| if sample.is_finite() { sample } else { 0.0 };
            let given = self.given.chunks_exact(self.channels).take(frames);
            self.held
                .extend(given.map(|frame| [sound(frame[0]), sound(frame[self.channels - 1])]));
            let past = self.held.len().saturating_sub((HELD * f64::from(self.rate)) as usize);
            self.held.drain(..past);
            self.gone += past;
        }
    }
}

/// What a feed reads: samples that are all there, or a source.
pub(crate) enum Input {
    Whole(Sound),
    Stream(Stream),
}

impl Input {
    pub(crate) fn rate(&self) -> u32 {
        match self {
            Self::Whole(sound) => sound.rate,
            Self::Stream(stream) => stream.rate,
        }
    }

    pub(crate) fn channels(&self) -> usize {
        match self {
            Self::Whole(sound) => sound.channels(),
            Self::Stream(stream) => stream.channels,
        }
    }

    /// Makes sure of `count` frames where it can. Says how many there are.
    pub(crate) fn read_to(&mut self, count: usize) -> usize {
        match self {
            Self::Whole(sound) => sound.len(),
            Self::Stream(stream) => {
                stream.read_to(count);
                stream.len()
            }
        }
    }

    /// How many frames there are in all; none while a source has not come to its end.
    pub(crate) fn end(&self) -> Option<usize> {
        match self {
            Self::Whole(sound) => Some(sound.len()),
            Self::Stream(stream) => stream.over.then(|| stream.len()),
        }
    }

    pub(crate) fn frame(&self, at: usize) -> [f32; 2] {
        match self {
            Self::Whole(sound) => sound.frame(at),
            Self::Stream(stream) => stream.held[at - stream.gone],
        }
    }

    pub(crate) fn second(&self, at: usize) -> f64 {
        let since = at as f64 / f64::from(self.rate());
        match self {
            Self::Whole(_) => since,
            Self::Stream(stream) => stream.starts + since,
        }
    }

    /// The frame at a second, or the nearest that is there.
    pub(crate) fn nearest(&self, second: f64) -> usize {
        let frame = |since: f64| (since.max(0.0) * f64::from(self.rate())).round() as usize;
        match self {
            Self::Whole(sound) => frame(second).min(sound.len()),
            Self::Stream(stream) => frame(second - stream.starts).clamp(stream.gone, stream.len()),
        }
    }
}
