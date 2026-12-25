//! An edit's sound, mixed for the export. Nothing here plays: the library has no sound output, so
//! the level beside the transport is only kept.

use std::collections::HashMap;

use tidevann_shared::clips::SOUND_RATE;

use crate::model::{Clip, Edit, TrackKind, round};

/// The clips that are heard: those on a track of sound that is not muted.
fn heard(edit: &Edit) -> impl Iterator<Item = &Clip> {
    edit.clips.iter().filter(|clip| {
        let track = edit.track(&clip.track);
        track.is_some_and(|track| track.kind == TrackKind::Audio && !track.muted)
    })
}

/// Its two channels, [`SOUND_RATE`] samples a second.
pub fn mixdown(edit: &Edit) -> (Vec<f32>, Vec<f32>) {
    let rate = f64::from(SOUND_RATE);
    let frames = (edit.length() * rate).ceil() as usize;
    let mut mix = (vec![0.0f32; frames], vec![0.0f32; frames]);
    let mut made = HashMap::new();
    for clip in heard(edit) {
        let Some(source) = clip.source() else { continue };
        let (left, right) = made.entry(source.id).or_insert_with(|| source.sound());
        let volume = clip.volume.unwrap_or(1.0);
        let [at, from, count] = [clip.start, clip.in_point, clip.duration].map(|t| round(t * rate) as usize);
        for (mix, sound) in [(&mut mix.0, left), (&mut mix.1, right)] {
            let to = mix.iter_mut().skip(at).take(count);
            for (to, of) in to.zip(sound.iter().skip(from)) {
                *to = (f64::from(*to) + f64::from(*of) * volume) as f32;
            }
        }
    }
    for sample in mix.0.iter_mut().chain(&mut mix.1) {
        *sample = sample.clamp(-1.0, 1.0);
    }
    mix
}
