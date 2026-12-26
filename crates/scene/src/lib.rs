//! A 3D viewport of an app's objects ([`SceneCanvas`]), and the parts on top of it. These are the
//! bars ([`ViewportOverlay`]) with the tools ([`TransformTools`], [`TransformSpace`]) and the axes
//! ([`AxisGizmo`]).

mod canvas;
mod context;
mod geometry;
mod gizmo;
mod gpu;
mod handles;
mod overlay;
mod scene;
mod tools;
mod view;
mod world;

pub use canvas::{SceneCanvas, SceneHandle, SceneStatus, Transformed};
pub use context::{OverlayContext, SceneContext};
pub use gizmo::AxisGizmo;
pub use handles::{SceneSnap, TransformSpaceValue};
pub use overlay::{ViewportOverlay, ViewportPlacement};
pub use scene::{SceneMesh, SceneObject, SceneShape, SceneTransform, ShapeKind};
pub use tools::{SceneTool, TransformSpace, TransformTools};
pub use view::{Orientation, SceneCamera, SceneView};
