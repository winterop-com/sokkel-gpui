//! Tidevann's jobs console, ported one to one from sokkel-ui's `examples/runs/web`: every page on a
//! simulated backend, drawn with sokkel-gpui's public parts alone.

mod actions;
pub mod backend;
mod console;
pub mod logs;
pub mod model;
mod pages;
mod parts;
pub mod schedule;
pub mod seed;
pub mod timeline;

pub use console::Console;

/// 2026-11-18 09:00 UTC: the moment the app's pictures are taken at, as the web's are.
pub const DEMO_START: i64 = 1_794_992_400_000;
