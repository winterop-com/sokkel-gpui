//! The triangles of the shapes. The primitives have unit size, as three.js makes them:
//!
//! - `BoxGeometry(1, 1, 1)`
//! - `SphereGeometry(0.5, 32, 16)`
//! - `CylinderGeometry(0.5, 0.5, 1, 24)`
//! - `ConeGeometry(0.5, 1, 24)`
//! - `PlaneGeometry(1, 1)`, turned to lie flat
//! - `TorusGeometry(0.35, 0.15, 16, 32)`
//!
//! The primitives and the mesh of an app become flat-shaded triangles. Every triangle has its own
//! three corners with the normal of its face, as `flatShading` in three.js lights them.

use std::f32::consts::{PI, TAU};

use glam::Vec3;

/// One corner of a triangle: where it stands and its face's normal.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
}

/// A shape's triangles, three corners each, ready to draw and to pick against.
#[derive(Clone, Debug, Default)]
pub(crate) struct Triangles {
    pub vertices: Vec<Vertex>,
    /// The corners' least and greatest corner, or `None` with no triangles.
    pub bounds: Option<(Vec3, Vec3)>,
}

impl Triangles {
    fn from_indexed(positions: &[Vec3], indices: &[u32]) -> Self {
        let mut vertices = Vec::with_capacity(indices.len());
        for face in indices.as_chunks::<3>().0 {
            let [a, b, c] = face.map(|i| positions[i as usize]);
            let normal = (b - a).cross(c - a);
            // a triangle with no area lights nothing and is dropped, as it draws nothing anyway
            if normal.length_squared() < 1e-14 {
                continue;
            }
            let normal = normal.normalize().to_array();
            for position in [a, b, c] {
                vertices.push(Vertex {
                    position: position.to_array(),
                    normal,
                });
            }
        }
        let corners = vertices.iter().map(|v| Vec3::from(v.position));
        let bounds = corners
            .map(|p| (p, p))
            .reduce(|(lo, hi), (p, _)| (lo.min(p), hi.max(p)));
        Self { vertices, bounds }
    }

    /// Each triangle's three corners.
    pub fn faces(&self) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        self.vertices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|tri| tri.map(|v| Vec3::from(v.position)))
    }
}

