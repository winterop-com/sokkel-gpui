//! Sound as numbers for a picture. The module calculates the frequencies in samples, as an analyser
//! does, and puts them into bands spaced by pitch. It makes the changes between frames smooth, and
//! calculates the position of each band in a box.

use std::f32::consts::PI;
use std::rc::Rc;
use std::time::Duration;

/// The kind of picture in a [`SoundVisualizer`](crate::SoundVisualizer).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SoundKind {
    #[default]
    Spectrum,
    /// A filled curve through the tops of the bars.
    Area,
    /// The waveform itself, as on an oscilloscope.
    Wave,
    /// Bars that point outward from a circle.
    Ring,
}

impl SoundKind {
    pub const ALL: [Self; 4] = [Self::Spectrum, Self::Area, Self::Wave, Self::Ring];
}

/// The range of frequencies for the bands, in hertz.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoundRange {
    pub low: f32,
    pub high: f32,
}

/// The range with most of the visible content of music.
pub const MUSIC_RANGE: SoundRange = SoundRange {
    low: 40.0,
    high: 14_000.0,
};

/// The range with the fundamentals and formants of a voice.
pub const VOICE_RANGE: SoundRange = SoundRange {
    low: 80.0,
    high: 8000.0,
};

/// One frame of a sixty-per-second screen, in milliseconds, the step the rates are given in.
pub(crate) const FRAME_MS: f32 = 1000.0 / 60.0;

/// How many samples are heard at a time, as the web's analyser takes them.
const HEARD: usize = 2048;

/// The current sound, from one frame to the next. The app gives it the samples that play now, and
/// draws it with [`SoundVisualizer::meter`](crate::SoundVisualizer::meter) while it moves.
#[derive(Clone, Debug)]
pub struct SoundMeter {
    range: SoundRange,
    bands: usize,
    levels: Rc<[f32]>,
    wave: Rc<[f32]>,
    peak: f32,
}

impl Default for SoundMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl SoundMeter {
    /// A meter for music, with 96 bands.
    pub fn new() -> Self {
        Self {
            range: MUSIC_RANGE,
            bands: 96,
            levels: Rc::new([]),
            wave: Rc::new([]),
            peak: 0.0,
        }
    }

    /// The range of frequencies for its bands, such as [`VOICE_RANGE`] for speech.
    pub fn range(mut self, range: SoundRange) -> Self {
        self.range = range;
        self
    }

    pub fn bands(mut self, bands: usize) -> Self {
        self.bands = bands.max(1);
        self
    }

    /// The loudness of each band from low to high, each from 0 to 1.
    pub fn levels(&self) -> Rc<[f32]> {
        self.levels.clone()
    }

    /// The waveform, with each sample from -1 to 1.
    pub fn wave(&self) -> Rc<[f32]> {
        self.wave.clone()
    }

    /// Reads the samples that play now, and uses the last 2048 of them. `rate` is the number of
    /// samples per second, and `elapsed` is the time since the last call. Give no samples for
    /// silence.
    ///
    /// It returns whether the picture still moves. When it does not, it is not necessary to draw it
    /// again until there is sound.
    pub fn hear(&mut self, samples: &[f32], rate: f32, elapsed: Duration) -> bool {
        let elapsed = elapsed.as_secs_f32() * 1000.0;
        let samples = &samples[samples.len().saturating_sub(HEARD)..];
        let mut target = band_levels(&frequency_bytes(samples), self.bands, rate, self.range);
        target.resize(self.bands, 0.0);
        self.levels = settle(&self.levels, &target, elapsed).into();
        self.peak = hold_peak(self.peak, samples, elapsed);
        self.wave = if samples.is_empty() {
            let kept = (1.0 - RELEASE).powf(elapsed / FRAME_MS);
            self.wave.iter().map(|sample| sample * kept).collect()
        } else {
            let gain = wave_gain(self.peak);
            let shown = &samples[trigger_at(samples, WAVE_SPAN)..];
            shown.iter().take(WAVE_SPAN).map(|sample| sample * gain).collect()
        };
        let still = samples.is_empty() && is_quiet(&self.levels, 0.004) && is_quiet(&self.wave, 0.004);
        if still {
            (self.levels, self.wave, self.peak) = (Rc::new([]), Rc::new([]), 0.0);
        }
        !still
    }
}

