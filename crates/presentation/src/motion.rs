//! Colors that change smoothly from one to another.

use gpui::{Hsla, Rgba};

/// A color part of the way from one to another.
pub(crate) fn mixed(from: Hsla, to: Hsla, share: f32) -> Hsla {
    let (a, b) = (Rgba::from(from), Rgba::from(to));
    let mix = |a: f32, b: f32| a + (b - a) * share;
    Rgba {
        r: mix(a.r, b.r),
        g: mix(a.g, b.g),
        b: mix(a.b, b.b),
        a: mix(a.a, b.a),
    }
    .into()
}
