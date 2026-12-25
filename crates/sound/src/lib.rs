//! Sound out of an app: a player for samples the app has made, which says where it is by what is
//! heard. It plays one sound at a time and lays two over each other where one fades into the next,
//! at any speed with the pitch kept.
//!
//! Nothing here plays aloud unless the app has called [`play_aloud`]. Until then, and so in every
//! test and picture, a [`SoundPlayer`] runs on the app's own clock and opens no device.

mod device;
mod engine;
mod feed;
mod kernel;
mod player;
mod shared;
#[cfg(test)]
mod tests;

pub use player::{SoundEvent, SoundPlayer, play_aloud};

use std::sync::Arc;

/// Samples to play: one channel or two, at any rate. A copy shares them.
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

    /// Two channels; the longer one is cut to the other's length.
    pub fn stereo(left: impl Into<Arc<[f32]>>, right: impl Into<Arc<[f32]>>, rate: u32) -> Self {
        Self {
            right: Some(right.into()),
            ..Self::mono(left, rate)
        }
    }

    /// How long it is, in seconds.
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
