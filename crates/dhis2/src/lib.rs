//! sokkel-gpui's DHIS2 add-on, the counterpart of `@winterop-com/sokkel-ui-dhis2`: DHIS2's two
//! expression languages for the core's code editor, and the health checks of a server as data. It
//! never calls a server: the names a server's version knows come from the app, and the app makes
//! the checks' requests.
//!
//! `dhis2-expression` is the language of indicators, validation rules and predictors;
//! `dhis2-rule` that of program rules and program indicators (`expression`, `rule`), both read
//! by one grammar (`tokens`). `names` lists the functions and program variables the latest server
//! knows. An app installs them with `register_plugins(cx, [dhis2_plugin(&names)])` and draws a
//! `CodeEditor` with `CodeLanguage::Plugin(DHIS2_EXPRESSION)` or `CodeLanguage::Plugin(DHIS2_RULE)`;
//! installed again with another version's names, every open editor takes them.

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
