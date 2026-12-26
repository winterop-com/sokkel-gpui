//! Changes samples from one rate to another, by a windowed sinc. A tone that both rates can contain
//! stays the same. A tone that the lower rate cannot contain is removed.

use std::f64::consts::PI;

/// How finely the places between two samples are told apart; what lies between is read straight.
const PLACES: usize = 512;

/// Samples taken on each side, more where the rate goes down.
const REACH: f64 = 24.0;

pub(crate) struct Kernel {
    pub(crate) rates: (u32, u32),
    pub(crate) reach: usize,
    /// A row of weights for each place, and one more to read toward.
    rows: Vec<f32>,
}

impl Kernel {
    pub(crate) fn new(from: u32, to: u32) -> Self {
        // the share of the source's reach that is kept, a little inside the lower rate's
        let cut = (f64::from(to) / f64::from(from)).min(1.0) * 0.94;
        let reach = (REACH / cut).ceil() as usize;
        let mut rows = Vec::with_capacity((PLACES + 1) * reach * 2);
        for place in 0..=PLACES {
            let between = place as f64 / PLACES as f64;
            let weights = (0..reach * 2).map(|tap| {
                let away = tap as f64 - (reach as f64 - 1.0) - between;
                let turn = PI * away * cut;
                let sinc = if away.abs() < 1e-9 { 1.0 } else { turn.sin() / turn };
                // Blackman's window
                let across = PI * away / reach as f64;
                let window = 0.42 + 0.5 * across.cos() + 0.08 * (2.0 * across).cos();
                if away.abs() >= reach as f64 { 0.0 } else { sinc * window }
            });
            let weights: Vec<f64> = weights.collect();
            let sum: f64 = weights.iter().sum();
            rows.extend(weights.iter().map(|weight| (weight / sum) as f32));
        }
        Self {
            rates: (from, to),
            reach,
            rows,
        }
    }

    /// The sample `between` (0 to 1) the two in the middle of `around`, `reach * 2` frames.
    pub(crate) fn read(&self, around: &[([f32; 2], f64)], between: f64) -> [f32; 2] {
        let width = self.reach * 2;
        let place = between * PLACES as f64;
        let row = (place as usize).min(PLACES - 1);
        let lean = (place - row as f64) as f32;
        let near = &self.rows[row * width..][..width * 2];
        let (near, far) = near.split_at(width);
        let mut out = [0.0f32; 2];
        for (([left, right], _), (near, far)) in around.iter().zip(near.iter().zip(far)) {
            let weight = near + (far - near) * lean;
            out[0] += left * weight;
            out[1] += right * weight;
        }
        out
    }
}
