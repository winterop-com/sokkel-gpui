//! The scene as the editor keeps it, after the web's `model.ts`: objects made from prefabs, each placed,
//! tinted and maybe scripted.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use sokkel_gpui_scene::{SceneMesh, SceneObject, SceneShape, SceneTransform, ShapeKind};
use tidevann_shared::backend::Row;

use crate::js::{base36, round as js_round};

/// The kinds of object the project's prefabs make, in the order the web lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrefabId {
    Lighthouse,
    Pier,
    Buoy,
    Trawler,
    Skiff,
    Rock,
}

impl PrefabId {
    /// Every prefab, as `Object.keys(PREFABS)` lists them.
    pub const ALL: [PrefabId; 6] = [
        Self::Lighthouse,
        Self::Pier,
        Self::Buoy,
        Self::Trawler,
        Self::Skiff,
        Self::Rock,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Lighthouse => "lighthouse",
            Self::Pier => "pier",
            Self::Buoy => "buoy",
            Self::Trawler => "trawler",
            Self::Skiff => "skiff",
            Self::Rock => "rock",
        }
    }

    pub fn of(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.id() == id)
    }

    /// The prefab's name and the tint a new one has.
    pub fn prefab(self) -> Prefab {
        let (name, color) = match self {
            Self::Lighthouse => ("Lighthouse", "#b22222"),
            Self::Pier => ("Pier", "#cd853f"),
            Self::Buoy => ("Buoy", "#b22222"),
            Self::Trawler => ("Trawler", "#4682b4"),
            Self::Skiff => ("Skiff", "#2e8b57"),
            Self::Rock => ("Rock", "#696969"),
        };
        Prefab { id: self, name, color }
    }
}

pub type Vector3 = [f64; 3];

/// One object of the scene.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Thing {
    pub id: String,
    pub name: String,
    pub prefab: PrefabId,
    pub position: Vector3,
    pub rotation: Vector3,
    pub scale: Vector3,
    /// The tint of its body, as `#rrggbb`.
    pub color: String,
    /// Drawn in the viewport.
    pub visible: bool,
    /// The id of the script that plays it, if one does.
    pub script: Option<String>,
}

/// The scene document the backend keeps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub id: String,
    pub name: String,
    pub things: Vec<Thing>,
}

/// A Lua script of the project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Script {
    pub id: String,
    pub name: String,
    pub source: String,
}

impl Row for Scene {
    fn id(&self) -> &str {
        &self.id
    }
}

impl Row for Script {
    fn id(&self) -> &str {
        &self.id
    }
}

/// The person's settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Prefs {
    pub grid: bool,
    pub snap_move: f64,
    pub snap_rotate: f64,
    pub snap_scale: f64,
    /// How fast time runs while the scene plays.
    pub time_scale: f64,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            grid: true,
            snap_move: 0.5,
            snap_rotate: 15.0,
            snap_scale: 0.1,
            time_scale: 1.0,
        }
    }
}

/// A prefab: its name, the tint a new one has, and the shapes it is drawn as.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prefab {
    pub id: PrefabId,
    pub name: &'static str,
    pub color: &'static str,
}

fn shape(kind: ShapeKind, position: [f32; 3], scale: [f32; 3], color: &str) -> SceneShape {
    SceneShape::new(kind)
        .position(position)
        .scale(scale)
        .color(color.to_owned())
}

/// A low pyramid of rock, given as triangles.
static ROCK: LazyLock<SceneMesh> = LazyLock::new(|| {
    SceneMesh::new(
        [
            [-1.0, 0.0, -0.8],
            [1.0, 0.0, -0.9],
            [1.1, 0.0, 0.8],
            [-0.9, 0.0, 1.0],
            [0.1, 0.9, 0.0],
        ]
        .concat(),
        vec![0, 1, 2, 0, 2, 3, 0, 4, 1, 1, 4, 2, 2, 4, 3, 3, 4, 0],
    )
});