/// A box of 1 on each side about the origin.
pub(crate) fn box_shape() -> Triangles {
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    // each face: its normal axis and sign, and the two axes across it (u, v) so u x v points out
    let faces: [(Vec3, Vec3, Vec3); 6] = [
        (Vec3::X, Vec3::NEG_Z, Vec3::Y),
        (Vec3::NEG_X, Vec3::Z, Vec3::Y),
        (Vec3::Y, Vec3::X, Vec3::NEG_Z),
        (Vec3::NEG_Y, Vec3::X, Vec3::Z),
        (Vec3::Z, Vec3::X, Vec3::Y),
        (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
    ];
    for (normal, u, v) in faces {
        let base = positions.len() as u32;
        let center = normal * 0.5;
        for (su, sv) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
            positions.push(center + u * su + v * sv);
        }
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    Triangles::from_indexed(&positions, &indices)
}

/// A sphere of radius 0.5 in 32 segments around and 16 down, as `SphereGeometry(0.5, 32, 16)`.
pub(crate) fn sphere() -> Triangles {
    let (radius, width, height) = (0.5_f32, 32_u32, 16_u32);
    let mut positions = Vec::new();
    let mut grid = Vec::new();
    for iy in 0..=height {
        let v = iy as f32 / height as f32;
        let mut row = Vec::new();
        for ix in 0..=width {
            let u = ix as f32 / width as f32;
            positions.push(Vec3::new(
                -radius * (u * TAU).cos() * (v * PI).sin(),
                radius * (v * PI).cos(),
                radius * (u * TAU).sin() * (v * PI).sin(),
            ));
            row.push(positions.len() as u32 - 1);
        }
        grid.push(row);
    }
    let mut indices = Vec::new();
    for iy in 0..height as usize {
        for ix in 0..width as usize {
            let a = grid[iy][ix + 1];
            let b = grid[iy][ix];
            let c = grid[iy + 1][ix];
            let d = grid[iy + 1][ix + 1];
            if iy != 0 {
                indices.extend([a, b, d]);
            }
            if iy != height as usize - 1 {
                indices.extend([b, c, d]);
            }
        }
    }
    Triangles::from_indexed(&positions, &indices)
}

/// A cylinder one high about the origin, `top` and `bottom` its radii, in `segments` around, closed
/// at both ends (an end of no radius left open), as `CylinderGeometry`.
fn cylinder_with(top: f32, bottom: f32, segments: u32) -> Triangles {
    let height = 1.0_f32;
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    let mut rows = Vec::new();
    for y in 0..=1 {
        let v = y as f32;
        let radius = v * (bottom - top) + top;
        let mut row = Vec::new();
        for x in 0..=segments {
            let theta = x as f32 / segments as f32 * TAU;
            positions.push(Vec3::new(
                radius * theta.sin(),
                -v * height + height / 2.0,
                radius * theta.cos(),
            ));
            row.push(positions.len() as u32 - 1);
        }
        rows.push(row);
    }
    for x in 0..segments as usize {
        let a = rows[0][x];
        let b = rows[1][x];
        let c = rows[1][x + 1];
        let d = rows[0][x + 1];
        if top > 0.0 {
            indices.extend([a, b, d]);
        }
        if bottom > 0.0 {
            indices.extend([b, c, d]);
        }
    }
    for (radius, y, up) in [(top, height / 2.0, true), (bottom, -height / 2.0, false)] {
        if radius <= 0.0 {
            continue;
        }
        let center = positions.len() as u32;
        positions.push(Vec3::new(0.0, y, 0.0));
        let first = positions.len() as u32;
        for x in 0..=segments {
            let theta = x as f32 / segments as f32 * TAU;
            positions.push(Vec3::new(radius * theta.sin(), y, radius * theta.cos()));
        }
        for x in 0..segments {
            let (i, j) = (first + x, first + x + 1);
            if up {
                indices.extend([i, j, center]);
            } else {
                indices.extend([j, i, center]);
            }
        }
    }
    Triangles::from_indexed(&positions, &indices)
}

/// A cylinder of radius 0.5 and one high, in 24 segments, as `CylinderGeometry(0.5, 0.5, 1, 24)`.
pub(crate) fn cylinder() -> Triangles {
    cylinder_with(0.5, 0.5, 24)
}

/// A cone of radius 0.5 and one high, its point up, as `ConeGeometry(0.5, 1, 24)`.
pub(crate) fn cone() -> Triangles {
    cylinder_with(0.0, 0.5, 24)
}

/// A plane of 1 by 1 lying flat, facing up, as `PlaneGeometry(1, 1).rotateX(-PI / 2)`.
pub(crate) fn plane() -> Triangles {
    let positions = [
        Vec3::new(-0.5, 0.0, -0.5),
        Vec3::new(0.5, 0.0, -0.5),
        Vec3::new(0.5, 0.0, 0.5),
        Vec3::new(-0.5, 0.0, 0.5),
    ];
    Triangles::from_indexed(&positions, &[0, 3, 2, 0, 2, 1])
}

/// A torus of radius 0.35 and tube 0.15, in 16 segments round the tube and 32 round the ring, lying in
/// the XY plane, as `TorusGeometry(0.35, 0.15, 16, 32)`.
pub(crate) fn torus() -> Triangles {
    let (radius, tube, radial, tubular) = (0.35_f32, 0.15_f32, 16_u32, 32_u32);
    let mut positions = Vec::new();
    for j in 0..=radial {
        for i in 0..=tubular {
            let u = i as f32 / tubular as f32 * TAU;
            let v = j as f32 / radial as f32 * TAU;
            positions.push(Vec3::new(
                (radius + tube * v.cos()) * u.cos(),
                (radius + tube * v.cos()) * u.sin(),
                tube * v.sin(),
            ));
        }
    }
    let mut indices = Vec::new();
    for j in 1..=radial {
        for i in 1..=tubular {
            let a = (tubular + 1) * j + i - 1;
            let b = (tubular + 1) * (j - 1) + i - 1;
            let c = (tubular + 1) * (j - 1) + i;
            let d = (tubular + 1) * j + i;
            indices.extend([a, b, d, b, c, d]);
        }
    }
    Triangles::from_indexed(&positions, &indices)
}

/// An app's mesh: its corners three numbers each, and its triangles by index, or the corners in
/// threes without.
pub(crate) fn mesh(positions: &[f32], indices: Option<&[u32]>) -> Triangles {
    let corners: Vec<Vec3> = positions.as_chunks::<3>().0.iter().map(|&c| Vec3::from(c)).collect();
    let all: Vec<u32>;
    let indices = match indices {
        Some(indices) => indices,
        None => {
            all = (0..corners.len() as u32 / 3 * 3).collect();
            &all
        }
    };
    let indices: Vec<u32> = indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|face| face.iter().all(|&i| (i as usize) < corners.len()))
        .flatten()
        .copied()
        .collect();
    Triangles::from_indexed(&corners, &indices)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every face of a shape that wraps the origin faces away from it, so culling the back faces
    /// keeps the outside, as three.js's front side does.
    fn faces_out(shape: &Triangles) {
        assert!(!shape.vertices.is_empty());
        for [a, b, c] in shape.faces() {
            let normal = (b - a).cross(c - a);
            let middle = (a + b + c) / 3.0;
            assert!(normal.dot(middle) > -1e-6, "a face turned in at {middle}");
        }
    }

    #[test]
    fn the_closed_primitives_face_out() {
        for shape in [box_shape(), sphere(), cylinder(), cone()] {
            faces_out(&shape);
        }
    }

    #[test]
    fn the_plane_faces_up() {
        for [a, b, c] in plane().faces() {
            assert!((b - a).cross(c - a).y > 0.0);
        }
    }

    #[test]
    fn unit_sizes() {
        let (lo, hi) = box_shape().bounds.unwrap();
        assert_eq!((lo, hi), (Vec3::splat(-0.5), Vec3::splat(0.5)));
        let (lo, hi) = cylinder().bounds.unwrap();
        assert!((hi.y - lo.y - 1.0).abs() < 1e-6 && (hi.x - 0.5).abs() < 1e-6);
        let (lo, hi) = torus().bounds.unwrap();
        assert!((hi.x - 0.5).abs() < 1e-6 && (lo.z + 0.15).abs() < 1e-6);
    }

    #[test]
    fn the_pyramid_of_the_stories() {
        let positions = [-0.5, 0., -0.5, 0.5, 0., -0.5, 0.5, 0., 0.5, -0.5, 0., 0.5, 0., 1., 0.];
        let indices = [0, 1, 2, 0, 2, 3, 0, 4, 1, 1, 4, 2, 2, 4, 3, 3, 4, 0];
        assert_eq!(mesh(&positions, Some(&indices)).vertices.len(), 18);
        // an index past the corners drops its triangle rather than panic
        assert_eq!(mesh(&positions, Some(&[0, 1, 9])).vertices.len(), 0);
    }
}
