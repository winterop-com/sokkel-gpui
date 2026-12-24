//! What the scene stories show: a harbor of plain shapes, and one of each kind of shape.

use sokkel_gpui_scene::{SceneCamera, SceneMesh, SceneObject, SceneShape, ShapeKind};

fn shape(kind: ShapeKind, position: [f32; 3], scale: [f32; 3], color: &str) -> SceneShape {
    SceneShape::new(kind).position(position).scale(scale).color(color)
}

fn buoy(color: &str) -> Vec<SceneShape> {
    vec![
        shape(ShapeKind::Cylinder, [0.0, 0.15, 0.0], [1.0, 0.3, 1.0], "whitesmoke"),
        shape(ShapeKind::Cone, [0.0, 0.8, 0.0], [0.64, 1.0, 0.64], color),
    ]
}

/// The harbor: a lighthouse on its rock, a pier, two buoys and a
/// trawler, each a group of primitives in plain CSS colors.
pub(super) fn harbor() -> Vec<SceneObject> {
    let posts = [-4.0, -2.0, 0.0, 2.0, 4.0]
        .into_iter()
        .flat_map(|z| [-0.65, 0.65].map(|x| shape(ShapeKind::Cylinder, [x, 0.2, z], [0.18, 1.2, 0.18], "saddlebrown")));
    let bollards =
        [-3.0, 0.0, 3.0].map(|z| shape(ShapeKind::Cylinder, [0.6, 1.1, z], [0.26, 0.35, 0.26], "darkslategray"));
    let pier = std::iter::once(shape(ShapeKind::Box, [0.0, 0.8, 0.0], [1.6, 0.25, 9.0], "peru"))
        .chain(posts)
        .chain(bollards);
    vec![
        SceneObject::new(
            "lighthouse",
            "Lighthouse",
            SceneShape::group([
                shape(ShapeKind::Sphere, [0.0, -0.1, 0.0], [4.6, 1.2, 4.0], "slategray"),
                shape(ShapeKind::Cylinder, [0.0, 2.4, 0.0], [1.3, 4.2, 1.3], "ivory"),
                shape(ShapeKind::Cylinder, [0.0, 1.4, 0.0], [1.5, 0.7, 1.5], "firebrick"),
                shape(ShapeKind::Cylinder, [0.0, 3.2, 0.0], [1.4, 0.6, 1.4], "firebrick"),
                shape(
                    ShapeKind::Cylinder,
                    [0.0, 4.55, 0.0],
                    [1.56, 0.15, 1.56],
                    "darkslategray",
                ),
                shape(ShapeKind::Cylinder, [0.0, 5.0, 0.0], [0.9, 0.7, 0.9], "gold"),
                shape(ShapeKind::Cone, [0.0, 5.7, 0.0], [1.24, 0.7, 1.24], "darkslategray"),
            ])
            .position([5.0, 0.0, -3.0]),
        ),
        SceneObject::new(
            "pier",
            "Pier",
            SceneShape::group(pier)
                .position([-4.0, 0.0, 1.0])
                .rotation([0.0, 28.6, 0.0]),
        ),
        SceneObject::new(
            "buoy-red",
            "Buoy red",
            SceneShape::group(buoy("firebrick")).position([1.0, 0.0, 4.0]),
        ),
        SceneObject::new(
            "buoy-green",
            "Buoy green",
            SceneShape::group(buoy("seagreen")).position([8.0, 0.0, 2.0]),
        ),
        SceneObject::new(
            "trawler",
            "Trawler",
            SceneShape::group([
                shape(ShapeKind::Box, [0.0, 0.35, 0.0], [4.2, 0.9, 1.6], "steelblue"),
                shape(ShapeKind::Box, [0.0, 0.85, 0.0], [4.3, 0.15, 1.7], "whitesmoke"),
                shape(ShapeKind::Box, [0.5, 1.35, 0.0], [1.3, 0.9, 1.2], "lightgray"),
                shape(ShapeKind::Cylinder, [-1.2, 2.0, 0.0], [0.1, 2.4, 0.1], "darkslategray"),
            ])
            .position([-1.0, 0.0, -5.0])
            .rotation([0.0, -17.2, 0.0]),
        ),
    ]
}

/// The camera every harbor story starts from, so each renders the same.
pub(super) fn harbor_camera() -> SceneCamera {
    SceneCamera::new([15.0, 11.0, 17.0], [1.5, 1.0, 0.0])
}

/// The lighthouse's beam: a long thin box through the lantern, which a playing scene turns.
pub(super) fn beam(turn: f32) -> SceneObject {
    SceneObject::new(
        "beam",
        "Beam",
        shape(ShapeKind::Box, [5.0, 5.0, -3.0], [9.0, 0.12, 0.12], "gold").rotation([0.0, turn, 0.0]),
    )
}

/// One of every kind of shape in a row along X, at unit size.
pub(super) fn shapes() -> Vec<SceneObject> {
    let pyramid = SceneShape::mesh(SceneMesh::new(
        vec![
            -0.5, 0.0, -0.5, 0.5, 0.0, -0.5, 0.5, 0.0, 0.5, -0.5, 0.0, 0.5, 0.0, 1.0, 0.0,
        ],
        vec![0, 1, 2, 0, 2, 3, 0, 4, 1, 1, 4, 2, 2, 4, 3, 3, 4, 0],
    ));
    vec![
        SceneObject::new(
            "box",
            "Box",
            shape(ShapeKind::Box, [-7.0, 0.5, 0.0], [1.0; 3], "steelblue"),
        ),
        SceneObject::new(
            "sphere",
            "Sphere",
            shape(ShapeKind::Sphere, [-5.0, 0.5, 0.0], [1.0; 3], "seagreen"),
        ),
        SceneObject::new(
            "cylinder",
            "Cylinder",
            shape(ShapeKind::Cylinder, [-3.0, 0.5, 0.0], [1.0; 3], "ivory"),
        ),
        SceneObject::new(
            "cone",
            "Cone",
            shape(ShapeKind::Cone, [-1.0, 0.5, 0.0], [1.0; 3], "firebrick"),
        ),
        SceneObject::new(
            "plane",
            "Plane",
            shape(ShapeKind::Plane, [1.0, 0.01, 0.0], [1.4, 1.0, 1.4], "peru"),
        ),
        SceneObject::new(
            "torus",
            "Torus",
            shape(ShapeKind::Torus, [3.0, 0.15, 0.0], [1.4, 1.4, 1.4], "darkorange").rotation([90.0, 0.0, 0.0]),
        ),
        SceneObject::new("pyramid", "Pyramid", pyramid.position([5.0, 0.0, 0.0]).color("gold")),
        SceneObject::new(
            "buoy",
            "Buoy",
            SceneShape::group(buoy("seagreen")).position([7.0, 0.0, 0.0]),
        ),
    ]
}
