//! The handles on the selected object, after `TransformControls` of three.js with the settings of
//! the web canvas (size 0.9).
//!
//! - They are arrows and planes for move, rings for rotate, and boxes for scale. An axis has an
//!   arrow or a box at both ends.
//! - X, Y and Z are in the axis colors. The handle below the pointer or in a drag is in `warning`.
//! - They have a fixed size on the screen, and the window draws them on top of the scene.

use glam::{Quat, Vec2, Vec3};
use gpui::Hsla;
use sokkel_gpui::Tokens;

use crate::scene::SceneTransform;
use crate::tools::SceneTool;
use crate::view::{Camera, Room};

/// The axes along which a handle moves: those of the world, or those of the object, which turn with
/// it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TransformSpaceValue {
    #[default]
    World,
    Local,
}

impl TransformSpaceValue {
    pub fn name(self) -> &'static str {
        match self {
            Self::World => "world",
            Self::Local => "local",
        }
    }
}

/// The steps of the handles with snap on: units for move, degrees for rotate, and a share for
/// scale. The defaults are half a unit, 15 degrees and a tenth, as the `SNAP_STEPS` of the web.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneSnap {
    pub move_by: f32,
    pub rotate_by: f32,
    pub scale_by: f32,
}

impl Default for SceneSnap {
    fn default() -> Self {
        Self {
            move_by: 0.5,
            rotate_by: 15.0,
            scale_by: 0.1,
        }
    }
}

/// One handle: an axis's arrows (or a scale handle's boxes), a plane between two axes (named by the
/// third), a ring about an axis, the ring about the line of sight, the rotate tool's middle that
/// turns freely (three's trackball, `XYZE`), or the middle of the others (`XYZ`), which moves the
/// object across the view or scales it whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Handle {
    Axis(usize),
    Plane(usize),
    Ring(usize),
    View,
    Free,
    Middle,
}

impl Handle {
    /// Whether the axis's own handle lights with this one, as three lights every axis a handle works
    /// along.
    fn takes(self, axis: usize) -> bool {
        match self {
            Self::Axis(own) | Self::Ring(own) => own == axis,
            Self::Plane(normal) => normal != axis,
            Self::Free | Self::Middle => true,
            Self::View => false,
        }
    }
}

/// One piece of the handles as drawn: a line through its points, or the shape they bound.
#[derive(Clone, Debug)]
pub(crate) enum Mark {
    Line(Vec<Vec2>, f32, Hsla),
    Fill(Vec<Vec2>, Hsla),
}

/// The view ring's radius, in the handles' unit: wider than the axes' rings, as three's `E`.
const VIEW_RING: f32 = 0.75;

/// The free turn's reach, in the handles' unit: a press within it turns the object freely, as
/// three's `XYZE` picker sphere.
const FREE_REACH: f32 = 0.25;

/// The handles of a tool on an object, as they stand this frame.
pub(crate) struct Handles {
    tool: SceneTool,
    pivot: Vec3,
    axes: [Vec3; 3],
    /// The handles' unit in the world: three.js's gizmo scale at the object's distance.
    unit: f32,
    /// Points per world unit at the object's distance.
    scale: f32,
    eye: Vec3,
    /// How far the camera stands from the pivot.
    distance: f32,
}

const AXIS_KEYS: [&str; 3] = ["axis-x", "axis-y", "axis-z"];

impl Handles {
    /// The handles of `tool` on an object at `transform`, or `None` for a tool without handles.
    pub fn new(
        tool: SceneTool,
        space: TransformSpaceValue,
        transform: &SceneTransform,
        camera: &Camera,
        room: Room,
    ) -> Option<Self> {
        if !matches!(tool, SceneTool::Move | SceneTool::Rotate | SceneTool::Scale) {
            return None;
        }
        let pivot = Vec3::from(transform.position);
        // scale always runs along the object's own axes, as three.js's does
        let turn = if space == TransformSpaceValue::Local || tool == SceneTool::Scale {
            transform.quat()
        } else {
            Quat::IDENTITY
        };
        let distance = (camera.position - pivot).length();
        let tan = (camera.fov.to_radians() / 2.0).tan();
        let unit = distance * (1.9 * tan).min(7.0) * 0.9 / 4.0;
        let scale = room.size.y / (2.0 * distance * tan);
        Some(Self {
            tool,
            pivot,
            axes: [turn * Vec3::X, turn * Vec3::Y, turn * Vec3::Z],
            unit,
            scale,
            eye: (camera.position - pivot).normalize_or(Vec3::Z),
            distance,
        })
    }

