//! Dataviz, ported one to one from sokkel-ui's `examples/dataviz/web`: Tidevann's Visualizer, with
//! datasets imported and edited, charts built from their columns with a live preview, boards of
//! them filtered together and presented, and charts shared as links that carry their data.

mod app;
mod chart_view;
mod dialogs;
mod files;
mod import;
mod js;
pub mod model;
mod pages;
pub mod parse;
mod pick;
pub mod seed;
mod settings;
pub mod shape;
pub mod share;
mod views;

pub use app::{Kept, Visualizer};
