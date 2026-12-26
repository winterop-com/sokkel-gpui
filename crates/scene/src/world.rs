//! The app's objects in the world. Every mesh has its world matrix and its color. A ray selects an
//! object, first by its bounds and then by its triangles. The module also gives the picture that
//! the GPU draws.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use glam::{Mat4, Vec3};
use gpui::{Hsla, Rgba, rgb};
use sokkel_gpui::Tokens;

use crate::geometry::{self, Triangles};
use crate::gpu::{Instance, LineVertex, MeshRef, Picture, Primitive, Uniforms};
use crate::scene::{SceneMesh, SceneObject, SceneShape, ShapeKind, css_color};
use crate::view::Camera;

/// The primitives' triangles, made once for picking and bounds.
fn primitive(kind: Primitive) -> Arc<Triangles> {
    static ALL: OnceLock<HashMap<Primitive, Arc<Triangles>>> = OnceLock::new();
    ALL.get_or_init(|| Primitive::ALL.iter().map(|&p| (p, Arc::new(p.triangles()))).collect())[&kind].clone()
}

/// An app's mesh's triangles, kept by the hash of its numbers so a scene drawn again builds none.
#[derive(Clone, Default)]
pub(crate) struct Meshes(HashMap<u64, Arc<Triangles>>);

impl Meshes {
    fn get(&mut self, mesh: &SceneMesh) -> (u64, Arc<Triangles>) {
        let key = mesh.key();
        let made = || Arc::new(geometry::mesh(mesh.positions(), mesh.indices()));
        (key, self.0.entry(key).or_insert_with(made).clone())
    }
}

/// One mesh of the scene as drawn: which object it belongs to, its triangles and where they stand.
pub(crate) struct Part {
    pub object: usize,
    pub mesh: MeshRef,
    pub triangles: Arc<Triangles>,
    pub world: Mat4,
    pub color: Rgba,
}

/// The scene's meshes in the world.
pub(crate) struct World {
    pub parts: Vec<Part>,
}

impl World {
    pub fn new(objects: &[SceneObject], tokens: &Tokens, meshes: &mut Meshes) -> Self {
        let mut parts = Vec::new();
        let shape_color = Rgba::from(tokens.color("muted-foreground"));
        for (index, object) in objects.iter().enumerate() {
            lay(
                &object.shape,
                Mat4::IDENTITY,
                index,
                tokens,
                shape_color,
                meshes,
                &mut parts,
            );
        }
        // an app's mesh no object wears any more is let go
        meshes.0.retain(|_, triangles| Arc::strong_count(triangles) > 1);
        Self { parts }
    }

    /// The least box holding the object's meshes, from each mesh's own box turned into the world,
    /// as three.js's `Box3.setFromObject`.
    pub fn bounds(&self, object: Option<usize>) -> Option<(Vec3, Vec3)> {
        let mut all: Option<(Vec3, Vec3)> = None;
        for part in self.parts.iter().filter(|p| object.is_none_or(|o| p.object == o)) {
            let Some((lo, hi)) = part.triangles.bounds else {
                continue;
            };
            for i in 0..8 {
                let corner = Vec3::new(
                    if i & 1 == 0 { lo.x } else { hi.x },
                    if i & 2 == 0 { lo.y } else { hi.y },
                    if i & 4 == 0 { lo.z } else { hi.z },
                );
                let p = part.world.transform_point3(corner);
                all = Some(all.map_or((p, p), |(a, b)| (a.min(p), b.max(p))));
            }
        }
        all
    }

