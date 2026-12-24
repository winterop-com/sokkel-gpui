//! Casework, ported one to one from sokkel-ui's `examples/casework`: an analyst's workbench for
//! public information. A case is one question, worked from its sources to a findings report.

mod app;
mod collect;
mod desk;
mod dialogs;
mod format;
mod imagery;
mod model;
mod pages;
mod report;
mod search;
mod seed;
mod settings;
mod shell;
mod sim;
mod tracks;

pub use app::Casework;
