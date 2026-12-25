//! Tidevann's DHIS2 metadata workbench: indicators, validation rules and program rules written in
//! DHIS2's expression languages, checked against the server version they run on and run on
//! simulated data.

mod app;
pub mod data;
mod js;
mod pages;
mod settings;
mod shell;
mod ui;

pub use app::{Kept, Workbench};
