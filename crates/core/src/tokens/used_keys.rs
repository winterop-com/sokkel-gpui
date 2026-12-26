//! Reads the sources for the token, paint and message keys that the code writes out. Looks for
//! each key in the files of sokkel-design that the library embeds. A key that is not there stops
//! an app when a part draws, so this test finds it before a person does.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use regex::Regex;

use super::*;

/// The lookups that stop the app when the key is not there.
const LOOKUPS: &str = "color|color_at|length|radius|density|paint|number|duration|text";
/// One text or more between quotes, with no placeholder in it.
const TEXTS: &str = r#"((?:"[^"\\{}]*"\s*,\s*)*"[^"\\{}]*")\s*,?\s*\)"#;

/// A key in the sources: what looks it up, the key, and the file.
type Found = (String, String, String);

fn rust_files(folder: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.is_dir() {
            rust_files(&path, files);
        } else if path.extension().is_some_and(|kind| kind == "rs") {
            files.push(path);
        }
    }
}

/// The code of a file: no comment lines, and nothing from its test module on.
fn code(text: &str) -> String {
    let code = text.split("\n#[cfg(test)]\nmod tests").next().unwrap_or(text);
    let lines = code.lines().filter(|line| !line.trim_start().starts_with("//"));
    lines.collect::<Vec<_>>().join("\n")
}

/// The names of `name: &str` parameters, or none when one of them is of another type.
fn text_parameters(parameters: &str) -> Option<Vec<&str>> {
    fn name(parameter: &str) -> Option<&str> {
        parameter.trim().strip_suffix(": &str").map(str::trim)
    }
    parameters.split(',').map(name).collect()
}

/// The pattern with a text for each parameter, or none when it needs another value.
fn filled(pattern: &str, parameters: &[&str], texts: &[&str]) -> Option<String> {
    if pattern.contains("{{") || pattern.contains("}}") || parameters.len() != texts.len() {
        return None;
    }
    let mut key = pattern.to_owned();
    for (parameter, text) in parameters.iter().zip(texts) {
        key = key.replace(&format!("{{{parameter}}}"), text);
    }
    (!key.contains(['{', '}'])).then_some(key)
}

struct Reader {
    token: Regex,
    message: Regex,
    english: Regex,
    closure: Regex,
    method: Regex,
    text: Regex,
}

