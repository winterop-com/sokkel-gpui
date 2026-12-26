//! The scene from an app. It has objects of shapes, and each shape is a primitive, a mesh or a
//! group. It follows `SceneObject`, `SceneShape` and `SceneTransform` of sokkel-ui.

use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::sync::{Arc, OnceLock};

use glam::{EulerRot, Mat4, Quat, Vec3};
use gpui::{Rgba, SharedString, rgb};
use sokkel_gpui::Tokens;

/// The kind of a shape: a primitive with unit size, a mesh from the app, or a group of shapes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ShapeKind {
    /// A box of 1 on each side.
    #[default]
    Box,
    /// A sphere with a radius of half a unit.
    Sphere,
    /// A cylinder with a radius of half a unit and a height of one.
    Cylinder,
    /// A cone with a radius of half a unit and a height of one, with its point up.
    Cone,
    /// A flat plane of 1 by 1. It is visible from above.
    Plane,
    /// A torus with a radius of 0.35 and a tube of 0.15, in the XY plane.
    Torus,
    /// The triangles in the `mesh` of the shape.
    Mesh,
    /// The shapes in the `children` of the shape.
    Group,
}

impl ShapeKind {
    /// The name of the kind, as on the web (`box`, `sphere`, ...).
    pub fn name(self) -> &'static str {
        match self {
            Self::Box => "box",
            Self::Sphere => "sphere",
            Self::Cylinder => "cylinder",
            Self::Cone => "cone",
            Self::Plane => "plane",
            Self::Torus => "torus",
            Self::Mesh => "mesh",
            Self::Group => "group",
        }
    }
}

/// The triangles of a mesh. A clone is the same mesh. If an app makes a mesh one time and uses
/// clones, the canvas reads it only one time.
#[derive(Clone, Debug)]
pub struct SceneMesh(Arc<MeshData>);

#[derive(Debug)]
struct MeshData {
    positions: Vec<f32>,
    indices: Option<Vec<u32>>,
    key: OnceLock<u64>,
}

impl SceneMesh {
    /// A mesh from its corners, with three numbers for each. `indices` has the corners of each
    /// triangle. Without it, each three corners in sequence are a triangle.
    pub fn new(positions: impl Into<Vec<f32>>, indices: impl Into<Option<Vec<u32>>>) -> Self {
        Self(Arc::new(MeshData {
            positions: positions.into(),
            indices: indices.into(),
            key: OnceLock::new(),
        }))
    }

    pub fn positions(&self) -> &[f32] {
        &self.0.positions
    }

    pub fn indices(&self) -> Option<&[u32]> {
        self.0.indices.as_deref()
    }

    /// The hash of its numbers, so two of the same corners are drawn from one.
    pub(crate) fn key(&self) -> u64 {
        *self.0.key.get_or_init(|| {
            let mut hasher = DefaultHasher::new();
            bytemuck::cast_slice::<f32, u8>(self.positions()).hash(&mut hasher);
            self.indices().hash(&mut hasher);
            hasher.finish()
        })
    }
}

impl PartialEq for SceneMesh {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || (self.positions() == other.positions() && self.indices() == other.indices())
    }
}

/// One shape: its kind, its position in its parent, and its color.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneShape {
    pub kind: ShapeKind,
    /// The position. The default is the origin.
    pub position: [f32; 3],
    /// The rotation about X, Y and Z, in that order, in degrees.
    pub rotation: [f32; 3],
    /// The size along each axis. The default is 1.
    pub scale: [f32; 3],
    /// A CSS color: a name (`firebrick`), a hex (`#b22222`), or a token as on the web
    /// (`var(--primary)`). The default is the muted foreground.
    pub color: Option<SharedString>,
    /// The triangles of a `Mesh`.
    pub mesh: Option<SceneMesh>,
    /// The shapes of a `Group`. Their positions are relative to the group.
    pub children: Vec<SceneShape>,
}

impl Default for SceneShape {
    fn default() -> Self {
        Self {
            kind: ShapeKind::Box,
            position: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0; 3],
            color: None,
            mesh: None,
            children: Vec::new(),
        }
    }
}