    /// Whether an axis's handle shows: not when it points at the viewer.
    fn axis_shows(&self, axis: usize) -> bool {
        self.axes[axis].dot(self.eye).abs() < 0.99
    }

    /// Whether a plane's handle shows: not when seen edge on.
    fn plane_shows(&self, normal: usize) -> bool {
        self.axes[normal].dot(self.eye).abs() > 0.2
    }

    fn at(&self, camera: &Camera, room: Room, offset: Vec3) -> Option<Vec2> {
        camera.project(room, self.pivot + offset * self.unit)
    }

    /// Where an axis's handle stands on both sides of the pivot, each at `lengths` out; an end
    /// behind the camera is left out.
    fn ends<const N: usize>(&self, camera: &Camera, room: Room, axis: usize, lengths: [f32; N]) -> Vec<[Vec2; N]> {
        let end = |side: f32| {
            let along = lengths.map(|length| self.at(camera, room, self.axes[axis] * length * side));
            along
                .iter()
                .all(Option::is_some)
                .then(|| along.map(Option::unwrap_or_default))
        };
        [1.0, -1.0].into_iter().filter_map(end).collect()
    }

    /// A ring about `axis` as points on the screen, each with whether it faces the viewer.
    fn ring(&self, camera: &Camera, room: Room, axis: usize) -> Vec<(Vec2, bool)> {
        let (u, v) = (self.axes[(axis + 1) % 3], self.axes[(axis + 2) % 3]);
        (0..=64)
            .filter_map(|i| {
                let a = i as f32 / 64.0 * std::f32::consts::TAU;
                let offset = (u * a.cos() + v * a.sin()) * 0.5;
                let front = offset.dot(self.eye) >= -1e-4;
                self.at(camera, room, offset).map(|p| (p, front))
            })
            .collect()
    }

    /// The ring about the line of sight, facing the viewer, as points on the screen.
    fn view_ring(&self, camera: &Camera, room: Room) -> Vec<Vec2> {
        self.facing(camera, room, VIEW_RING)
    }

    /// A circle `radius` across facing the viewer, as points on the screen.
    fn facing(&self, camera: &Camera, room: Room, radius: f32) -> Vec<Vec2> {
        let u = self.eye.any_orthonormal_vector();
        let v = self.eye.cross(u);
        (0..=64)
            .filter_map(|i| {
                let a = i as f32 / 64.0 * std::f32::consts::TAU;
                self.at(camera, room, (u * a.cos() + v * a.sin()) * radius)
            })
            .collect()
    }

    /// The handle under `pointer`, if any.
    pub fn hit(&self, camera: &Camera, room: Room, pointer: Vec2) -> Option<Handle> {
        let reach = 7.0;
        let mut best: Option<(f32, Handle)> = None;
        let mut offer = |distance: f32, handle: Handle| {
            if distance <= reach && best.is_none_or(|(d, _)| distance < d) {
                best = Some((distance, handle));
            }
        };
        let center = self.at(camera, room, Vec3::ZERO)?;
        match self.tool {
            SceneTool::Move | SceneTool::Scale => {
                for axis in 0..3 {
                    if !self.axis_shows(axis) {
                        continue;
                    }
                    let length = if self.tool == SceneTool::Move { 0.6 } else { 0.54 };
                    for [end] in self.ends(camera, room, axis, [length]) {
                        offer(segment_distance(pointer, center, end), Handle::Axis(axis));
                    }
                }
                // three's middle is taken as far out as its larger picker stands before the axes'
                let middle = if self.tool == SceneTool::Move { 0.12 } else { 0.08 };
                if (pointer - center).length() <= middle * self.unit * self.scale + 2.0 {
                    offer(-0.5, Handle::Middle);
                }
                for normal in (0..3).filter(|&normal| self.plane_shows(normal)) {
                    if self
                        .plane_quad(camera, room, normal)
                        .is_some_and(|quad| inside(pointer, &quad))
                    {
                        offer(-1.0, Handle::Plane(normal));
                    }
                }
            }
            SceneTool::Rotate => {
                for axis in 0..3 {
                    let ring = self.ring(camera, room, axis);
                    let distance = ring
                        .windows(2)
                        .filter(|pair| pair[0].1 && pair[1].1)
                        .map(|pair| segment_distance(pointer, pair[0].0, pair[1].0))
                        .fold(f32::INFINITY, f32::min);
                    offer(distance, Handle::Ring(axis));
                }
                let distance = self
                    .view_ring(camera, room)
                    .windows(2)
                    .map(|pair| segment_distance(pointer, pair[0], pair[1]))
                    .fold(f32::INFINITY, f32::min);
                offer(distance, Handle::View);
                // inside the rings, nearest the middle, the object turns freely; a ring within
                // reach is taken first
                if (pointer - center).length() <= FREE_REACH * self.unit * self.scale {
                    offer(reach, Handle::Free);
                }
            }
            _ => {}
        }
        best.map(|(_, handle)| handle)
    }

