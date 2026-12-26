//! The languages of the health-data standards as a plugin, as in `plugin.ts` of sokkel-ui-fhir.

use sokkel_gpui::plugins::SokkelPlugin;

use crate::cql::cql_language;
use crate::fhirpath::fhirpath_language;

/// FHIRPath and CQL as a plugin. Install it with `register_plugins(cx, [fhir()])`.
///
/// - A `CodeEditor` then accepts `CodeLanguage::Plugin("fhirpath")` and
///   `CodeLanguage::Plugin("cql")`.
/// - `CodeLanguage::for_media_type` reads `text/fhirpath`, `application/fhirpath`, `text/cql`,
///   `text/cql-expression` and `application/cql` as these languages.
pub fn fhir() -> SokkelPlugin {
    SokkelPlugin {
        name: "fhir",
        languages: vec![fhirpath_language(), cql_language()],
    }
}
