//! The view of a viewport on its scene, and the camera that orbits it. It follows sokkel-ui's
//! `AxisGizmo.shared.ts` (the views, the turn of a camera along a direction, the ends of the
//! gizmo). It also has the part of `OrbitControls` from three.js that the canvas uses (turn, pan,
//! dolly).

use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use gpui::{Bounds, Pixels, Point, point, px};

/// The view of a viewport on its scene: in perspective from any direction, or along one of the six
/// axes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SceneView {
    #[default]
    Persp,
    Top,
    Bottom,
    Front,
    Back,
    Right,
    Left,
}

impl SceneView {
    pub const ALL: [SceneView; 7] = [
        SceneView::Persp,
        SceneView::Top,
        SceneView::Bottom,
        SceneView::Front,
        SceneView::Back,
        SceneView::Right,
        SceneView::Left,
    ];

    /// The name of the view, as on the web (`persp`, `top`, ...).
    pub fn name(self) -> &'static str {
        match self {
            Self::Persp => "persp",
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Front => "front",
            Self::Back => "back",
            Self::Right => "right",
            Self::Left => "left",
        }
    }

    /// The direction from the target to the camera in this view. The top and bottom views are at a
    /// very small angle toward the front, so that up stays defined.
    pub fn direction(self) -> [f32; 3] {
        match self {
            Self::Persp => [0.6, 0.45, 0.66],
            Self::Right => [1.0, 0.0, 0.0],
            Self::Left => [-1.0, 0.0, 0.0],
            Self::Top => [0.0, 1.0, 0.001],
            Self::Bottom => [0.0, -1.0, 0.001],
            Self::Front => [0.0, 0.0, 1.0],
            Self::Back => [0.0, 0.0, -1.0],
        }
    }

    /// The view of a camera in `direction` from its target, or `Persp` when it is not on an axis.
    pub fn of(direction: [f32; 3]) -> SceneView {
        let [x, y, z] = Vec3::from(direction).normalize_or_zero().to_array();
        let near = 0.999;
        if x > near {
            Self::Right
        } else if x < -near {
            Self::Left
        } else if y > near {
            Self::Top
        } else if y < -near {
            Self::Bottom
        } else if z > near {
            Self::Front
        } else if z < -near {
            Self::Back
        } else {
            Self::Persp
        }
    }
}

/// A turn as a unit quaternion, `[x, y, z, w]`, in the order of three.js.
pub type Orientation = [f32; 4];

/// The turn of a camera standing along `direction` from its target and looking at it, with the
/// world's up as its up, as three.js's `lookAt` turns a camera.
pub(crate) fn look_orientation(direction: [f32; 3]) -> Orientation {
    let back = Vec3::from(direction).normalize_or_zero();
    let right = Vec3::Y.cross(back).normalize_or_zero();
    let up = back.cross(right);
    Quat::from_mat3(&Mat3::from_cols(right, up, back))
        .normalize()
        .to_array()
}

/// One end of an axis as the gizmo draws it: where on its face, and how near the viewer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GizmoEnd {
    /// 0 for X, 1 for Y, 2 for Z.
    pub axis: usize,
    /// 1 for the positive end, drawn with its letter, -1 for the negative, drawn faint.
    pub sign: i8,
    /// The view pressing it looks down.
    pub view: SceneView,
    /// Across and down the face from its center, at most `radius`.
    pub x: f32,
    pub y: f32,
    /// How near the viewer: an end drawn later covers one drawn before.
    pub depth: f32,
}

/// The view down each end of an axis: from the end, looking back at the target.
fn axis_view(axis: usize, sign: i8) -> SceneView {
    match (axis, sign) {
        (0, 1) => SceneView::Right,
        (0, _) => SceneView::Left,
        (1, 1) => SceneView::Top,
        (1, _) => SceneView::Bottom,
        (_, 1) => SceneView::Front,
        _ => SceneView::Back,
    }
}

/// The six ends of the world's axes as a camera turned by `orientation` sees them, `radius` from
/// the gizmo's center, farthest first, so drawing them in order puts the nearest on top.
pub(crate) fn gizmo_ends(orientation: Orientation, radius: f32) -> Vec<GizmoEnd> {
    let inverse = Quat::from_array(orientation).inverse();
    let mut ends = Vec::with_capacity(6);
    for axis in 0..3 {
        for sign in [1_i8, -1] {
            let mut unit = [0.0; 3];
            unit[axis] = f32::from(sign);
            let [sx, sy, sz] = (inverse * Vec3::from(unit)).to_array();
            ends.push(GizmoEnd {
                axis,
                sign,
                view: axis_view(axis, sign),
                x: sx * radius,
                y: -sy * radius,
                depth: sz,
            });
        }
    }
    ends.sort_by(|a, b| a.depth.total_cmp(&b.depth));
    ends
}