    /// A plane handle's square on the screen: 0.15 square, 0.15 out along both of its axes.
    fn plane_quad(&self, camera: &Camera, room: Room, normal: usize) -> Option<[Vec2; 4]> {
        let (u, v) = (self.axes[(normal + 1) % 3], self.axes[(normal + 2) % 3]);
        let corner = |a: f32, b: f32| self.at(camera, room, u * a + v * b);
        Some([
            corner(0.075, 0.075)?,
            corner(0.225, 0.075)?,
            corner(0.225, 0.225)?,
            corner(0.075, 0.225)?,
        ])
    }

    /// The sides of the move handles' middle that face the viewer: three's octahedron, a tenth out
    /// along each axis.
    fn middle(&self, camera: &Camera, room: Room) -> Vec<Vec<Vec2>> {
        let sides = (0..8).map(|side| {
            let end = |axis: usize| self.axes[axis] * if side >> axis & 1 == 0 { 0.1 } else { -0.1 };
            [end(0), end(1), end(2)]
        });
        sides
            .filter(|[a, b, c]| (*a + *b + *c).dot(self.eye) > 0.0)
            .filter_map(|side| side.map(|corner| self.at(camera, room, corner)).into_iter().collect())
            .collect()
    }

    /// The handles as marks to draw in order, `hot` the one under the pointer or in a drag.
    pub fn marks(&self, t: &Tokens, camera: &Camera, room: Room, hot: Option<Handle>) -> Vec<Mark> {
        let mut marks = Vec::new();
        let Some(center) = self.at(camera, room, Vec3::ZERO) else {
            return marks;
        };
        let active = t.color("warning");
        let color = |handle: Handle, axis: usize| {
            let lit = match handle {
                Handle::Plane(_) => hot == Some(handle),
                _ => hot.is_some_and(|hot| hot.takes(axis)),
            };
            if lit { active } else { t.color(AXIS_KEYS[axis]) }
        };
        let middle = if hot == Some(Handle::Middle) {
            active
        } else {
            t.color("foreground").opacity(0.25)
        };
        let planes = || {
            let shown = (0..3).filter(|&normal| self.plane_shows(normal));
            shown.filter_map(|normal| {
                let handle = Handle::Plane(normal);
                let ink = color(handle, normal).opacity(if hot == Some(handle) { 1.0 } else { 0.5 });
                Some(Mark::Fill(self.plane_quad(camera, room, normal)?.to_vec(), ink))
            })
        };
        let width = 2.0;
        let half = (0.04 * self.unit * self.scale).max(3.0);
        let block = |at: Vec2, ink: Hsla| {
            let (a, b) = (Vec2::splat(half), Vec2::new(half, -half));
            Mark::Fill(vec![at - a, at + b, at + a, at - b], ink)
        };
        // three's line runs to the end that is ahead; the other's arrow or box stands alone
        let stem = |axis: usize, ink: Hsla| {
            let end = self.at(camera, room, self.axes[axis] * 0.5)?;
            Some(Mark::Line(vec![center, end], width, ink))
        };
        match self.tool {
            SceneTool::Move => {
                marks.extend(planes());
                for axis in self.order().into_iter().filter(|&axis| self.axis_shows(axis)) {
                    let ink = color(Handle::Axis(axis), axis);
                    marks.extend(stem(axis, ink));
                    for [base, tip] in self.ends(camera, room, axis, [0.5, 0.6]) {
                        let across = (tip - base).normalize_or_zero().perp() * half;
                        marks.push(Mark::Fill(vec![tip, base + across, base - across], ink));
                    }
                }
                let sides = self.middle(camera, room);
                marks.extend(sides.into_iter().map(|side| Mark::Fill(side, middle)));
            }
            SceneTool::Scale => {
                marks.extend(planes());
                for axis in self.order().into_iter().filter(|&axis| self.axis_shows(axis)) {
                    let ink = color(Handle::Axis(axis), axis);
                    marks.extend(stem(axis, ink));
                    let ends = self.ends(camera, room, axis, [0.5]);
                    marks.extend(ends.into_iter().map(|[end]| block(end, ink)));
                }
                marks.push(block(center, middle));
            }
            SceneTool::Rotate => {
                // the sphere's outline the rings lie on, as three's gray `XYZE` circle: in the
                // muted ink, the active one while the object turns freely
                let ink = if hot == Some(Handle::Free) {
                    active
                } else {
                    t.color("muted-foreground")
                };
                marks.push(Mark::Line(self.facing(camera, room, 0.5), 1.0, ink));
                for axis in 0..3 {
                    let ink = color(Handle::Ring(axis), axis);
                    let ring = self.ring(camera, room, axis);
                    // the half facing away is drawn faint and takes no press
                    let near = |i: usize| ring[i].1 && ring[i + 1].1;
                    let mut from = 0;
                    while from + 1 < ring.len() {
                        let to = (from + 1..ring.len() - 1)
                            .find(|&i| near(i) != near(from))
                            .unwrap_or(ring.len() - 1);
                        let (width, ink) = if near(from) {
                            (width, ink)
                        } else {
                            (1.0, ink.opacity(0.25))
                        };
                        let run = ring[from..=to].iter().map(|(at, _)| *at).collect();
                        marks.push(Mark::Line(run, width, ink));
                        from = to;
                    }
                }
                // the ring about the line of sight, faint as three's yellow `E` until it is hot
                let ink = if matches!(hot, Some(Handle::View | Handle::Free)) {
                    active
                } else {
                    t.paint("scene-canvas.base.rest.viewRing").ink.unwrap_or(active)
                };
                marks.push(Mark::Line(self.view_ring(camera, room), width, ink));
            }
            SceneTool::Select | SceneTool::Rect => {}
        }
        marks
    }

