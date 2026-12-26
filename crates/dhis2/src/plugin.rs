//! The expression languages of DHIS2 as a plugin, as in `plugin.ts` of sokkel-ui-dhis2.

use sokkel_gpui::plugins::SokkelPlugin;

use crate::expression::dhis2_expression_language;
use crate::names::Dhis2Names;
use crate::rule::dhis2_rule_language;

/// The expression languages of DHIS2 as a plugin that knows the given functions and program
/// variables.
///
/// - A `CodeEditor` accepts `CodeLanguage::Plugin("dhis2-expression")` (indicators, validation
///   rules, predictors) and `CodeLanguage::Plugin("dhis2-rule")` (program rules, program
///   indicators).
/// - `CodeLanguage::for_media_type` reads `text/x-dhis2-expression` and `text/x-dhis2-rule` as
///   these languages.
///
/// An app gives the names that its server knows, from its own data layer.
pub fn dhis2_plugin(names: &Dhis2Names) -> SokkelPlugin {
    SokkelPlugin {
        name: "dhis2",
        languages: vec![dhis2_expression_language(names), dhis2_rule_language(names)],
    }
}

/// The expression languages of DHIS2 as a plugin that knows the functions and variables of the
/// latest server.
pub fn dhis2() -> SokkelPlugin {
    dhis2_plugin(&Dhis2Names::default())
}