/// The camera at the start: its position, the point that it looks at, and its vertical field of
/// view in degrees. It is the same as `SceneCamera` on the web.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneCamera {
    pub position: [f32; 3],
    pub target: [f32; 3],
    /// The vertical field of view in degrees. The default is 42.
    pub fov: f32,
}

impl Default for SceneCamera {
    /// The camera at (15, 11, 17), which looks at the origin, as the default of the web canvas.
    fn default() -> Self {
        Self {
            position: [15.0, 11.0, 17.0],
            target: [0.0; 3],
            fov: 42.0,
        }
    }
}

impl SceneCamera {
    pub fn new(position: [f32; 3], target: [f32; 3]) -> Self {
        Self {
            position,
            target,
            ..Default::default()
        }
    }

    pub fn fov(mut self, degrees: f32) -> Self {
        self.fov = degrees;
        self
    }
}

/// The box a canvas fills in its window, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Room {
    pub origin: Vec2,
    pub size: Vec2,
}

impl Room {
    pub fn aspect(&self) -> f32 {
        self.size.x / self.size.y.max(1.0)
    }

    pub fn contains(&self, at: Vec2) -> bool {
        at.cmpge(self.origin).all() && at.cmple(self.origin + self.size).all()
    }
}

impl From<Bounds<Pixels>> for Room {
    fn from(bounds: Bounds<Pixels>) -> Self {
        Self {
            origin: Vec2::new(bounds.origin.x.into(), bounds.origin.y.into()),
            size: Vec2::new(bounds.size.width.into(), bounds.size.height.into()),
        }
    }
}

/// A point of the window as the camera's math reads it, and back.
pub(crate) fn at(position: Point<Pixels>) -> Vec2 {
    Vec2::new(position.x.into(), position.y.into())
}

pub(crate) fn on_screen(at: Vec2) -> Point<Pixels> {
    point(px(at.x), px(at.y))
}

pub(crate) const NEAR: f32 = 0.1;
pub(crate) const FAR: f32 = 1000.0;

/// The canvas's camera as it moves: three.js's `PerspectiveCamera` under `OrbitControls`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Camera {
    pub position: Vec3,
    pub target: Vec3,
    pub fov: f32,
}

impl From<SceneCamera> for Camera {
    fn from(camera: SceneCamera) -> Self {
        Self {
            position: camera.position.into(),
            target: camera.target.into(),
            fov: camera.fov,
        }
    }
}

impl Camera {
    pub fn view(&self) -> Mat4 {
        glam::camera::rh::view::look_at_mat4(self.position, self.target, Vec3::Y)
    }

    pub fn projection(&self, aspect: f32) -> Mat4 {
        glam::camera::rh::proj::directx::perspective(self.fov.to_radians(), aspect.max(1e-3), NEAR, FAR)
    }

    /// The camera's turn in the world, as three.js's `camera.quaternion`.
    pub fn orientation(&self) -> Orientation {
        let rotation = Mat3::from_mat4(self.view()).transpose();
        Quat::from_mat3(&rotation).normalize().to_array()
    }

    /// The camera's right, up and back in the world.
    pub fn axes(&self) -> (Vec3, Vec3, Vec3) {
        let rotation = Mat3::from_mat4(self.view()).transpose();
        (rotation.x_axis, rotation.y_axis, rotation.z_axis)
    }

    /// Turns the camera about its target as a drag of `delta` points on a canvas `height` tall does:
    /// a full turn across the canvas's height, the polar angle kept off the poles.
    pub fn orbit(&mut self, delta: Vec2, height: f32) {
        let offset = self.position - self.target;
        let radius = offset.length();
        if radius <= 0.0 {
            return;
        }
        let mut theta = offset.x.atan2(offset.z);
        let mut phi = (offset.y / radius).clamp(-1.0, 1.0).acos();
        theta -= std::f32::consts::TAU * delta.x / height;
        phi -= std::f32::consts::TAU * delta.y / height;
        // far enough off that the offset still says the heading where the target stands far out
        let eps = 1e-3;
        phi = phi.clamp(eps, std::f32::consts::PI - eps);
        self.position = self.target
            + Vec3::new(
                radius * phi.sin() * theta.sin(),
                radius * phi.cos(),
                radius * phi.sin() * theta.cos(),
            );
    }

    /// Moves the camera and its target across the screen as a right drag of `delta` points does:
    /// the scene follows the pointer at the target's distance.
    pub fn pan(&mut self, delta: Vec2, height: f32) {
        let distance = (self.position - self.target).length() * (self.fov.to_radians() / 2.0).tan();
        let (right, up, _) = self.axes();
        let shift = -right * (2.0 * delta.x * distance / height) + up * (2.0 * delta.y * distance / height);
        self.position += shift;
        self.target += shift;
    }

