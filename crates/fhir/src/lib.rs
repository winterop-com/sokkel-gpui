//! The FHIR add-on of sokkel-gpui, which corresponds to `@winterop-com/sokkel-ui-fhir`. It has the
//! two languages of the health-data standards, FHIRPath and CQL, for the core's code editor. It is
//! only UI.
//!
//! One grammar reads both, one line at a time (`program`). Each language has its own keywords,
//! operators, numbers and quoted names (`fhirpath`, `cql`). An app installs them with
//! `register_plugins(cx, [fhir()])`. It then draws a `CodeEditor` with
//! `CodeLanguage::Plugin(FHIRPATH)` or `CodeLanguage::Plugin(CQL)`.

pub mod cql;
pub mod fhirpath;
pub mod plugin;
pub mod program;

#[cfg(test)]
mod tests;

pub use cql::{CQL, CQL_MEDIA_TYPES, cql_language, cql_tokens};
pub use fhirpath::{FHIRPATH, FHIRPATH_MEDIA_TYPES, fhirpath_language, fhirpath_tokens};
pub use plugin::fhir;