    /// The axes farthest from the viewer first, so the nearer are drawn over them.
    fn order(&self) -> [usize; 3] {
        let mut order = [0, 1, 2];
        order.sort_by(|&a, &b| self.axes[a].dot(self.eye).total_cmp(&self.axes[b].dot(self.eye)));
        order
    }

    /// Begins a drag on `handle` from `pointer`.
    pub fn begin(&self, handle: Handle, camera: &Camera, room: Room, pointer: Vec2, start: SceneTransform) -> Drag {
        let (origin, direction) = camera.ray(room, pointer);
        let mut drag = Drag {
            handle,
            start,
            pivot: self.pivot,
            axes: self.axes,
            pointer,
            eye: self.eye,
            distance: self.distance,
            from: Vec3::ZERO,
            along: 0.0,
            angle: 0.0,
            length: 0.5 * self.unit * self.scale,
        };
        match handle {
            Handle::Axis(axis) => drag.along = along(self.pivot, self.axes[axis], origin, direction).unwrap_or(0.0),
            Handle::Plane(normal) | Handle::Ring(normal) => {
                drag.from = meet(self.pivot, self.axes[normal], origin, direction).unwrap_or(self.pivot);
            }
            Handle::View | Handle::Free => {
                drag.from = meet(self.pivot, self.eye, origin, direction).unwrap_or(self.pivot);
            }
            Handle::Middle => {
                drag.from = meet(self.pivot, camera.axes().2, origin, direction).unwrap_or(self.pivot);
            }
        }
        drag
    }
}