/// The quietest and the loudest an analyser's byte reads, in decibels, as Web Audio has them.
const DECIBELS: (f32, f32) = (-100.0, -30.0);

/// The frequency bins of a window of samples, as from `getByteFrequencyData` of Web Audio without
/// its smoothing. There are half as many bins as samples, and each is a byte. It uses the last
/// samples, where their number is a power of two.
pub fn frequency_bytes(samples: &[f32]) -> Vec<u8> {
    if samples.len() < 2 {
        return Vec::new();
    }
    let count = 1 << samples.len().ilog2();
    let samples = &samples[samples.len() - count..];
    let tau = std::f32::consts::TAU;
    // under a Blackman window
    let heard = samples.iter().enumerate().map(|(at, sample)| {
        let turn = tau * at as f32 / count as f32;
        (sample * (0.42 - 0.5 * turn.cos() + 0.08 * (2.0 * turn).cos()), 0.0)
    });
    let mut bins = heard.collect::<Vec<_>>();
    transform(&mut bins);
    let bytes = bins[..count / 2].iter().map(|(re, im)| {
        let decibels = 20.0 * (re.hypot(*im) / count as f32).max(1e-12).log10();
        (255.0 * (decibels - DECIBELS.0) / (DECIBELS.1 - DECIBELS.0)).clamp(0.0, 255.0) as u8
    });
    bytes.collect()
}

/// The Fourier transform in place, of a power of two complex numbers.
fn transform(values: &mut [(f32, f32)]) {
    let count = values.len();
    let bits = count.ilog2();
    for at in 0..count {
        let other = at.reverse_bits() >> (usize::BITS - bits);
        if at < other {
            values.swap(at, other);
        }
    }
    let mut size = 2;
    while size <= count {
        let half = size / 2;
        for turn in 0..half {
            let (sin, cos) = (-std::f32::consts::TAU * turn as f32 / size as f32).sin_cos();
            for start in (turn..count).step_by(size) {
                let (a, b) = (values[start], values[start + half]);
                let b = (b.0 * cos - b.1 * sin, b.0 * sin + b.1 * cos);
                values[start] = (a.0 + b.0, a.1 + b.1);
                values[start + half] = (a.0 - b.0, a.1 - b.1);
            }
        }
        size *= 2;
    }
}

/// A band's weight at the low end and at the high end: music is loud at the bottom and thin at the top.
const LOW_WEIGHT: f32 = 0.82;

const HIGH_WEIGHT: f32 = 1.2;

/// Above 1, quiet bands sink and loud ones stand out.
const CONTRAST: f32 = 1.35;

/// A band's level as drawn, from an analyser's byte for it (0 to 255) and the band's place from low
/// (0) to high (1).
pub(crate) fn shape_level(byte: f32, place: f32) -> f32 {
    if byte.is_nan() || byte <= 0.0 {
        return 0.0;
    }
    let weight = LOW_WEIGHT + (HIGH_WEIGHT - LOW_WEIGHT) * place.clamp(0.0, 1.0);
    ((byte.min(255.0) / 255.0).powf(CONTRAST) * weight).min(1.0)
}

/// Combines the frequency bins of an analyser (bytes from 0 to half the sample rate) into `count`
/// bands with equal steps in pitch. The bands go from low to high, each from 0 to 1.
pub fn band_levels(bins: &[u8], count: usize, sample_rate: f32, range: SoundRange) -> Vec<f32> {
    if bins.is_empty() || count == 0 || sample_rate.is_nan() || sample_rate <= 0.0 {
        return Vec::new();
    }
    let bin_hz = sample_rate / 2.0 / bins.len() as f32;
    let low = (bin_hz / 2.0).max(range.low);
    let high = (low * 1.01).max((sample_rate / 2.0).min(range.high));
    let ratio = high / low;
    let mean = |from: f32, to: f32| {
        let first = (from.floor() as usize).min(bins.len() - 1);
        let last = bins.len().min((first + 1).max(to.ceil() as usize));
        bins[first..last].iter().map(|b| *b as f32).sum::<f32>() / (last - first) as f32
    };
    let between = |at: f32| {
        let position = (at - 0.5).clamp(0.0, (bins.len() - 1) as f32);
        let below = position.floor() as usize;
        let above = (below + 1).min(bins.len() - 1);
        let lean = position - below as f32;
        bins[below] as f32 * (1.0 - lean) + bins[above] as f32 * lean
    };
    (0..count)
        .map(|band| {
            let from = low * ratio.powf(band as f32 / count as f32) / bin_hz;
            let to = low * ratio.powf((band + 1) as f32 / count as f32) / bin_hz;
            let byte = if to - from < 1.0 {
                between((from * to).sqrt())
            } else {
                mean(from, to)
            };
            let place = if count == 1 {
                0.0
            } else {
                band as f32 / (count - 1) as f32
            };
            shape_level(byte, place)
        })
        .collect()
}

