//! Lua for the script editor, colored as CodeMirror's Lua mode colors it on the web: the keywords,
//! the strings, the numbers and the comments. Its built-in names stand as plain text there too.

use sokkel_gpui::plugins::{PluginLanguage, SokkelPlugin};
use sokkel_gpui::{CodeTag, CodeToken};

/// What `CodeLanguage::Plugin` calls it.
pub const LUA: &str = "lua";

const KEYWORDS: [&str; 22] = [
    "and", "break", "elseif", "false", "nil", "not", "or", "return", "true", "function", "end", "if", "then", "else",
    "do", "while", "repeat", "until", "for", "in", "local", "goto",
];

/// Where a string that opens with `quote` ends: after its close, or at the end of its line.
fn string_end(rest: &str, quote: char) -> usize {
    let mut escaped = false;
    for (at, c) in rest.char_indices().skip(1) {
        match c {
            '\n' => return at,
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            c if c == quote => return at + 1,
            _ => {}
        }
    }
    rest.len()
}

fn tokens(text: &str) -> Vec<CodeToken> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        let run = |part: fn(char) -> bool| rest.find(|c| !part(c)).unwrap_or(rest.len());
        let (length, kind) = if rest.starts_with("--") {
            (rest.find('\n').unwrap_or(rest.len()), Some(CodeTag::Comment))
        } else if c == '"' || c == '\'' {
            (string_end(rest, c), Some(CodeTag::String))
        } else if c.is_ascii_digit() || c == '.' && rest[1..].starts_with(|c: char| c.is_ascii_digit()) {
            (run(|c| c.is_ascii_alphanumeric() || c == '.'), Some(CodeTag::Number))
        } else if c.is_ascii_alphabetic() || c == '_' {
            let length = run(|c| c.is_ascii_alphanumeric() || c == '_');
            let keyword = KEYWORDS.contains(&&rest[..length]);
            (length, keyword.then_some(CodeTag::Keyword))
        } else {
            (c.len_utf8(), None)
        };
        let to = at + length;
        out.extend(kind.map(|kind| CodeToken { from: at, to, kind }));
        at = to;
    }
    out
}

/// The editor's own plugin: Lua.
pub fn lua_plugin() -> SokkelPlugin {
    SokkelPlugin {
        name: "scene-editor",
        languages: vec![PluginLanguage::new(LUA, tokens).media_types(&["text/x-lua"])],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_script_is_made_of_is_told_apart() {
        let said = |text: &'static str| -> Vec<(&str, CodeTag)> {
            let tokens = tokens(text).into_iter();
            tokens.map(|token| (&text[token.from..token.to], token.kind)).collect()
        };
        assert_eq!(
            said("local speed = 40 -- deg\nprint(\"a\" .. speed)"),
            [
                ("local", CodeTag::Keyword),
                ("40", CodeTag::Number),
                ("-- deg", CodeTag::Comment),
                ("\"a\"", CodeTag::String),
            ]
        );
        assert_eq!(said("'open\nx"), [("'open", CodeTag::String)]);
        assert_eq!(
            said("'\\\u{e5}' .5"),
            [("'\\\u{e5}'", CodeTag::String), (".5", CodeTag::Number)]
        );
    }
}