/// A drag on a handle: what it began from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Drag {
    pub handle: Handle,
    pub start: SceneTransform,
    pivot: Vec3,
    axes: [Vec3; 3],
    pointer: Vec2,
    /// Toward the viewer from the pivot as the drag began: the view ring's axis.
    eye: Vec3,
    /// How far the camera stood from the pivot: the free turn's speed.
    distance: f32,
    /// Where the press met the handle's plane (a plane, a ring).
    from: Vec3,
    /// How far along the axis the press was (an arrow, a scale box).
    along: f32,
    /// How far a ring has turned so far, in radians, unsnapped.
    angle: f32,
    /// A scale handle's length on the screen.
    length: f32,
}

impl Drag {
    /// The object's transform with the pointer at `pointer`; `None` where the pointer's ray misses
    /// what the handle moves on, as above the horizon: the object stays where the drag had it.
    pub fn update(
        &mut self,
        tool: SceneTool,
        space: TransformSpaceValue,
        snap: Option<SceneSnap>,
        camera: &Camera,
        room: Room,
        pointer: Vec2,
    ) -> Option<SceneTransform> {
        let (origin, direction) = camera.ray(room, pointer);
        let start = self.start;
        let mut position = Vec3::from(start.position);
        let mut rotation = start.quat();
        let mut scale = Vec3::from(start.scale);
        let world = space == TransformSpaceValue::World;
        match (tool, self.handle) {
            (SceneTool::Move, Handle::Axis(axis)) => {
                let now = along(self.pivot, self.axes[axis], origin, direction)?;
                let mut moved = now - self.along;
                if let Some(snap) = snap.filter(|_| !world) {
                    moved = round_to(moved, snap.move_by);
                }
                position += self.axes[axis] * moved;
                if let Some(snap) = snap.filter(|_| world) {
                    position[axis] = round_to(position[axis], snap.move_by);
                }
            }
            (SceneTool::Move, Handle::Plane(normal)) => {
                let now = meet(self.pivot, self.axes[normal], origin, direction)?;
                let moved = now - self.from;
                let (a, b) = ((normal + 1) % 3, (normal + 2) % 3);
                match snap {
                    Some(snap) if world => {
                        position += moved;
                        position[a] = round_to(position[a], snap.move_by);
                        position[b] = round_to(position[b], snap.move_by);
                    }
                    Some(snap) => {
                        position += self.axes[a] * round_to(moved.dot(self.axes[a]), snap.move_by)
                            + self.axes[b] * round_to(moved.dot(self.axes[b]), snap.move_by);
                    }
                    None => position += moved,
                }
            }
            (SceneTool::Move, Handle::Middle) => {
                position += meet(self.pivot, camera.axes().2, origin, direction)? - self.from;
                // on the world's steps, whichever axes the others use
                if let Some(snap) = snap {
                    position = position.map(|at| round_to(at, snap.move_by));
                }
            }
            (SceneTool::Rotate, Handle::Ring(axis)) => {
                let normal = self.axes[axis];
                match meet(self.pivot, normal, origin, direction).filter(|_| direction.dot(normal).abs() > 0.05) {
                    Some(now) => {
                        let (v0, v1) = (self.from - self.pivot, now - self.pivot);
                        if v0.length_squared() > 1e-8 && v1.length_squared() > 1e-8 {
                            self.angle += normal.dot(v0.cross(v1)).atan2(v0.dot(v1));
                        }
                        self.from = now;
                    }
                    // seen edge on, the ring turns with the pointer across the screen
                    None => self.angle += (pointer.x - self.pointer.x) * 0.01,
                }
                self.pointer = pointer;
                let angle = match snap {
                    Some(snap) => round_to(self.angle, snap.rotate_by.to_radians()),
                    None => self.angle,
                };
                rotation = Quat::from_axis_angle(normal, angle) * rotation;
            }
            (SceneTool::Rotate, Handle::View) => {
                // about the line of sight as it stood at the press, the plane facing the viewer
                if let Some(now) = meet(self.pivot, self.eye, origin, direction) {
                    let (v0, v1) = (self.from - self.pivot, now - self.pivot);
                    if v0.length_squared() > 1e-8 && v1.length_squared() > 1e-8 {
                        self.angle += self.eye.dot(v0.cross(v1)).atan2(v0.dot(v1));
                    }
                    self.from = now;
                }
                self.pointer = pointer;
                let angle = match snap {
                    Some(snap) => round_to(self.angle, snap.rotate_by.to_radians()),
                    None => self.angle,
                };
                rotation = Quat::from_axis_angle(self.eye, angle) * rotation;
            }
            (SceneTool::Rotate, Handle::Free) => {
                // as three's trackball: about the axis across the pointer's travel, on the plane
                // facing the viewer, by how far it went, faster nearer the camera
                let now = meet(self.pivot, self.eye, origin, direction)?;
                let offset = now - self.from;
                let axis = offset.cross(self.eye).normalize_or_zero();
                if axis == Vec3::ZERO {
                    return Some(self.start);
                }
                let mut angle = offset.dot(axis.cross(self.eye)) * 20.0 / self.distance.max(1e-3);
                if let Some(snap) = snap {
                    angle = round_to(angle, snap.rotate_by.to_radians());
                }
                rotation = Quat::from_axis_angle(axis, angle) * rotation;
            }
            (SceneTool::Scale, Handle::Axis(axis)) => {
                let now = along(self.pivot, self.axes[axis], origin, direction)?;
                if self.along.abs() > 1e-6 {
                    scale[axis] *= now / self.along;
                }
                if let Some(snap) = snap {
                    scale[axis] = scale_to(scale[axis], snap.scale_by);
                }
            }
            (SceneTool::Scale, Handle::Plane(normal)) => {
                let now = meet(self.pivot, self.axes[normal], origin, direction)?;
                for axis in [(normal + 1) % 3, (normal + 2) % 3] {
                    let [from, to] = [self.from, now].map(|at| (at - self.pivot).dot(self.axes[axis]));
                    if from.abs() > 1e-6 {
                        scale[axis] *= to / from;
                    }
                    if let Some(snap) = snap {
                        scale[axis] = scale_to(scale[axis], snap.scale_by);
                    }
                }
            }
            (SceneTool::Scale, Handle::Middle) => {
                let moved = (pointer.x - self.pointer.x) - (pointer.y - self.pointer.y);
                scale *= (1.0 + moved / self.length.max(1.0)).max(0.01);
                if let Some(snap) = snap {
                    scale = scale.map(|s| scale_to(s, snap.scale_by));
                }
            }
            _ => return None,
        }
        Some(SceneTransform::from_parts(position, rotation, scale))
    }
}