impl SceneShape {
    pub fn new(kind: ShapeKind) -> Self {
        Self {
            kind,
            ..Default::default()
        }
    }

    /// A group of `children`.
    pub fn group(children: impl IntoIterator<Item = SceneShape>) -> Self {
        Self {
            kind: ShapeKind::Group,
            children: children.into_iter().collect(),
            ..Default::default()
        }
    }

    pub fn mesh(mesh: SceneMesh) -> Self {
        Self {
            kind: ShapeKind::Mesh,
            mesh: Some(mesh),
            ..Default::default()
        }
    }

    pub fn position(mut self, position: [f32; 3]) -> Self {
        self.position = position;
        self
    }

    pub fn rotation(mut self, degrees: [f32; 3]) -> Self {
        self.rotation = degrees;
        self
    }

    pub fn scale(mut self, scale: [f32; 3]) -> Self {
        self.scale = scale;
        self
    }

    pub fn color(mut self, css: impl Into<SharedString>) -> Self {
        self.color = Some(css.into());
        self
    }

    /// The transform of the shape.
    pub fn transform(&self) -> SceneTransform {
        SceneTransform {
            position: self.position,
            rotation: self.rotation,
            scale: self.scale,
        }
    }

    /// Its matrix in its parent: scaled, then turned about X, Y and Z in that order, then moved,
    /// as three.js composes an object's matrix.
    pub(crate) fn matrix(&self) -> Mat4 {
        self.transform().matrix()
    }
}

/// One object in the scene of the app: a shape with an id and a name. Selection and the handles use
/// the id.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneObject {
    pub id: SharedString,
    pub name: SharedString,
    pub shape: SceneShape,
}

impl SceneObject {
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>, shape: SceneShape) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            shape,
        }
    }

    /// The object with the given `transform`.
    pub fn with_transform(mut self, transform: SceneTransform) -> Self {
        self.set_transform(transform);
        self
    }

    pub fn set_transform(&mut self, transform: SceneTransform) {
        self.shape.position = transform.position;
        self.shape.rotation = transform.rotation;
        self.shape.scale = transform.scale;
    }

    pub fn transform(&self) -> SceneTransform {
        self.shape.transform()
    }
}

/// The position, the rotation (in degrees, about X, Y and Z in that order) and the size of an
/// object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneTransform {
    pub position: [f32; 3],
    pub rotation: [f32; 3],
    pub scale: [f32; 3],
}

impl Default for SceneTransform {
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0; 3],
        }
    }
}

impl SceneTransform {
    /// Whether two transforms are the same, with a tolerance of one thousandth. Thus a drag that
    /// ends at its start is not a change. It is the same as `sameTransform` on the web.
    pub fn same(&self, other: &SceneTransform) -> bool {
        let near = |a: &[f32; 3], b: &[f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.001);
        near(&self.position, &other.position)
            && near(&self.rotation, &other.rotation)
            && near(&self.scale, &other.scale)
    }

    pub(crate) fn quat(&self) -> Quat {
        let [x, y, z] = self.rotation.map(f32::to_radians);
        Quat::from_euler(EulerRot::XYZ, x, y, z)
    }

    pub(crate) fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(Vec3::from(self.scale), self.quat(), Vec3::from(self.position))
    }

    /// The transform of position, turn and scale, rounded to a ten-thousandth as the web reads one
    /// back from three.js.
    pub(crate) fn from_parts(position: Vec3, rotation: Quat, scale: Vec3) -> Self {
        let round = |v: f32| (v * 10_000.0).round() / 10_000.0;
        let (x, y, z) = rotation.to_euler(EulerRot::XYZ);
        Self {
            position: position.to_array().map(round),
            rotation: [x, y, z].map(|r| round(r.to_degrees())),
            scale: scale.to_array().map(round),
        }
    }
}