impl Reader {
    fn new() -> Self {
        let made = |pattern: &str| Regex::new(pattern).expect("a pattern");
        // `word(cx, ` and `phrase(cx, `, not the `word` of the tokens
        let said = r"(?:^|[^.\w])(word|phrase)\(\s*[\w.&*]+\s*,\s*";
        let looked = format!(r"(?:\b(?:t|tokens)\.({LOOKUPS})\(\s*|{said})");
        Self {
            token: made(&format!(r#"\b(?:t|tokens)\.({LOOKUPS})\(\s*"([^"\\{{}}]+)""#)),
            message: made(&format!(r#"{said}"([^"\\{{}}]+)""#)),
            english: made(r#"\benglish_word\(\s*"([^"\\{}]+)""#),
            // let paint = |state: &str, piece: &str| t.paint(&format!("button.base.{state}.{piece}"));
            closure: made(&format!(
                r#"(?m)^( *)let (\w+) = (?:move )?\|([^|]*)\|\s*{looked}&format!\(\s*"([^"\\]*)"\s*\)"#
            )),
            // fn paint(&self, piece: &str) -> Paint { self.t.paint(&format!("rail.base.rest.{piece}")) }
            method: made(&format!(
                r#"fn (\w+)\(&self, ([^)]*)\) -> [\w:]+ \{{\s*self\.t\.({LOOKUPS})\(&format!\(\s*"([^"\\]*)"\s*\)\)\s*\}}"#
            )),
            text: made(r#""([^"\\{}]*)""#),
        }
    }

    /// Each key that the calls with only texts give, for a pattern and its parameters.
    fn calls(&self, calls: &Regex, code: &str, pattern: &str, parameters: &[&str]) -> Vec<String> {
        let texts = |call: regex::Captures| -> Vec<String> {
            let texts = self.text.captures_iter(call.get(1).map_or("", |m| m.as_str()));
            texts.map(|text| text[1].to_owned()).collect()
        };
        let key = |texts: Vec<String>| {
            let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
            filled(pattern, parameters, &texts)
        };
        calls.captures_iter(code).map(texts).filter_map(key).collect()
    }

    fn read(&self, code: &str, file: &str, messages: bool, found: &mut Vec<Found>) {
        let mut keep = |lookup: &str, key: String| {
            if messages || !matches!(lookup, "word" | "phrase") {
                found.push((lookup.to_owned(), key, file.to_owned()));
            }
        };
        for hit in self.token.captures_iter(code) {
            keep(&hit[1], hit[2].to_owned());
        }
        for hit in self.message.captures_iter(code) {
            keep("word", hit[2].to_owned());
        }
        for hit in self.english.captures_iter(code) {
            keep("word", hit[1].to_owned());
        }
        for hit in self.closure.captures_iter(code) {
            let (indent, name, pattern) = (hit[1].len(), &hit[2], &hit[6]);
            let lookup = hit.get(4).or(hit.get(5)).map_or("", |m| m.as_str());
            let Some(parameters) = text_parameters(&hit[3]) else {
                continue;
            };
            // the closure lives to the end of its block, or to the next thing of its name
            let rest = &code[hit.get(0).map_or(0, |m| m.end())..];
            let again = format!("let {name} ");
            let mut at = rest.find('\n').map_or(rest.len(), |at| at + 1);
            let mut end = rest.len();
            for line in rest[at..].split_inclusive('\n') {
                let text = line.trim_end();
                let own = text.len() - text.trim_start().len();
                if (!text.is_empty() && own < indent) || text.contains(&again) {
                    end = at;
                    break;
                }
                at += line.len();
            }
            let calls = Regex::new(&format!(r"(?:^|[^.\w]){name}\(\s*{TEXTS}")).expect("a pattern");
            for key in self.calls(&calls, &rest[..end], pattern, &parameters) {
                keep(lookup, key);
            }
        }
        let methods: Vec<_> = self.method.captures_iter(code).collect();
        for hit in &methods {
            let (name, pattern) = (&hit[1], &hit[4]);
            let alone = methods.iter().filter(|other| &other[1] == name).count() == 1;
            let Some(parameters) = text_parameters(&hit[2]).filter(|_| alone) else {
                continue;
            };
            let calls = Regex::new(&format!(r"\bself\.{name}\(\s*{TEXTS}")).expect("a pattern");
            for key in self.calls(&calls, code, pattern, &parameters) {
                keep(&hit[3], key);
            }
        }
    }
}

/// Each set of tokens that a part can get: each theme in each scheme, each density, and a phone.
fn all_tokens() -> Vec<Tokens> {
    let mut all = Vec::new();
    for theme in themes() {
        for scheme in [Scheme::Light, Scheme::Dark] {
            let appearance = Appearance {
                theme: theme.name.clone(),
                scheme,
                ..Default::default()
            };
            all.push(Tokens::resolve(&appearance, false, false));
        }
    }
    for density in densities() {
        let appearance = Appearance {
            density: density.to_owned(),
            ..Default::default()
        };
        all.push(Tokens::resolve(&appearance, false, false));
    }
    all.push(Tokens::resolve(&Appearance::default(), false, true));
    all
}

fn known(tokens: &Tokens, lookup: &str, key: &str) -> bool {
    match lookup {
        "color" | "color_at" => tokens.colors.contains_key(key),
        "length" => tokens.lengths.contains_key(key),
        "radius" => tokens.lengths.contains_key(&format!("radius-{key}")),
        "density" => tokens.density.contains_key(key),
        "paint" => tokens.paints.contains_key(key),
        "number" => tokens.numbers.contains_key(key),
        "duration" => tokens.durations.contains_key(key),
        "text" => tokens.text.contains_key(key),
        _ => crate::words::english().contains_key(key),
    }
}

#[test]
fn a_pattern_gets_the_texts_of_its_call() {
    let reader = Reader::new();
    let code = r#"
fn draw(t: &Tokens, cx: &App) {
    let paint = |state: &str, piece: &str| t.paint(&format!("part.base.{state}.{piece}"));
    let kind = "plain";
    let other = |state: &str| t.paint(&format!("part.{kind}.{state}.face"));
    let named = |name: &str| word(cx, &format!("part.{name}"));
    row().paint(paint("rest", "face")).paint(other("rest")).paint(paint(state, "face")).child(named("title"));
    t.word("typeface-sans");
    t.color("primary");
}

fn other() {
    paint("hover", "face");
}

impl Part {
    fn ink(&self, piece: &str) -> Paint {
        self.t.paint(&format!("part.base.rest.{piece}"))
    }

    fn label(&self) -> Div {
        div().paint(self.ink("label"))
    }
}
"#;
    let mut found = Vec::new();
    reader.read(code, "part.rs", true, &mut found);
    let found: Vec<(&str, &str)> = found
        .iter()
        .map(|(lookup, key, _)| (lookup.as_str(), key.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            ("color", "primary"),
            ("paint", "part.base.rest.face"),
            ("word", "part.title"),
            ("paint", "part.base.rest.label"),
        ]
    );
}

#[test]
fn each_key_that_the_code_writes_is_in_the_files_of_the_design() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let reader = Reader::new();
    let mut found = Vec::new();
    // an example has messages of its own, so only its tokens are read
    for (folder, messages) in [("crates", true), ("examples", false)] {
        let mut files = Vec::new();
        rust_files(&root.join(folder), &mut files);
        files.sort();
        for file in files {
            let name = file
                .strip_prefix(&root)
                .unwrap_or(&file)
                .to_string_lossy()
                .replace('\\', "/");
            let source = name.contains("/src/") && !name.ends_with("/tests.rs") && !name.ends_with("/used_keys.rs");
            if let Some(text) = std::fs::read_to_string(&file).ok().filter(|_| source) {
                reader.read(&code(&text), &name, messages, &mut found);
            }
        }
    }
    // the reader works: it finds the keys of a text, of a closure and of a method
    let has = |lookup: &str, key: &str| found.iter().any(|(l, k, _)| l == lookup && k == key);
    assert!(found.len() > 2000, "{} keys", found.len());
    assert!(has("color", "primary") && has("word", "signIn.seam"));
    assert!(has("paint", "top-bar.base.rest.bar") && has("paint", "json-tree.base.hover.node"));

    let all = all_tokens();
    let missing: BTreeSet<String> = found
        .iter()
        .filter(|(lookup, key, _)| !all.iter().all(|tokens| known(tokens, lookup, key)))
        .map(|(lookup, key, file)| format!("{file}: {lookup} `{key}`"))
        .collect();
    assert!(missing.is_empty(), "these keys are not in sokkel-design: {missing:#?}");
}