impl Prefab {
    /// The shapes it is drawn as, its body in `color`.
    pub fn shapes(&self, color: &str) -> Vec<SceneShape> {
        use ShapeKind::{Box, Cone, Cylinder, Sphere, Torus};
        match self.id {
            PrefabId::Lighthouse => vec![
                shape(Sphere, [0.0, -0.1, 0.0], [4.6, 1.2, 4.0], "#708090"),
                shape(Cylinder, [0.0, 2.4, 0.0], [1.3, 4.2, 1.3], "#fffff0"),
                shape(Cylinder, [0.0, 1.4, 0.0], [1.5, 0.7, 1.5], color),
                shape(Cylinder, [0.0, 3.2, 0.0], [1.4, 0.6, 1.4], color),
                shape(Cylinder, [0.0, 4.55, 0.0], [1.56, 0.15, 1.56], "#2f4f4f"),
                shape(Cylinder, [0.0, 5.0, 0.0], [0.9, 0.7, 0.9], "#ffd700"),
                shape(Box, [0.0, 5.0, 0.0], [6.0, 0.12, 0.12], "#ffd700"),
                shape(Cone, [0.0, 5.7, 0.0], [1.24, 0.7, 1.24], "#2f4f4f"),
            ],
            PrefabId::Pier => {
                let mut shapes = vec![shape(Box, [0.0, 0.8, 0.0], [1.6, 0.25, 9.0], color)];
                for z in [-4.0, -2.0, 0.0, 2.0, 4.0] {
                    for x in [-0.65, 0.65] {
                        shapes.push(shape(Cylinder, [x, 0.2, z], [0.18, 1.2, 0.18], "#8b4513"));
                    }
                }
                for z in [-3.0, 0.0, 3.0] {
                    shapes.push(shape(Cylinder, [0.6, 1.1, z], [0.26, 0.35, 0.26], "#2f4f4f"));
                }
                shapes
            }
            PrefabId::Buoy => vec![
                shape(Cylinder, [0.0, 0.15, 0.0], [1.0, 0.3, 1.0], "#f5f5f5"),
                shape(Cone, [0.0, 0.8, 0.0], [0.64, 1.0, 0.64], color),
                shape(Torus, [0.0, 0.3, 0.0], [1.3, 1.3, 1.3], "#2f4f4f").rotation([90.0, 0.0, 0.0]),
            ],
            PrefabId::Trawler => vec![
                shape(Box, [0.0, 0.35, 0.0], [4.2, 0.9, 1.6], color),
                shape(Box, [0.0, 0.85, 0.0], [4.3, 0.15, 1.7], "#f5f5f5"),
                shape(Box, [0.5, 1.35, 0.0], [1.3, 0.9, 1.2], "#d3d3d3"),
                shape(Cylinder, [-1.2, 2.0, 0.0], [0.1, 2.4, 0.1], "#2f4f4f"),
            ],
            PrefabId::Skiff => vec![
                shape(Box, [0.0, 0.25, 0.0], [2.2, 0.5, 0.9], color),
                shape(Cone, [1.3, 0.25, 0.0], [0.9, 0.5, 0.9], color).rotation([0.0, 0.0, -90.0]),
                shape(Box, [-0.3, 0.55, 0.0], [0.25, 0.1, 0.85], "#deb887"),
            ],
            PrefabId::Rock => vec![
                SceneShape::mesh(ROCK.clone())
                    .scale([1.4, 1.0, 1.2])
                    .color(color.to_owned()),
            ],
        }
    }
}

fn v32(vector: Vector3) -> [f32; 3] {
    vector.map(|value| value as f32)
}

/// The objects as the canvas draws them: the visible ones, each a group of its prefab's shapes.
pub fn scene_objects(things: &[Thing]) -> Vec<SceneObject> {
    things
        .iter()
        .filter(|thing| thing.visible)
        .map(|thing| {
            let shapes = thing.prefab.prefab().shapes(&thing.color);
            SceneObject::new(thing.id.clone(), thing.name.clone(), SceneShape::group(shapes))
                .with_transform(transform_of(thing))
        })
        .collect()
}

/// Where an object stands, as the canvas reads it.
pub fn transform_of(thing: &Thing) -> SceneTransform {
    SceneTransform {
        position: v32(thing.position),
        rotation: v32(thing.rotation),
        scale: v32(thing.scale),
    }
}

/// A name not taken yet in the scene: the name itself, or with the next free number after it.
pub fn free_name(name: &str, things: &[Thing]) -> String {
    let taken = |candidate: &str| things.iter().any(|thing| thing.name == candidate);
    if !taken(name) {
        return name.to_owned();
    }
    (2..)
        .map(|n| format!("{name} {n}"))
        .find(|candidate| !taken(candidate))
        .expect("a free name")
}

/// What makes new ids, as the web's `newId`: the prefix, the clock in base 36 and a count over the
/// visit.
#[derive(Clone, Debug)]
pub struct Ids {
    /// The clock, in milliseconds since 1970.
    pub now: i64,
    made: u64,
}

impl Ids {
    pub fn new(now: i64) -> Self {
        Self { now, made: 0 }
    }

    /// A new object's id.
    pub fn next(&mut self, prefix: &str) -> String {
        self.made += 1;
        format!("{prefix}-{}-{}", base36(self.now), self.made)
    }
}

/// A new object made from a prefab, standing at `at`.
pub fn thing_of(prefab: PrefabId, things: &[Thing], at: Vector3, ids: &mut Ids) -> Thing {
    let one = prefab.prefab();
    Thing {
        id: ids.next(prefab.id()),
        name: free_name(one.name, things),
        prefab,
        position: at,
        rotation: [0.0; 3],
        scale: [1.0; 3],
        color: one.color.to_owned(),
        visible: true,
        script: None,
    }
}

/// Rounds a number for show and for keeping, to three places.
pub fn round(value: f64) -> f64 {
    js_round(value * 1000.0) / 1000.0
}

pub fn round_vector(vector: Vector3) -> Vector3 {
    [round(vector[0]), round(vector[1]), round(vector[2])]
}

/// The name without a trailing ` <digits>`, as `name.replace(/ \d+$/, '')`.
fn stem(name: &str) -> &str {
    let digits = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 {
        return name;
    }
    let before = &name[..name.len() - digits];
    before.strip_suffix(' ').unwrap_or(name)
}

/// A copy of an object a step to the side, named with the next free number after its name.
pub fn copy_of(thing: &Thing, things: &[Thing], ids: &mut Ids) -> Thing {
    let stem = stem(&thing.name);
    let taken = |candidate: &str| things.iter().any(|one| one.name == candidate);
    let mut n = 2;
    while taken(&format!("{stem} {n}")) {
        n += 1;
    }
    Thing {
        id: ids.next(thing.prefab.id()),
        name: format!("{stem} {n}"),
        position: round_vector([thing.position[0] + 1.5, thing.position[1], thing.position[2] + 1.5]),
        ..thing.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stem_drops_only_a_spaced_number() {
        assert_eq!(stem("Buoy red 2"), "Buoy red");
        assert_eq!(stem("Buoy"), "Buoy");
        assert_eq!(stem("Buoy2"), "Buoy2");
        assert_eq!(stem("12"), "12");
        assert_eq!(stem(" 12"), "");
    }
}
