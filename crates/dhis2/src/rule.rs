//! The expression language of program rules and program indicators, as in `rule.ts` of
//! sokkel-ui-dhis2. It has these items:
//!
//! - program rule variables `#{name}` and `A{name}`, whose names can contain spaces, dashes and
//!   dots
//! - program data `#{stage.dataElement}`
//! - program variables `V{event_date}`, and `PS_EVENTDATE:`
//! - program functions (`d2:hasValue`, `d2:daysBetween`), and the functions of every expression
//! - operators, numbers, strings, booleans and block comments
//!
//! It knows the given functions and variables. The default is those of the latest server. It reads
//! any other name as a plain name.

use sokkel_gpui::CodeToken;
use sokkel_gpui::plugins::PluginLanguage;

use crate::names::Dhis2Names;
use crate::tokens::{Known, code_tokens};

/// The name of the language for `CodeLanguage::Plugin`.
pub const DHIS2_RULE: &str = "dhis2-rule";

/// The media types of `dhis2-rule`.
pub const RULE_MEDIA_TYPES: [&str; 2] = ["text/x-dhis2-rule", "application/x-dhis2-rule"];

fn known(names: &Dhis2Names) -> Known {
    Known::new(&names.functions, &names.variables)
}

/// The tokens of a document in the program rule language, with those names known.
pub fn dhis2_rule_tokens(text: &str, names: &Dhis2Names) -> Vec<CodeToken> {
    code_tokens(text, &known(names))
}

/// The program language as the language of a plugin: `CodeLanguage::Plugin("dhis2-rule")`, with the
/// media type `text/x-dhis2-rule`.
pub fn dhis2_rule_language(names: &Dhis2Names) -> PluginLanguage {
    let known = known(names);
    PluginLanguage::new(DHIS2_RULE, move |text| code_tokens(text, &known)).media_types(&RULE_MEDIA_TYPES)
}