/// Levels stretched or squeezed to `count`, read straight between neighbors.
pub(crate) fn resample(levels: &[f32], count: usize) -> Vec<f32> {
    if count == 0 || levels.is_empty() {
        return Vec::new();
    }
    if levels.len() == count {
        return levels.to_vec();
    }
    if levels.len() == 1 || count == 1 {
        return vec![levels[0]; count];
    }
    (0..count)
        .map(|index| {
            let at = index as f32 / (count - 1) as f32 * (levels.len() - 1) as f32;
            let below = at.floor() as usize;
            let above = (below + 1).min(levels.len() - 1);
            levels[below] + (levels[above] - levels[below]) * (at - below as f32)
        })
        .collect()
}

/// How far a band moves toward a louder reading in one sixtieth of a second, and toward a quieter one.
pub(crate) const ATTACK: f32 = 0.55;

pub(crate) const RELEASE: f32 = 0.14;

/// This frame's levels settled against the last frame's: a band rises most of the way to a louder
/// reading at once and falls back slowly. The rates are per sixtieth of a second; a band the last
/// frame did not have starts from the floor.
pub(crate) fn settle(previous: &[f32], target: &[f32], elapsed_ms: f32) -> Vec<f32> {
    let steps = elapsed_ms.max(0.0) / FRAME_MS;
    let rise = 1.0 - (1.0 - ATTACK).powf(steps);
    let fall = 1.0 - (1.0 - RELEASE).powf(steps);
    target
        .iter()
        .enumerate()
        .map(|(index, wanted)| {
            let current = previous.get(index).copied().unwrap_or(0.0);
            current + (wanted - current) * if *wanted > current { rise } else { fall }
        })
        .collect()
}

/// Whether every value is within `threshold` of nothing: a frame not worth painting again.
pub(crate) fn is_quiet(values: &[f32], threshold: f32) -> bool {
    values.iter().all(|value| value.abs() <= threshold)
}

/// How wide a bar is, the room between two, and where the first one starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BarLayout {
    pub(crate) bar: f32,
    pub(crate) gap: f32,
    pub(crate) offset: f32,
}

/// Where `count` bars go across `width`. The gap is a share of each bar's slot, at least a pixel;
/// bars are never wider than `widest`, the row centered in the room left over.
pub(crate) fn bar_layout(width: f32, count: usize, widest: f32) -> BarLayout {
    if count == 0 || width <= 0.0 {
        return BarLayout {
            bar: 0.0,
            gap: 0.0,
            offset: 0.0,
        };
    }
    let n = count as f32;
    let slot = width / n;
    let gap = if slot < 3.0 {
        0.0
    } else {
        (slot * 0.22).round().max(1.0)
    };
    let bar = ((width - gap * (n - 1.0)) / n).min(widest).max(0.5);
    let used = bar * n + gap * (n - 1.0);
    BarLayout {
        bar,
        gap,
        offset: ((width - used) / 2.0).max(0.0),
    }
}

/// How many bands a kind draws in a box of this size when the app names no count.
pub(crate) fn auto_bands(kind: SoundKind, width: f32, height: f32) -> usize {
    let clamp = |value: f32, least: f32, most: f32| value.clamp(least, most).round() as usize;
    match kind {
        SoundKind::Spectrum => clamp(width / 8.0, 8.0, 192.0),
        SoundKind::Area => clamp(width / 14.0, 12.0, 96.0),
        // half the circle carries the bands and the other half mirrors them
        SoundKind::Ring => clamp(PI * ring_radii(width, height).0 / 7.0, 12.0, 96.0),
        SoundKind::Wave => 0,
    }
}