    /// The object whose front face the ray from `start` along `direction` meets first.
    pub fn pick(&self, start: Vec3, direction: Vec3) -> Option<usize> {
        let mut best: Option<(f32, usize)> = None;
        for part in &self.parts {
            let Some((lo, hi)) = part.triangles.bounds else {
                continue;
            };
            let inverse = part.world.inverse();
            let origin = inverse.transform_point3(start);
            let toward = inverse.transform_vector3(direction);
            let Some(enter) = ray_box(origin, toward, lo, hi) else {
                continue;
            };
            if best.is_some_and(|(at, _)| enter > at) {
                continue;
            }
            for [a, b, c] in part.triangles.faces() {
                if let Some(t) = ray_triangle(origin, toward, a, b, c)
                    && best.is_none_or(|(at, _)| t < at)
                {
                    best = Some((t, part.object));
                }
            }
        }
        best.map(|(_, object)| object)
    }
}

fn lay(
    shape: &SceneShape,
    parent: Mat4,
    object: usize,
    tokens: &Tokens,
    shape_color: Rgba,
    meshes: &mut Meshes,
    parts: &mut Vec<Part>,
) {
    let world = parent * shape.matrix();
    let color = || {
        shape
            .color
            .as_deref()
            .map_or(shape_color, |css| css_color(tokens, css, shape_color))
    };
    let (mesh, triangles) = match (shape.kind, &shape.mesh) {
        (ShapeKind::Group, _) => {
            for child in &shape.children {
                lay(child, world, object, tokens, shape_color, meshes, parts);
            }
            return;
        }
        (ShapeKind::Mesh, Some(mesh)) => {
            let (key, triangles) = meshes.get(mesh);
            (
                MeshRef::Mesh {
                    key,
                    triangles: triangles.clone(),
                },
                triangles,
            )
        }
        (kind, _) => {
            let kind = match kind {
                ShapeKind::Sphere => Primitive::Sphere,
                ShapeKind::Cylinder => Primitive::Cylinder,
                ShapeKind::Cone => Primitive::Cone,
                ShapeKind::Plane => Primitive::Plane,
                ShapeKind::Torus => Primitive::Torus,
                _ => Primitive::Box,
            };
            (MeshRef::Primitive(kind), primitive(kind))
        }
    };
    parts.push(Part {
        object,
        mesh,
        triangles,
        world,
        color: color(),
    });
}

/// Where the ray enters the box, if it meets it ahead of its start.
fn ray_box(origin: Vec3, direction: Vec3, lo: Vec3, hi: Vec3) -> Option<f32> {
    let inverse = direction.recip();
    let a = (lo - origin) * inverse;
    let b = (hi - origin) * inverse;
    let near = a.min(b).max_element();
    let far = a.max(b).min_element();
    (far >= near.max(0.0) && far.is_finite()).then_some(near.max(0.0))
}

/// Where the ray meets the triangle's front face, by Möller and Trumbore's test.
fn ray_triangle(origin: Vec3, direction: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let ab = b - a;
    let ac = c - a;
    let p = direction.cross(ac);
    let det = ab.dot(p);
    // a face seen from behind is not met, as three.js's front side is not
    if det < 1e-9 {
        return None;
    }
    let inverse = 1.0 / det;
    let s = origin - a;
    let u = s.dot(p) * inverse;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(ab);
    let v = direction.dot(q) * inverse;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = ac.dot(q) * inverse;
    (t > 0.0).then_some(t)
}

/// A color as the scene draws it: linear, its alpha straight.
fn linear(color: Rgba, alpha: f32) -> [f32; 4] {
    let channel = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    [channel(color.r), channel(color.g), channel(color.b), alpha]
}

/// How many lines the ground grid has each way, a unit apart.
pub(crate) const GRID_LINES: i32 = 40;

/// What the picture is drawn with beyond the objects.
pub(crate) struct Look {
    pub grid: bool,
    pub outline: Option<(Vec3, Vec3)>,
}

