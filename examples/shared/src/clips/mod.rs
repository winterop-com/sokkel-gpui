//! The made-up clips of the video apps: a scene of Tidevann's world painted at any second, and the
//! sound under it, both the same every time for the same spec. Nothing is a file and nothing is
//! fetched.

pub mod canvas;
mod scenes;
mod sound;

pub use scenes::{SceneKind, SceneSpec, Seeded, frame, paint};
pub use sound::{SOUND_RATE, synthesize};