    /// Moves the camera toward its target (`scale` below 1) or away (above 1).
    pub fn dolly(&mut self, scale: f32) {
        let offset = self.position - self.target;
        let radius = (offset.length() * scale).clamp(NEAR * 2.0, FAR / 2.0);
        self.position = self.target + offset.normalize_or(Vec3::Z) * radius;
    }

    /// Where a camera looking down `view` from the same distance stands.
    pub fn looking(&self, view: SceneView) -> Camera {
        let distance = (self.position - self.target).length();
        let direction = Vec3::from(view.direction()).normalize();
        Camera {
            position: self.target + direction * distance,
            ..*self
        }
    }

    /// The ray from the camera through `at` on a canvas filling `room`: its start and direction.
    pub fn ray(&self, room: Room, at: Vec2) -> (Vec3, Vec3) {
        let x = (at.x - room.origin.x) / room.size.x * 2.0 - 1.0;
        let y = -((at.y - room.origin.y) / room.size.y * 2.0 - 1.0);
        let inverse = (self.projection(room.aspect()) * self.view()).inverse();
        let near = inverse.project_point3(Vec3::new(x, y, 0.0));
        let far = inverse.project_point3(Vec3::new(x, y, 1.0));
        (near, (far - near).normalize())
    }

    /// Where `point` stands on a canvas filling `room`, or `None` behind the camera.
    pub fn project(&self, room: Room, point: Vec3) -> Option<Vec2> {
        let clip = self.projection(room.aspect()) * self.view() * point.extend(1.0);
        if clip.w <= 1e-5 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        Some(Vec2::new(
            room.origin.x + (ndc.x + 1.0) / 2.0 * room.size.x,
            room.origin.y + (1.0 - ndc.y) / 2.0 * room.size.y,
        ))
    }

    /// Eases from `self` toward `to` by `k` (0 to 1).
    pub fn lerp(&self, to: &Camera, k: f32) -> Camera {
        Camera {
            position: self.position.lerp(to.position, k),
            target: self.target.lerp(to.target, k),
            fov: self.fov,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: [f32; 4], b: [f32; 4]) -> bool {
        // a quaternion and its negation are the same turn
        let same = a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1e-4);
        let opposite = a.iter().zip(&b).all(|(x, y)| (x + y).abs() < 1e-4);
        same || opposite
    }

    #[test]
    fn a_camera_dragged_over_the_pole_keeps_its_heading() {
        for target in [Vec3::new(3.0, 0.5, 2.0), Vec3::new(60.0, 0.0, 70.0)] {
            let mut camera = Camera {
                position: target + Vec3::new(1.0, 1.0, 2.3),
                target,
                fov: 42.0,
            };
            let heading = |camera: &Camera| {
                let (right, _, _) = camera.axes();
                right.x.atan2(right.z)
            };
            let before = heading(&camera);
            for _ in 0..40 {
                camera.orbit(Vec2::new(0.0, 20.0), 400.0);
            }
            let after = heading(&camera);
            assert!((after - before).abs() < 0.02, "{target}: {before} then {after}");
        }
    }

    #[test]
    fn a_camera_turns_as_look_orientation_says() {
        for view in SceneView::ALL {
            let camera = Camera {
                position: Vec3::from(view.direction()) * 10.0,
                target: Vec3::ZERO,
                fov: 42.0,
            };
            assert!(
                near(camera.orientation(), look_orientation(view.direction())),
                "{view:?}: {:?} against {:?}",
                camera.orientation(),
                look_orientation(view.direction())
            );
        }
    }

    #[test]
    fn the_ends_of_the_front_view() {
        // looking down Z from the front, X runs right, Y up, and Z toward the viewer, drawn last
        let ends = gizmo_ends(look_orientation(SceneView::Front.direction()), 26.0);
        let x = ends.iter().find(|end| end.axis == 0 && end.sign == 1).unwrap();
        assert!((x.x - 26.0).abs() < 1e-3 && x.y.abs() < 1e-3);
        let y = ends.iter().find(|end| end.axis == 1 && end.sign == 1).unwrap();
        assert!((y.y + 26.0).abs() < 1e-3);
        assert_eq!(ends.last().map(|end| (end.axis, end.sign)), Some((2, 1)));
    }

    #[test]
    fn views_of_directions() {
        for view in SceneView::ALL {
            assert_eq!(SceneView::of(view.direction()), view);
        }
    }

    #[test]
    fn a_ray_through_the_middle_runs_at_the_target() {
        let camera = Camera::from(SceneCamera::default());
        let room = Room {
            origin: Vec2::new(10.0, 20.0),
            size: Vec2::new(400.0, 300.0),
        };
        let (start, direction) = camera.ray(room, room.origin + room.size / 2.0);
        let toward = (camera.target - start).normalize();
        assert!(direction.dot(toward) > 0.9999);
        let middle = camera.project(room, camera.target).unwrap();
        assert!((middle - (room.origin + room.size / 2.0)).length() < 1e-3);
    }
}
