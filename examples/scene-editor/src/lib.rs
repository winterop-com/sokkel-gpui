//! The scene editor, ported one to one from sokkel-ui's `examples/scene-editor/web`: the harbor's
//! pier scene, its objects moved with handles, listed, inspected, scripted and played.

pub mod app;
pub mod assistant;
pub mod console;
mod documents;
pub mod history;
mod inspector;
mod js;
pub mod lua;
mod lua_language;
pub mod model;
mod palette;
mod panels;
pub mod play;
pub mod seed;
mod settings;
mod shell;

pub use app::SceneEditor;