/// A ring's middle circle and how far its spokes reach past it, for a box of this size.
pub(crate) fn ring_radii(width: f32, height: f32) -> (f32, f32) {
    let half = (width.min(height) / 2.0).max(0.0);
    (half * 0.46, half * 0.46)
}

/// How much of a mirrored picture's height the reflection takes, below the baseline.
const MIRROR_SHARE: f32 = 0.3;

/// Where bars mirrored below their baseline stand, in a box this tall: the baseline, and the room
/// the reflection has under it.
pub(crate) fn mirror_base(height: f32) -> (f32, f32) {
    let room = (height * MIRROR_SHARE).round().max(0.0);
    ((height - room).max(0.0), room)
}

/// How many samples a wave shows across its width: a few hundredths of a second.
pub(crate) const WAVE_SPAN: usize = 640;

/// Where a wave's window starts: the first rise through zero, as an oscilloscope triggers, so one
/// frame's trace lands where the last one was. Zero when the signal never crosses.
pub(crate) fn trigger_at(samples: &[f32], span: usize) -> usize {
    let last = samples.len().saturating_sub(span);
    (1..=last)
        .find(|index| samples[index - 1] < 0.0 && samples[*index] >= 0.0)
        .unwrap_or(0)
}

/// How much of a wave's held peak is kept from one sixtieth of a second to the next.
pub(crate) const PEAK_HOLD: f32 = 0.99;

/// The most a quiet wave is enlarged.
pub(crate) const MOST_GAIN: f32 = 4.0;

const WAVE_HEADROOM: f32 = 0.9;

/// A wave's held peak after this frame: caught up at once by a louder sample, falling back slowly.
pub(crate) fn hold_peak(previous: f32, samples: &[f32], elapsed_ms: f32) -> f32 {
    let peak = samples.iter().fold(0.0_f32, |most, s| most.max(s.abs()));
    peak.max(previous * PEAK_HOLD.powf(elapsed_ms.max(0.0) / FRAME_MS))
}

