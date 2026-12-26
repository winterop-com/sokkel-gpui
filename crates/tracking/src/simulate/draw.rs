//! Random numbers from a seed. They are the same as those of sokkel-ui, to the last bit.

/// FNV-1a over the key's letters.
fn fnv(key: &str, seed: u32) -> u32 {
    key.encode_utf16().fold(2_166_136_261 ^ seed, |value, unit| {
        (value ^ u32::from(unit)).wrapping_mul(16_777_619)
    })
}

fn share(value: u32) -> f64 {
    f64::from(value) / 4_294_967_296.0
}

/// A number from 0 to 1 that is always the same for the same key and seed.
pub fn plain(key: &str, seed: u32) -> f64 {
    share(fnv(key, seed))
}

/// A number as from `plain`, with one more mix step. Thus keys with only a different last letter
/// give very different numbers.
pub fn stirred(key: &str, seed: u32) -> f64 {
    let mut value = fnv(key, seed);
    value ^= value >> 15;
    value = value.wrapping_mul(2_246_822_519);
    share(value ^ value >> 13)
}

/// A number from 0 to 1 for the draw `which` of the item with the number `index`.
pub fn numbered(seed: u32, index: i64, which: u32) -> f64 {
    let mut state = (seed ^ 0x9e37_79b9)
        .wrapping_mul(0x85eb_ca6b)
        .wrapping_add((index as u32).wrapping_mul(0xc2b2_ae35))
        .wrapping_add(which.wrapping_mul(0x27d4_eb2f));
    state = (state ^ state >> 16).wrapping_mul(0x7feb_352d);
    state = (state ^ state >> 15).wrapping_mul(0x846c_a68b);
    share(state ^ state >> 16)
}

/// A sequence of numbers from 0 to 1 (mulberry32).
pub struct Run(pub u32);

impl Run {
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = (self.0 ^ self.0 >> 15).wrapping_mul(1 | self.0);
        t = t.wrapping_add((t ^ t >> 7).wrapping_mul(61 | t)) ^ t;
        share(t ^ t >> 14)
    }

    pub fn between(&mut self, low: f64, high: f64) -> f64 {
        low + self.next() * (high - low)
    }

    /// An index into a list of `count` items.
    pub fn below(&mut self, count: usize) -> usize {
        (self.next() * count as f64) as usize
    }
}

/// Rounds a half up, as JavaScript does.
pub fn whole(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// Rounds to `places` decimals.
pub fn round(value: f64, places: i32) -> f64 {
    let unit = 10_f64.powi(places);
    whole(value * unit) / unit
}
