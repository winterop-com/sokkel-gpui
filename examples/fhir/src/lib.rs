//! Tidevann's FHIR workbench, ported one to one from sokkel-ui's `examples/fhir/web`: a FHIR
//! server's resources read and edited as JSON, checked against their types and kept in versions,
//! FHIRPath evaluated as it is typed, CQL libraries in versions, and search by parameters.

pub mod app;
pub mod data;
pub mod editing;
pub mod fhirpath;
pub mod js;
pub mod json;
pub mod pages;
mod settings;
mod shell;
pub mod ui;

pub use app::Fhir;
