//! The parts that read code: the languages and their tokens, and JSON and YAML documents with the place of each value.
//! Also here are the JSON Schema check and its words, folds, brackets and links. Nothing here draws.

pub(crate) mod check;
pub(crate) mod complete;
mod diff;
pub(crate) mod document;
pub(crate) mod edit;
pub(crate) mod highlight;
mod html;
mod python;
pub mod regex;
pub(crate) mod schema;

pub use check::{SchemaFormat, SchemaIssue, SchemaIssueKind, set_schema_formats};
pub use document::YamlVersion;
pub use highlight::{CodeTag, CodeToken};

use gpui::App;

use crate::IssueTone;
use crate::plugins::{self, PluginLanguage};

/// The language of a document, which sets how it is read and colored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CodeLanguage {
    Json,
    Yaml,
    Jq,
    Markdown,
    Sql,
    Shell,
    Jinja,
    Python,
    Html,
    /// The changes between two texts, as `git diff` writes them.
    Diff,
    /// A programming language or a format that is only colored, such as Rust, TypeScript, Go or TOML.
    /// [`CodeLanguage::named`] and [`CodeLanguage::for_file`] give it.
    Source(SourceLanguage),
    #[default]
    Text,
    /// A language of the app's own.
    Custom(&'static CustomLanguage),
    /// A language that an installed plugin gives, by its name. It is plain text while no plugin gives it.
    Plugin(&'static str),
}

impl CodeLanguage {
    /// The language that the info string of a fenced code block names (`jq`, `sh`, `json`, `rust`), or `None` if it is
    /// not known here.
    pub fn named(info: &str) -> Option<Self> {
        let name = info.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
        Some(match name.as_str() {
            "json" | "jsonc" => Self::Json,
            "yaml" | "yml" => Self::Yaml,
            "jq" => Self::Jq,
            "md" | "markdown" => Self::Markdown,
            "sql" => Self::Sql,
            "sh" | "bash" | "shell" | "zsh" | "console" => Self::Shell,
            "jinja" | "j2" => Self::Jinja,
            "py" | "python" => Self::Python,
            // the reader of HTML also colors the tags, attributes and comments of XML
            "html" | "htm" | "xhtml" | "xml" | "svg" => Self::Html,
            "diff" | "patch" => Self::Diff,
            name => Self::Source(SourceLanguage(sokkel_highlight::Language::named(name)?)),
        })
    }

    /// The language of a file by its name, without the folder, or `None` if it is not known here. `text` is the text of
    /// the file or its first line, which tells the language of a script without an ending.
    pub fn for_file(name: &str, text: &str) -> Option<Self> {
        let ending = name.rsplit_once('.').map_or("", |(_, ending)| ending);
        Self::named(ending).or_else(|| Self::named(sokkel_highlight::Language::find(name, text)?.name))
    }

    /// The language of a media type, such as a JSON Schema's `contentMediaType`. An installed plugin that names the
    /// type comes first, then a language that is read here, then plain text.
    pub fn for_media_type(media_type: &str, cx: &App) -> Self {
        let written = media_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
        plugins::language_written_as(&written, cx).unwrap_or_else(|| Self::written_as(&written))
    }

    fn written_as(media_type: &str) -> Self {
        let Some((kind @ ("application" | "text"), name)) = media_type.split_once('/') else {
            return Self::Text;
        };
        let application = kind == "application";
        let (plain, format) = (name.strip_prefix("x-").unwrap_or(name), name.rsplit('+').next());
        match (plain, format) {
            (_, Some("json")) if application => Self::Json,
            ("yaml", _) | (_, Some("yaml")) => Self::Yaml,
            ("jq", _) if application && plain == name => Self::Jq,
            ("markdown", _) if !application => Self::Markdown,
            ("sql", _) => Self::Sql,
            ("sh", _) if plain != name => Self::Shell,
            ("shellscript", _) if !application && plain != name => Self::Shell,
            ("jinja" | "jinja2", _) if !application => Self::Jinja,
            ("python", _) if plain != name => Self::Python,
            ("html", _) if !application && plain == name => Self::Html,
            _ => Self::Text,
        }
    }

    /// The tokens of `text`, in order. They never overlap.
    pub fn tokens(self, text: &str, cx: &App) -> Vec<CodeToken> {
        match self.plugin(cx) {
            Some(plugin) => plugin.tokens(text),
            None => highlight::tokens(self, text),
        }
    }

    /// The installed language behind the name of a plugin's.
    pub(crate) fn plugin(self, cx: &App) -> Option<PluginLanguage> {
        match self {
            Self::Plugin(name) => plugins::plugin_language(name, cx),
            _ => None,
        }
    }
}

/// A language that `sokkel-highlight` colors.
#[derive(Clone, Copy)]
pub struct SourceLanguage(&'static sokkel_highlight::Language);

impl SourceLanguage {
    /// The name for a person, such as `TypeScript`.
    pub fn name(self) -> &'static str {
        self.0.name
    }

    fn tokens(self, text: &str) -> Vec<CodeToken> {
        use sokkel_highlight::Kind;
        let found = sokkel_highlight::tokens(text, self.0).into_iter();
        found
            .map(|token| CodeToken {
                from: token.range.start,
                to: token.range.end,
                kind: match token.kind {
                    Kind::Comment => CodeTag::Comment,
                    Kind::String => CodeTag::String,
                    Kind::Number => CodeTag::Number,
                    Kind::Keyword => CodeTag::Keyword,
                    Kind::Constant => CodeTag::Constant,
                    Kind::Type => CodeTag::Type,
                    Kind::Function => CodeTag::Function,
                    Kind::Key => CodeTag::Property,
                    Kind::Attribute => CodeTag::Attribute,
                    Kind::Variable => CodeTag::Variable,
                },
            })
            .collect()
    }
}

impl std::fmt::Debug for SourceLanguage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl PartialEq for SourceLanguage {
    fn eq(&self, other: &Self) -> bool {
        self.name() == other.name()
    }
}

impl Eq for SourceLanguage {}

impl std::hash::Hash for SourceLanguage {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.name().hash(state);
    }
}