/// How much a wave with this held peak is enlarged, so a quiet mix still fills the room.
pub(crate) fn wave_gain(peak: f32) -> f32 {
    if peak.is_nan() || peak <= 0.0 {
        return 1.0;
    }
    MOST_GAIN.min(WAVE_HEADROOM / peak)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_silence_as_nothing_and_full_scale_as_at_most_full_height() {
        assert_eq!(shape_level(0.0, 0.0), 0.0);
        assert_eq!(shape_level(f32::NAN, 0.5), 0.0);
        assert!((shape_level(255.0, 1.0) - 1.0).abs() < 1e-6);
        assert!(shape_level(400.0, 0.0) <= 1.0);
        assert!(shape_level(128.0, 1.0) > shape_level(128.0, 0.0));
    }

    #[test]
    fn folds_bins_into_bands() {
        let bins = vec![0u8; 1024];
        assert!(band_levels(&bins, 32, 48_000.0, MUSIC_RANGE).iter().all(|l| *l == 0.0));
        assert!(band_levels(&[], 32, 48_000.0, MUSIC_RANGE).is_empty());
        let mut low = vec![0u8; 1024];
        low[3] = 255;
        let levels = band_levels(&low, 32, 48_000.0, MUSIC_RANGE);
        assert_eq!(levels.len(), 32);
        let loudest = levels
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(i, _)| i)
            .unwrap_or(0);
        assert!(loudest < 6);
    }

    #[test]
    fn resamples_by_reading_between_neighbors() {
        assert_eq!(resample(&[0.1, 0.5, 0.9], 3), vec![0.1, 0.5, 0.9]);
        assert_eq!(resample(&[0.0, 1.0], 5), vec![0.0, 0.25, 0.5, 0.75, 1.0]);
        assert_eq!(resample(&[0.0, 0.5, 1.0, 0.5, 0.0], 3), vec![0.0, 1.0, 0.0]);
        assert_eq!(resample(&[0.4], 3), vec![0.4, 0.4, 0.4]);
        assert!(resample(&[], 3).is_empty());
    }

    #[test]
    fn settles_fast_up_and_slow_down() {
        let risen = settle(&[0.0], &[1.0], FRAME_MS)[0];
        let fallen = settle(&[1.0], &[0.0], FRAME_MS)[0];
        assert!((risen - ATTACK).abs() < 1e-5);
        assert!((fallen - (1.0 - RELEASE)).abs() < 1e-5);
        assert_eq!(settle(&[], &[1.0, 1.0], FRAME_MS), vec![ATTACK, ATTACK]);
        let long = settle(&[0.0], &[1.0], FRAME_MS * 2.0)[0];
        let short = settle(&settle(&[0.0], &[1.0], FRAME_MS), &[1.0], FRAME_MS)[0];
        assert!((long - short).abs() < 1e-5);
    }

    #[test]
    fn lays_bars_across_the_width() {
        let layout = bar_layout(400.0, 32, f32::INFINITY);
        assert_eq!(layout.offset, 0.0);
        assert!((layout.bar * 32.0 + layout.gap * 31.0 - 400.0).abs() < 1e-3);
        let narrow = bar_layout(800.0, 10, 12.0);
        assert_eq!(narrow.bar, 12.0);
        assert!(narrow.offset > 0.0);
        assert_eq!(bar_layout(100.0, 60, f32::INFINITY).gap, 0.0);
        assert_eq!(
            bar_layout(0.0, 10, f32::INFINITY),
            BarLayout {
                bar: 0.0,
                gap: 0.0,
                offset: 0.0
            }
        );
    }

    #[test]
    fn counts_bands_by_the_room() {
        assert_eq!(auto_bands(SoundKind::Spectrum, 20.0, 300.0), 8);
        assert_eq!(auto_bands(SoundKind::Spectrum, 10_000.0, 300.0), 192);
        assert!(auto_bands(SoundKind::Area, 1440.0, 300.0) < auto_bands(SoundKind::Spectrum, 1440.0, 300.0));
        assert_eq!(
            auto_bands(SoundKind::Ring, 1440.0, 200.0),
            auto_bands(SoundKind::Ring, 200.0, 200.0)
        );
        assert_eq!(auto_bands(SoundKind::Wave, 1440.0, 300.0), 0);
    }

    #[test]
    fn triggers_at_the_first_rise_through_zero() {
        assert_eq!(trigger_at(&[0.5, 0.2, -0.1, -0.3, 0.1, 0.4, 0.2, 0.0], 4), 4);
        assert_eq!(trigger_at(&[0.1, 0.2, 0.3], 2), 0);
        assert_eq!(trigger_at(&[], 2), 0);
    }

    /// A sine loud in one place, as an analyser reads it.
    #[test]
    fn a_tone_stands_in_its_own_bin() {
        let tone = |hz: f32| (0..2048).map(move |at| (std::f32::consts::TAU * hz * at as f32 / 48_000.0).sin());
        let bins = frequency_bytes(&tone(1500.0).collect::<Vec<_>>());
        assert_eq!((bins.len(), bins[64]), (1024, 255));
        assert!(bins[200] < 40);
        assert_eq!(frequency_bytes(&[0.0; 256]), [0; 128]);
        assert_eq!(frequency_bytes(&[0.5; 3]).len(), 1, "a power of two of them");
    }

    #[test]
    fn a_meter_rises_with_the_sound_and_rests_after_it() {
        let mut meter = SoundMeter::new().bands(24);
        let frame = Duration::from_millis(16);
        let loud = (0..4096).map(|at| (at as f32 * 0.1).sin() * 0.5).collect::<Vec<_>>();
        assert!(meter.hear(&loud, 48_000.0, frame));
        assert_eq!((meter.levels().len(), meter.wave().len()), (24, WAVE_SPAN));
        assert!(!is_quiet(&meter.levels(), 0.2));
        let frames = (0..200).take_while(|_| meter.hear(&[], 48_000.0, frame)).count();
        assert!((10..60).contains(&frames));
        assert!(meter.levels().is_empty() && meter.wave().is_empty());
    }
}
