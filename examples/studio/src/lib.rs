//! Studio, ported one to one from sokkel-ui's `examples/studio/web`: a workspace of pipelines,
//! schemas and queries, each edited beside what it makes, and the runs of its pipelines.

pub mod app;
pub mod backend;
pub mod desk;
mod dialogs;
pub mod js;
pub mod model;
mod pages;
mod palette;
pub mod pipeline;
pub mod pipeline_edit;
pub mod seed;
mod settings;
mod shell;
mod simulate;
pub mod sql;
pub mod tables;
pub mod yaml;

pub use app::Studio;
