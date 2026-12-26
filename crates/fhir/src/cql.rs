//! CQL, as in `cql.ts` of sokkel-ui-fhir:
//!
//! - A text in single quotes is a string.
//! - A text in double quotes or backticks is a name.
//! - A name before `(` is a function.
//! - A name after `.` is a member, also when it has the spelling of a keyword.
//! - `@2026-01-01` is a date.

use sokkel_gpui::CodeToken;
use sokkel_gpui::plugins::PluginLanguage;

use crate::program::{Syntax, code_tokens, digits, quoted};

/// The name of the language for `CodeLanguage::Plugin`.
pub const CQL: &str = "cql";

/// The media types of `cql`.
pub const CQL_MEDIA_TYPES: [&str; 3] = ["text/cql", "text/cql-expression", "application/cql"];

/// The words CQL's grammar spells, lower case as the language is.
const KEYWORDS: [&str; 118] = [
    "after",
    "aggregate",
    "all",
    "and",
    "as",
    "asc",
    "ascending",
    "before",
    "between",
    "by",
    "called",
    "case",
    "cast",
    "code",
    "codesystem",
    "codesystems",
    "collapse",
    "concept",
    "contains",
    "context",
    "convert",
    "date",
    "day",
    "days",
    "default",
    "define",
    "desc",
    "descending",
    "difference",
    "display",
    "distinct",
    "div",
    "duration",
    "during",
    "else",
    "end",
    "ends",
    "except",
    "exists",
    "expand",
    "external",
    "false",
    "flatten",
    "fluent",
    "from",
    "function",
    "hour",
    "hours",
    "if",
    "implies",
    "in",
    "include",
    "included",
    "includes",
    "intersect",
    "is",
    "less",
    "let",
    "library",
    "maximum",
    "meets",
    "millisecond",
    "milliseconds",
    "minimum",
    "minute",
    "minutes",
    "mod",
    "month",
    "months",
    "more",
    "not",
    "null",
    "occurs",
    "of",
    "on",
    "or",
    "overlaps",
    "parameter",
    "per",
    "point",
    "predecessor",
    "private",
    "properly",
    "public",
    "return",
    "returns",
    "same",
    "second",
    "seconds",
    "singleton",
    "sort",
    "start",
    "starting",
    "starts",
    "successor",
    "such",
    "than",
    "that",
    "then",
    "time",
    "timezoneoffset",
    "to",
    "true",
    "union",
    "using",
    "valueset",
    "version",
    "week",
    "weeks",
    "when",
    "where",
    "width",
    "with",
    "within",
    "without",
    "xor",
    "year",
    "years",
];

/// `!=`, `!~`, `<=`, `>=`, then one of `=~<>+-*/&|^`.
fn operator(s: &str) -> usize {
    if ["!=", "!~", "<=", ">="].iter().any(|one| s.starts_with(one)) {
        return 2;
    }
    usize::from(s.starts_with(['=', '~', '<', '>', '+', '-', '*', '/', '&', '|', '^']))
}

fn punctuation(s: &str) -> usize {
    usize::from(s.starts_with([',', ':']))
}

/// `12`, `4.5` or the long integer `100L`.
fn number(s: &str) -> usize {
    let whole = digits(s);
    if whole == 0 {
        return 0;
    }
    let rest = &s[whole..];
    if let Some(fraction) = rest.strip_prefix('.').map(digits)
        && fraction > 0
    {
        return whole + 1 + fraction;
    }
    whole + usize::from(rest.starts_with('L'))
}

/// A double-quoted or backticked name.
fn quoted_name(s: &str) -> usize {
    quoted(s, '"').or_else(|| quoted(s, '`')).unwrap_or(0)
}

/// The spelling of CQL.
pub fn syntax() -> Syntax {
    Syntax {
        keywords: &KEYWORDS,
        operator,
        punctuation,
        number,
        quoted_name,
        binding: None,
    }
}

/// The tokens of a document, as the code editor colors them.
pub fn cql_tokens(text: &str) -> Vec<CodeToken> {
    code_tokens(text, &syntax())
}

/// CQL as the language of a plugin: `CodeLanguage::Plugin("cql")`, with the media types `text/cql`,
/// `text/cql-expression` and `application/cql`.
pub fn cql_language() -> PluginLanguage {
    PluginLanguage::new(CQL, cql_tokens).media_types(&CQL_MEDIA_TYPES)
}
