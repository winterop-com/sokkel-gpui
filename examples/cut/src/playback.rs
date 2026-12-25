//! The playhead: still, or played at a rate (backward below zero) from where it stood, by a clock
//! handed to it in milliseconds, or as far as its sound is heard.

use crate::model::{FRAME, on_frame};

/// The fastest it plays, each press doubling the speed up to it.
const FASTEST: f64 = 4.0;

#[derive(Clone, Debug)]
pub struct Playback {
    pub playhead: f64,
    /// 0 while still; 1 forward at its own speed, -1 backward, 2 and 4 faster.
    pub rate: f64,
    /// The second and the moment play is measured from.
    from: (f64, f64),
    /// As far as the playhead runs: the edit's length, a frame at least.
    limit: f64,
    looping: bool,
    /// It was put where it is or began to play, so its sound is yet to be put there; whoever plays
    /// the sound takes this back.
    pub placed: bool,
}

impl Playback {
    pub fn new(length: f64, looping: bool) -> Self {
        Self {
            playhead: 0.0,
            rate: 0.0,
            from: (0.0, 0.0),
            limit: length.max(FRAME),
            looping,
            placed: false,
        }
    }

    pub fn playing(&self) -> bool {
        self.rate != 0.0
    }

    /// Hears how long the edit is and whether play loops; play goes on from the playhead.
    pub fn follow(&mut self, length: f64, looping: bool, now: f64) {
        let limit = length.max(FRAME);
        if (limit, looping) != (self.limit, self.looping) {
            (self.limit, self.looping) = (limit, looping);
            self.from = (self.playhead, now);
        }
    }

    fn play(&mut self, rate: f64, now: f64) {
        if rate != self.rate {
            self.rate = rate;
            self.from = (self.playhead, now);
            self.placed = true;
        }
    }

    /// Its sound was heard up to `seconds` at `now`, from where the clock goes on.
    pub fn heard(&mut self, seconds: f64, now: f64) {
        self.from = (seconds, now);
    }

    /// Moves the playhead to where it is at `now`.
    pub fn advance(&mut self, now: f64) {
        if !self.playing() {
            return;
        }
        let (at, since) = self.from;
        let t = at + ((now - since) / 1000.0) * self.rate;
        if self.rate > 0.0 && t >= self.limit {
            if self.looping && self.rate == 1.0 {
                self.from = (0.0, now);
                self.playhead = 0.0;
                self.placed = true;
            } else {
                self.playhead = on_frame(self.limit);
                self.rate = 0.0;
            }
        } else if self.rate < 0.0 && t <= 0.0 {
            (self.playhead, self.rate) = (0.0, 0.0);
        } else {
            self.playhead = t;
        }
    }

    pub fn seek(&mut self, seconds: f64, now: f64) {
        self.playhead = seconds.min(self.limit).max(0.0);
        self.from = (self.playhead, now);
        self.placed = true;
    }

    /// Plays from the playhead, from the start once at the end; or stops.
    pub fn toggle(&mut self, now: f64) {
        if self.playing() {
            self.rate = 0.0;
            return;
        }
        if self.playhead >= self.limit - FRAME / 2.0 {
            self.playhead = 0.0;
        }
        self.play(1.0, now);
    }

    /// Stops on a frame.
    pub fn pause(&mut self) {
        self.rate = 0.0;
        self.playhead = on_frame(self.playhead);
    }

    /// Plays forward, faster on each press while it already does.
    pub fn forward(&mut self, now: f64) {
        let faster = (self.rate * 2.0).min(FASTEST);
        self.play(if self.rate <= 0.0 { 1.0 } else { faster }, now);
    }

    pub fn backward(&mut self, now: f64) {
        let faster = (self.rate * 2.0).max(-FASTEST);
        self.play(if self.rate >= 0.0 { -1.0 } else { faster }, now);
    }

    /// Steps by whole frames, stopping play.
    pub fn step(&mut self, frames: f64) {
        self.rate = 0.0;
        let to = on_frame(self.playhead + frames * FRAME);
        self.playhead = to.min(on_frame(self.limit)).max(0.0);
    }

    /// The speed as it is written beside the transport; none at its own speed or still.
    pub fn speed(&self) -> Option<String> {
        (self.rate != 0.0 && self.rate != 1.0).then(|| format!("{}x", self.rate))
    }
}