/// A language that the app reads itself: its name and the function that finds its tokens.
#[derive(Debug)]
pub struct CustomLanguage {
    pub name: &'static str,
    pub tokens: fn(&str) -> Vec<CodeToken>,
}

impl PartialEq for CustomLanguage {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl Eq for CustomLanguage {}

impl std::hash::Hash for CustomLanguage {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.name.hash(state);
    }
}

impl CodeToken {
    /// Tokens found outside the core, kept in order, inside the text and apart.
    pub(crate) fn apart(found: Vec<Self>, text: &str) -> Vec<Self> {
        let mut out: Vec<Self> = Vec::new();
        for one in found {
            let from = one.from.max(out.last().map_or(0, |last| last.to));
            let to = one.to.min(text.len());
            if to > from && text.is_char_boundary(from) && text.is_char_boundary(to) {
                out.push(Self { from, to, ..one });
            }
        }
        out
    }
}

/// The severity of a mark or a problem.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MarkTone {
    Error,
    Warning,
    Info,
}

impl From<IssueTone> for MarkTone {
    fn from(tone: IssueTone) -> Self {
        match tone {
            IssueTone::Critical => Self::Error,
            IssueTone::Warning => Self::Warning,
        }
    }
}

impl MarkTone {
    pub(crate) const ALL: [Self; 3] = [Self::Error, Self::Warning, Self::Info];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_media_type_names_its_language() {
        let read = [
            ("application/json", CodeLanguage::Json),
            ("application/schema+json", CodeLanguage::Json),
            ("text/x-yaml", CodeLanguage::Yaml),
            ("application/openapi+yaml", CodeLanguage::Yaml),
            ("application/jq", CodeLanguage::Jq),
            ("text/markdown", CodeLanguage::Markdown),
            ("application/sql", CodeLanguage::Sql),
            ("application/x-sh", CodeLanguage::Shell),
            ("text/x-shellscript", CodeLanguage::Shell),
            ("text/jinja2", CodeLanguage::Jinja),
            ("text/x-python", CodeLanguage::Python),
            ("text/html", CodeLanguage::Html),
            ("text/plain", CodeLanguage::Text),
            ("json", CodeLanguage::Text),
        ];
        for (written, language) in read {
            assert_eq!(CodeLanguage::written_as(written), language, "{written}");
        }
    }

    #[test]
    fn a_name_or_a_file_gives_a_source_language() {
        let name = |language: Option<CodeLanguage>| match language {
            Some(CodeLanguage::Source(language)) => language.name(),
            _ => "",
        };
        for (written, language) in [
            ("rust", "Rust"),
            ("rs title=\"main.rs\"", "Rust"),
            ("TS", "TypeScript"),
            ("toml", "TOML"),
            ("c++", "C"),
            ("tsx", "TypeScript"),
            ("jsx", "JavaScript"),
            ("css", "CSS"),
            ("mermaid", ""),
            ("", ""),
        ] {
            assert_eq!(name(CodeLanguage::named(written)), language, "{written}");
        }
        assert_eq!(CodeLanguage::named("xml"), Some(CodeLanguage::Html));
        assert_eq!(CodeLanguage::named("diff"), Some(CodeLanguage::Diff));
        assert_eq!(name(CodeLanguage::for_file("main.go", "")), "Go");
        assert_eq!(name(CodeLanguage::for_file("Dockerfile", "")), "Dockerfile");
        assert_eq!(
            CodeLanguage::for_file("nightly", "#!/bin/sh\n"),
            Some(CodeLanguage::Shell)
        );
        assert_eq!(CodeLanguage::for_file("jobs.yml", ""), Some(CodeLanguage::Yaml));
        assert_eq!(CodeLanguage::for_file("LICENSE", ""), None);
    }

    #[test]
    fn rust_has_its_colors() {
        let text = "// å\nlet tide: Tide = read(1, \"high\");";
        let rust = CodeLanguage::named("rust").expect("rust is known");
        let found = highlight::tokens(rust, text);
        let read: Vec<_> = found.iter().map(|one| (one.kind, &text[one.from..one.to])).collect();
        assert_eq!(
            read,
            [
                (CodeTag::Comment, "// å"),
                (CodeTag::Keyword, "let"),
                (CodeTag::Type, "Tide"),
                (CodeTag::Function, "read"),
                (CodeTag::Number, "1"),
                (CodeTag::String, "\"high\""),
            ]
        );
    }

    #[test]
    fn tokens_from_outside_are_kept_apart_and_inside() {
        let token = |from, to| CodeToken {
            from,
            to,
            kind: CodeTag::Keyword,
        };
        let kept = CodeToken::apart(vec![token(0, 2), token(1, 4), token(3, 4), token(5, 90)], "define");
        assert_eq!(kept, [token(0, 2), token(2, 4), token(5, 6)]);
    }
}