fn round_to(value: f32, step: f32) -> f32 {
    if step > 0.0 {
        (value / step).round() * step
    } else {
        value
    }
}

/// A scale snapped to `step`, and never to 0, which nothing could scale back from.
fn scale_to(value: f32, step: f32) -> f32 {
    let to = round_to(value, step);
    if to == 0.0 { step } else { to }
}

/// How far along the line through `pivot` in `axis` the ray comes nearest to it.
fn along(pivot: Vec3, axis: Vec3, origin: Vec3, direction: Vec3) -> Option<f32> {
    let w = pivot - origin;
    let (a, b, c) = (axis.dot(axis), axis.dot(direction), direction.dot(direction));
    let (d, e) = (axis.dot(w), direction.dot(w));
    let denominator = a * c - b * b;
    (denominator.abs() > 1e-6).then_some((b * e - c * d) / denominator)
}

/// Where the ray meets the plane through `pivot` facing `normal`.
fn meet(pivot: Vec3, normal: Vec3, origin: Vec3, direction: Vec3) -> Option<Vec3> {
    let facing = normal.dot(direction);
    if facing.abs() < 1e-6 {
        return None;
    }
    let t = normal.dot(pivot - origin) / facing;
    (t > 0.0).then(|| origin + direction * t)
}

fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