/// The picture of the world from `camera` on a canvas of `aspect`: the objects lit from above
/// under fog in the ground's color, the grid with its X and Z axes, and the selection's box.
pub(crate) fn picture(world: &World, camera: &Camera, aspect: f32, tokens: &Tokens, look: &Look) -> Picture {
    let ink = |color: Hsla, alpha: f32| linear(color.into(), alpha);
    let ground = ink(tokens.color("canvas"), 1.0);
    let view = camera.view();
    let view_proj = camera.projection(aspect) * view;
    let mut lines = Vec::new();
    if look.grid {
        let rule = ink(tokens.color("border-strong"), 0.45);
        let half = GRID_LINES as f32 / 2.0;
        let y = 0.01;
        for i in 0..=GRID_LINES {
            let at = i as f32 - half;
            for (from, to) in [([at, y, -half], [at, y, half]), ([-half, y, at], [half, y, at])] {
                lines.push(LineVertex {
                    position: from,
                    color: rule,
                });
                lines.push(LineVertex {
                    position: to,
                    color: rule,
                });
            }
        }
        let x = ink(tokens.color("axis-x"), 1.0);
        let z = ink(tokens.color("axis-z"), 1.0);
        lines.extend([
            LineVertex {
                position: [-half, y, 0.0],
                color: x,
            },
            LineVertex {
                position: [half, y, 0.0],
                color: x,
            },
            LineVertex {
                position: [0.0, y, -half],
                color: z,
            },
            LineVertex {
                position: [0.0, y, half],
                color: z,
            },
        ]);
    }
    if let Some((lo, hi)) = look.outline {
        let edge = ink(tokens.color("primary"), 1.0);
        let corner = |i: usize| {
            [
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            ]
        };
        for (a, b) in [
            (0, 1),
            (2, 3),
            (4, 5),
            (6, 7),
            (0, 2),
            (1, 3),
            (4, 6),
            (5, 7),
            (0, 4),
            (1, 5),
            (2, 6),
            (3, 7),
        ] {
            lines.push(LineVertex {
                position: corner(a),
                color: edge,
            });
            lines.push(LineVertex {
                position: corner(b),
                color: edge,
            });
        }
    }
    // The lights are three.js's in the web's scene: a hemisphere light (white sky, a slate ground
    // of 0x445566, 1.6) and a white sun of 2.2 from (-8, 14, 6). They are light, not paint: no token
    // names them on either side.
    let slate = linear(rgb(0x445566), 1.0);
    Picture {
        uniforms: Uniforms {
            view_proj: view_proj.to_cols_array_2d(),
            view: view.to_cols_array_2d(),
            sun: Vec3::new(-8.0, 14.0, 6.0).normalize().extend(2.2).to_array(),
            sky: [1.0, 1.0, 1.0, 1.6],
            ground: slate,
            fog_color: ground,
            fog: [40.0, 90.0, 0.0, 0.0],
            eye: camera.position.extend(1.0).to_array(),
        },
        clear: ground,
        meshes: world
            .parts
            .iter()
            .map(|part| (part.mesh.clone(), Instance::new(part.world, linear(part.color, 1.0))))
            .collect(),
        lines,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ray_meets_the_front_of_a_box_only() {
        let a = Vec3::new(-0.5, -0.5, 0.5);
        let b = Vec3::new(0.5, -0.5, 0.5);
        let c = Vec3::new(0.5, 0.5, 0.5);
        // from the front (the face's normal is +Z)
        assert!(ray_triangle(Vec3::new(0.2, -0.2, 3.0), Vec3::NEG_Z, a, b, c).is_some());
        // from behind
        assert!(ray_triangle(Vec3::new(0.2, -0.2, -3.0), Vec3::Z, a, b, c).is_none());
        assert_eq!(
            ray_box(
                Vec3::new(0.0, 0.0, 3.0),
                Vec3::NEG_Z,
                Vec3::splat(-0.5),
                Vec3::splat(0.5)
            ),
            Some(2.5)
        );
        assert_eq!(
            ray_box(
                Vec3::new(2.0, 0.0, 3.0),
                Vec3::NEG_Z,
                Vec3::splat(-0.5),
                Vec3::splat(0.5)
            ),
            None
        );
    }
}