/// A CSS color as the scene paints it: a token (`var(--primary)`), a hex (`#rgb`, `#rrggbb`) or a
/// name; `fallback` where it is none of them.
pub(crate) fn css_color(t: &Tokens, css: &str, fallback: Rgba) -> Rgba {
    let css = css.trim();
    if let Some(token) = css.strip_prefix("var(--").and_then(|rest| rest.strip_suffix(')')) {
        return t.try_color(token.trim()).map_or(fallback, Rgba::from);
    }
    if css.starts_with('#') {
        return Rgba::try_from(css).unwrap_or(fallback);
    }
    let name = css.to_ascii_lowercase();
    NAMED
        .binary_search_by(|(key, _)| key.cmp(&name.as_str()))
        .map_or(fallback, |at| rgb(NAMED[at].1))
}

/// CSS's named colors (CSS Color Module Level 4), sorted by name.
const NAMED: &[(&str, u32)] = &[
    ("aliceblue", 0xf0f8ff),
    ("antiquewhite", 0xfaebd7),
    ("aqua", 0x00ffff),
    ("aquamarine", 0x7fffd4),
    ("azure", 0xf0ffff),
    ("beige", 0xf5f5dc),
    ("bisque", 0xffe4c4),
    ("black", 0x000000),
    ("blanchedalmond", 0xffebcd),
    ("blue", 0x0000ff),
    ("blueviolet", 0x8a2be2),
    ("brown", 0xa52a2a),
    ("burlywood", 0xdeb887),
    ("cadetblue", 0x5f9ea0),
    ("chartreuse", 0x7fff00),
    ("chocolate", 0xd2691e),
    ("coral", 0xff7f50),
    ("cornflowerblue", 0x6495ed),
    ("cornsilk", 0xfff8dc),
    ("crimson", 0xdc143c),
    ("cyan", 0x00ffff),
    ("darkblue", 0x00008b),
    ("darkcyan", 0x008b8b),
    ("darkgoldenrod", 0xb8860b),
    ("darkgray", 0xa9a9a9),
    ("darkgreen", 0x006400),
    ("darkgrey", 0xa9a9a9),
    ("darkkhaki", 0xbdb76b),
    ("darkmagenta", 0x8b008b),
    ("darkolivegreen", 0x556b2f),
    ("darkorange", 0xff8c00),
    ("darkorchid", 0x9932cc),
    ("darkred", 0x8b0000),
    ("darksalmon", 0xe9967a),
    ("darkseagreen", 0x8fbc8f),
    ("darkslateblue", 0x483d8b),
    ("darkslategray", 0x2f4f4f),
    ("darkslategrey", 0x2f4f4f),
    ("darkturquoise", 0x00ced1),
    ("darkviolet", 0x9400d3),
    ("deeppink", 0xff1493),
    ("deepskyblue", 0x00bfff),
    ("dimgray", 0x696969),
    ("dimgrey", 0x696969),
    ("dodgerblue", 0x1e90ff),
    ("firebrick", 0xb22222),
    ("floralwhite", 0xfffaf0),
    ("forestgreen", 0x228b22),
    ("fuchsia", 0xff00ff),
    ("gainsboro", 0xdcdcdc),
    ("ghostwhite", 0xf8f8ff),
    ("gold", 0xffd700),
    ("goldenrod", 0xdaa520),
    ("gray", 0x808080),
    ("green", 0x008000),
    ("greenyellow", 0xadff2f),
    ("grey", 0x808080),
    ("honeydew", 0xf0fff0),
    ("hotpink", 0xff69b4),
    ("indianred", 0xcd5c5c),
    ("indigo", 0x4b0082),
    ("ivory", 0xfffff0),
    ("khaki", 0xf0e68c),
    ("lavender", 0xe6e6fa),
    ("lavenderblush", 0xfff0f5),
    ("lawngreen", 0x7cfc00),
    ("lemonchiffon", 0xfffacd),
    ("lightblue", 0xadd8e6),
    ("lightcoral", 0xf08080),
    ("lightcyan", 0xe0ffff),
    ("lightgoldenrodyellow", 0xfafad2),
    ("lightgray", 0xd3d3d3),
    ("lightgreen", 0x90ee90),
    ("lightgrey", 0xd3d3d3),
    ("lightpink", 0xffb6c1),
    ("lightsalmon", 0xffa07a),
    ("lightseagreen", 0x20b2aa),
    ("lightskyblue", 0x87cefa),
    ("lightslategray", 0x778899),
    ("lightslategrey", 0x778899),
    ("lightsteelblue", 0xb0c4de),
    ("lightyellow", 0xffffe0),
    ("lime", 0x00ff00),
    ("limegreen", 0x32cd32),
    ("linen", 0xfaf0e6),
    ("magenta", 0xff00ff),
    ("maroon", 0x800000),
    ("mediumaquamarine", 0x66cdaa),
    ("mediumblue", 0x0000cd),
    ("mediumorchid", 0xba55d3),
    ("mediumpurple", 0x9370db),
    ("mediumseagreen", 0x3cb371),
    ("mediumslateblue", 0x7b68ee),
    ("mediumspringgreen", 0x00fa9a),
    ("mediumturquoise", 0x48d1cc),
    ("mediumvioletred", 0xc71585),
    ("midnightblue", 0x191970),
    ("mintcream", 0xf5fffa),
    ("mistyrose", 0xffe4e1),
    ("moccasin", 0xffe4b5),
    ("navajowhite", 0xffdead),
    ("navy", 0x000080),
    ("oldlace", 0xfdf5e6),
    ("olive", 0x808000),
    ("olivedrab", 0x6b8e23),
    ("orange", 0xffa500),
    ("orangered", 0xff4500),
    ("orchid", 0xda70d6),
    ("palegoldenrod", 0xeee8aa),
    ("palegreen", 0x98fb98),
    ("paleturquoise", 0xafeeee),
    ("palevioletred", 0xdb7093),
    ("papayawhip", 0xffefd5),
    ("peachpuff", 0xffdab9),
    ("peru", 0xcd853f),
    ("pink", 0xffc0cb),
    ("plum", 0xdda0dd),
    ("powderblue", 0xb0e0e6),
    ("purple", 0x800080),
    ("rebeccapurple", 0x663399),
    ("red", 0xff0000),
    ("rosybrown", 0xbc8f8f),
    ("royalblue", 0x4169e1),
    ("saddlebrown", 0x8b4513),
    ("salmon", 0xfa8072),
    ("sandybrown", 0xf4a460),
    ("seagreen", 0x2e8b57),
    ("seashell", 0xfff5ee),
    ("sienna", 0xa0522d),
    ("silver", 0xc0c0c0),
    ("skyblue", 0x87ceeb),
    ("slateblue", 0x6a5acd),
    ("slategray", 0x708090),
    ("slategrey", 0x708090),
    ("snow", 0xfffafa),
    ("springgreen", 0x00ff7f),
    ("steelblue", 0x4682b4),
    ("tan", 0xd2b48c),
    ("teal", 0x008080),
    ("thistle", 0xd8bfd8),
    ("tomato", 0xff6347),
    ("turquoise", 0x40e0d0),
    ("violet", 0xee82ee),
    ("wheat", 0xf5deb3),
    ("white", 0xffffff),
    ("whitesmoke", 0xf5f5f5),
    ("yellow", 0xffff00),
    ("yellowgreen", 0x9acd32),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_are_sorted_for_the_search() {
        assert!(NAMED.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert_eq!(NAMED.len(), 148);
    }

    #[test]
    fn euler_xyz_turns_as_three_js_does() {
        // three.js's makeRotationFromEuler for XYZ is Rx * Ry * Rz
        let t = SceneTransform {
            rotation: [30.0, 45.0, 60.0],
            ..Default::default()
        };
        let [x, y, z] = t.rotation.map(f32::to_radians);
        let expected = Mat4::from_rotation_x(x) * Mat4::from_rotation_y(y) * Mat4::from_rotation_z(z);
        assert!(t.matrix().abs_diff_eq(expected, 1e-5));
        // and reading the turn back gives the degrees again
        let back = SceneTransform::from_parts(Vec3::ZERO, t.quat(), Vec3::ONE);
        assert!(back.same(&t), "{back:?}");
    }
}
