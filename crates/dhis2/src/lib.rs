//! The DHIS2 add-on of sokkel-gpui, which corresponds to `@winterop-com/sokkel-ui-dhis2`. It has
//! the two expression languages of DHIS2 for the core's code editor, and the health checks of a
//! server as data. It never calls a server. The app gives the names that the version of a server
//! knows, and sends the requests of the checks.
//!
//! `dhis2-expression` is the language of indicators, validation rules and predictors. `dhis2-rule`
//! is the language of program rules and program indicators (`expression`, `rule`). One grammar
//! reads both (`tokens`). `names` lists the functions and program variables of the latest server.
//!
//! An app installs the languages with `register_plugins(cx, [dhis2_plugin(&names)])`. It then draws
//! a `CodeEditor` with `CodeLanguage::Plugin(DHIS2_EXPRESSION)` or
//! `CodeLanguage::Plugin(DHIS2_RULE)`. If the app installs them again with the names of another
//! version, every open editor uses the new names.

pub mod checks;
pub mod expression;
pub mod names;
pub mod plugin;
pub mod rule;
pub mod tokens;

#[cfg(test)]
mod tests;

pub use checks::{DHIS2_KIND, Dhis2Check, Dhis2Expectation, Dhis2Target, dhis2_checks, dhis2_demo, sample_answer};
pub use expression::{DHIS2_EXPRESSION, EXPRESSION_MEDIA_TYPES, dhis2_expression_language, dhis2_expression_tokens};
pub use names::{DHIS2_FUNCTIONS, DHIS2_VARIABLES, Dhis2Names, dhis2_functions};
pub use plugin::{dhis2, dhis2_plugin};
pub use rule::{DHIS2_RULE, RULE_MEDIA_TYPES, dhis2_rule_language, dhis2_rule_tokens};
