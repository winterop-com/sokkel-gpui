//! The expression language of indicators, validation rules and predictors, as in `expression.ts` of sokkel-ui-dhis2.
//! It has these items:
//!
//! - data items in braces (`#{dataElement.categoryOptionCombo.attributeOptionCombo}` with `*` wildcards, `I{}`,
//!   `R{dataSet.REPORTING_RATE}`, `D{}`, `A{}`, `C{}`, `N{}`, `OUG{}`)
//! - `[days]`
//! - functions (`if`, `isNull`, `orgUnit.group`, `sum`, `.periodOffset(-1)`)
//! - operators, numbers, strings, booleans and block comments
//!
//! It knows the given functions that are not program functions (`d2:`). The default is the functions of the latest
//! server. It reads any other name as a plain name.

use sokkel_gpui::CodeToken;
use sokkel_gpui::plugins::PluginLanguage;

use crate::names::Dhis2Names;
use crate::tokens::{Known, code_tokens};

/// The name of the language for `CodeLanguage::Plugin`.
pub const DHIS2_EXPRESSION: &str = "dhis2-expression";

/// The media types of `dhis2-expression`.
pub const EXPRESSION_MEDIA_TYPES: [&str; 2] = ["text/x-dhis2-expression", "application/x-dhis2-expression"];

fn known(names: &Dhis2Names) -> Known {
    Known::new(
        names.functions.iter().filter(|name| !name.starts_with("d2:")),
        std::iter::empty::<&str>(),
    )
}

/// The tokens of a document in the expression language, with those names known.
pub fn dhis2_expression_tokens(text: &str, names: &Dhis2Names) -> Vec<CodeToken> {
    code_tokens(text, &known(names))
}

/// The expression language as the language of a plugin: `CodeLanguage::Plugin("dhis2-expression")`,
/// with the media type `text/x-dhis2-expression`.
pub fn dhis2_expression_language(names: &Dhis2Names) -> PluginLanguage {
    let known = known(names);
    PluginLanguage::new(DHIS2_EXPRESSION, move |text| code_tokens(text, &known)).media_types(&EXPRESSION_MEDIA_TYPES)
}