fn inside(p: Vec2, quad: &[Vec2; 4]) -> bool {
    let mut sign = 0.0_f32;
    for i in 0..4 {
        let (a, b) = (quad[i], quad[(i + 1) % 4]);
        let cross = (b - a).x * (p - a).y - (b - a).y * (p - a).x;
        if cross.abs() < 1e-6 {
            continue;
        }
        if sign == 0.0 {
            sign = cross.signum();
        } else if cross.signum() != sign {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_point_along_an_axis() {
        // a ray straight down onto the X axis at x = 2
        let t = along(Vec3::ZERO, Vec3::X, Vec3::new(2.0, 5.0, 0.0), Vec3::NEG_Y).unwrap();
        assert!((t - 2.0).abs() < 1e-5);
        assert_eq!(
            meet(Vec3::ZERO, Vec3::Y, Vec3::new(1.0, 3.0, 2.0), Vec3::NEG_Y),
            Some(Vec3::new(1.0, 0.0, 2.0))
        );
    }

    #[test]
    fn the_view_ring_turns_the_object_about_the_line_of_sight() {
        use crate::view::SceneCamera;
        // looking straight down the Z axis at the origin: the line of sight is Z
        let camera = Camera::from(SceneCamera::new([0.0, 0.0, 10.0], [0.0, 0.0, 0.0]));
        let room = Room {
            origin: Vec2::ZERO,
            size: Vec2::new(800.0, 600.0),
        };
        let start = SceneTransform::default();
        let handles = Handles::new(SceneTool::Rotate, TransformSpaceValue::World, &start, &camera, room).unwrap();
        let ring = handles.view_ring(&camera, room);
        let center = camera.project(room, Vec3::ZERO).unwrap();
        // the ring stands wider than the axes' rings, and a press on it takes it
        let radius = (ring[0] - center).length();
        assert!(radius > 0.7 * handles.unit * handles.scale, "{radius}");
        let on = center + Vec2::new(radius, 0.0);
        assert_eq!(handles.hit(&camera, room, on), Some(Handle::View));
        // a quarter turn of the pointer about the center, counterclockwise as the viewer sees it
        let mut drag = handles.begin(Handle::View, &camera, room, on, start);
        let turned = drag.update(
            SceneTool::Rotate,
            TransformSpaceValue::World,
            None,
            &camera,
            room,
            center + Vec2::new(0.0, -radius),
        );
        let turned = turned.unwrap();
        assert!((turned.rotation[2] - 90.0).abs() < 0.5, "{turned:?}");
        assert!(
            turned.rotation[0].abs() < 0.5 && turned.rotation[1].abs() < 0.5,
            "{turned:?}"
        );
    }

    #[test]
    fn the_middle_turns_the_object_freely_across_the_pointers_travel() {
        use crate::view::SceneCamera;
        // seen from off every axis, so no ring stands edge on through the middle
        let camera = Camera::from(SceneCamera::new([4.0, 3.0, 10.0], [0.0, 0.0, 0.0]));
        let room = Room {
            origin: Vec2::ZERO,
            size: Vec2::new(800.0, 600.0),
        };
        let start = SceneTransform::default();
        let handles = Handles::new(SceneTool::Rotate, TransformSpaceValue::World, &start, &camera, room).unwrap();
        let center = camera.project(room, Vec3::ZERO).unwrap();
        assert_eq!(handles.hit(&camera, room, center), Some(Handle::Free));
        // a drag across the screen turns the object about an axis across it, facing the viewer
        let mut drag = handles.begin(Handle::Free, &camera, room, center, start);
        let turned = drag.update(
            SceneTool::Rotate,
            TransformSpaceValue::World,
            None,
            &camera,
            room,
            center + Vec2::new(20.0, 0.0),
        );
        let turned = turned.unwrap();
        let (axis, angle) = turned.quat().to_axis_angle();
        assert!(angle > 0.05, "{turned:?}");
        assert!(axis.dot(handles.eye).abs() < 0.01, "{axis:?}");
    }

    #[test]
    fn a_pointer_above_the_horizon_moves_nothing() {
        use crate::view::SceneCamera;
        let camera = Camera::from(SceneCamera::new([0.0, 2.0, 10.0], [0.0, 2.0, 0.0]));
        let room = Room {
            origin: Vec2::ZERO,
            size: Vec2::new(800.0, 600.0),
        };
        let start = SceneTransform::default();
        let handles = Handles::new(SceneTool::Move, TransformSpaceValue::World, &start, &camera, room).unwrap();
        let mut drag = handles.begin(Handle::Plane(1), &camera, room, Vec2::new(400.0, 500.0), start);
        let mut to = |y: f32| {
            let at = Vec2::new(400.0, y);
            drag.update(SceneTool::Move, TransformSpaceValue::World, None, &camera, room, at)
        };
        assert!(to(450.0).is_some());
        assert_eq!(to(100.0), None);
    }

    #[test]
    fn an_axis_is_taken_at_either_end() {
        use crate::view::SceneCamera;
        let camera = Camera::from(SceneCamera::new([0.0, 0.0, 10.0], [0.0, 0.0, 0.0]));
        let room = Room {
            origin: Vec2::ZERO,
            size: Vec2::new(800.0, 600.0),
        };
        let start = SceneTransform::default();
        let drag = |tool: SceneTool, by: f32| {
            let space = TransformSpaceValue::World;
            let handles = Handles::new(tool, space, &start, &camera, room).unwrap();
            let [left] = handles.ends(&camera, room, 0, [0.5])[1];
            assert_eq!(handles.hit(&camera, room, left), Some(Handle::Axis(0)));
            let mut drag = handles.begin(Handle::Axis(0), &camera, room, left, start);
            let to = left - Vec2::new(by, 0.0);
            drag.update(tool, space, None, &camera, room, to).unwrap()
        };
        // out to the left: the object goes there, and grows
        assert!(drag(SceneTool::Move, 40.0).position[0] < -0.1);
        assert!(drag(SceneTool::Scale, 40.0).scale[0] > 1.1);
    }

    #[test]
    fn the_middle_moves_the_object_across_the_view() {
        use crate::view::SceneCamera;
        let camera = Camera::from(SceneCamera::new([4.0, 3.0, 10.0], [0.0, 0.0, 0.0]));
        let room = Room {
            origin: Vec2::ZERO,
            size: Vec2::new(800.0, 600.0),
        };
        let start = SceneTransform::default();
        let (tool, space) = (SceneTool::Move, TransformSpaceValue::Local);
        let handles = Handles::new(tool, space, &start, &camera, room).unwrap();
        let center = camera.project(room, Vec3::ZERO).unwrap();
        assert_eq!(handles.hit(&camera, room, center), Some(Handle::Middle));
        let to = center + Vec2::new(60.0, -40.0);
        let mut drag = handles.begin(Handle::Middle, &camera, room, center, start);
        let moved = drag.update(tool, space, None, &camera, room, to).unwrap();
        // it follows the pointer, no nearer the camera and no farther
        let at = Vec3::from(moved.position);
        assert!((camera.project(room, at).unwrap() - to).length() < 0.5, "{moved:?}");
        assert!(at.dot(camera.axes().2).abs() < 1e-3, "{moved:?}");
        // with snapping, on the world's steps
        let snap = Some(SceneSnap::default());
        let stepped = drag.update(tool, space, snap, &camera, room, to).unwrap();
        assert!(stepped.position.iter().all(|at| (at * 2.0).fract().abs() < 1e-5));
    }

    #[test]
    fn a_plane_scales_its_two_axes_and_leaves_the_third() {
        use crate::view::SceneCamera;
        let camera = Camera::from(SceneCamera::new([0.0, 0.0, 10.0], [0.0, 0.0, 0.0]));
        let room = Room {
            origin: Vec2::ZERO,
            size: Vec2::new(800.0, 600.0),
        };
        let start = SceneTransform::default();
        let (tool, space) = (SceneTool::Scale, TransformSpaceValue::World);
        let handles = Handles::new(tool, space, &start, &camera, room).unwrap();
        let center = camera.project(room, Vec3::ZERO).unwrap();
        let quad = handles.plane_quad(&camera, room, 2).unwrap();
        let on = (quad[0] + quad[2]) / 2.0;
        assert_eq!(handles.hit(&camera, room, on), Some(Handle::Plane(2)));
        let mut drag = handles.begin(Handle::Plane(2), &camera, room, on, start);
        // twice as far out across, and three times up
        let to = center + (on - center) * Vec2::new(2.0, 3.0);
        let scaled = drag.update(tool, space, None, &camera, room, to).unwrap();
        for (axis, by) in [2.0, 3.0, 1.0].into_iter().enumerate() {
            assert!((scaled.scale[axis] - by).abs() < 1e-3, "{scaled:?}");
        }
    }

    #[test]
    fn snapping_rounds_to_the_step() {
        assert_eq!(round_to(1.26, 0.5), 1.5);
        assert_eq!(round_to(-0.2, 0.5), -0.0);
        assert_eq!(scale_to(0.1, 0.5), 0.5);
        assert!((round_to(20f32.to_radians(), 15f32.to_radians()) - 15f32.to_radians()).abs() < 1e-6);
    }
}
