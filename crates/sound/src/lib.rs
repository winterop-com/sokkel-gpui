//! Sound from an app: a player for samples that the app has made, or for a [`SoundSource`] that
//! gives them while it plays. Its position is that of the sound that the user hears. It plays one sound at a time, and two during a fade from one to the next.
//! It plays at any speed and keeps the pitch.
//!
//! Nothing plays aloud until the app calls [`play_aloud`]. Before that, and thus in every test and
//! picture, a [`SoundPlayer`] runs on the app's own clock and opens no device.

mod device;
mod engine;
mod feed;
mod kernel;
mod player;
mod shared;
mod source;
#[cfg(test)]
mod tests;

pub use player::{SoundEvent, SoundPlayer, play_aloud};
pub use source::{SoundRead, SoundSource};

use std::sync::Arc;

/// Samples to play, with one or two channels, at any rate. A copy shares them.
#[derive(Clone, Debug)]
pub struct Sound {
    left: Arc<[f32]>,
    right: Option<Arc<[f32]>>,
    rate: u32,
}

impl Sound {
    pub fn mono(samples: impl Into<Arc<[f32]>>, rate: u32) -> Self {
        Self {
            left: samples.into(),
            right: None,
            rate: rate.max(1),
        }
    }

    /// A sound with two channels. The function cuts the longer one to the length of the other.
    pub fn stereo(left: impl Into<Arc<[f32]>>, right: impl Into<Arc<[f32]>>, rate: u32) -> Self {
        Self {
            right: Some(right.into()),
            ..Self::mono(left, rate)
        }
    }

    /// The length in seconds.
    pub fn duration(&self) -> f64 {
        self.len() as f64 / f64::from(self.rate)
    }

    fn len(&self) -> usize {
        let right = self.right.as_ref().map_or(usize::MAX, |right| right.len());
        self.left.len().min(right)
    }

    fn channels(&self) -> usize {
        1 + usize::from(self.right.is_some())
    }

    fn frame(&self, at: usize) -> [f32; 2] {
        let left = self.left[at];
        [left, self.right.as_ref().map_or(left, |right| right[at])]
    }
}
