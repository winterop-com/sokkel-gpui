//! What is drawn round a middle: its points, by angle, and the bands and wedges between them.

use gpui::Hsla;

use crate::pen::{Painter, Pos2, Stroke, pos2};

/// A point `r` from `center` at `degrees`, from three o'clock counterclockwise.
pub(crate) fn polar(center: Pos2, r: f32, degrees: f32) -> Pos2 {
    let a = degrees.to_radians();
    pos2(center.x + r * a.cos(), center.y - r * a.sin())
}

/// The angle of `at` round `center`, as [`polar`] counts it, from 0 to 360.
pub(crate) fn angle_of(center: Pos2, at: Pos2) -> f32 {
    let degrees = (center.y - at.y).atan2(at.x - center.x).to_degrees();
    if degrees < 0.0 { degrees + 360.0 } else { degrees }
}

/// A band from `inner` to `outer` round `center`, from `from` to `to` degrees: a wedge where
/// `inner` is 0.
pub(crate) fn band(center: Pos2, (inner, outer): (f32, f32), (from, to): (f32, f32)) -> Vec<Pos2> {
    let steps = (((to - from).abs() / 2.0).ceil() as usize).max(2);
    let at = |r: f32, i: usize| polar(center, r, from + (to - from) * i as f32 / steps as f32);
    let mut points: Vec<Pos2> = (0..=steps).map(|i| at(outer, i)).collect();
    if inner > 0.0 {
        points.extend((0..=steps).rev().map(|i| at(inner, i)));
    } else {
        points.push(center);
    }
    points
}

/// A [`band`] filled and edged; an edge of no width draws none.
pub(crate) fn draw_band(
    painter: &Painter,
    center: Pos2,
    radii: (f32, f32),
    span: (f32, f32),
    fill: Hsla,
    edge: Stroke,
) {
    if (span.1 - span.0).abs() < 0.01 {
        return;
    }
    let points = band(center, radii, span);
    painter.polygon(points.clone(), fill);
    if edge.width > 0.0 {
        painter.closed_line(points, edge);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_run_from_three_oclock_against_the_clock() {
        let center = pos2(10.0, 10.0);
        let top = polar(center, 5.0, 90.0);
        assert!((top.x - 10.0).abs() < 1e-4 && (top.y - 5.0).abs() < 1e-4);
        assert!((angle_of(center, top) - 90.0).abs() < 1e-3);
        assert!((angle_of(center, pos2(10.0, 15.0)) - 270.0).abs() < 1e-3);
    }
}
