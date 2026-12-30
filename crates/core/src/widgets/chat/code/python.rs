//! Python in the tags of the web's grammar. The tags are:
//!
//! - keywords and word operators
//! - the names in definitions, parameters and the names of arguments
//! - the built-in types and functions
//! - strings with their escapes, and the code inside an f-string

use super::highlight::{CodeTag as Kind, Out};

const KEYWORDS: &[&str] = &[
    "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except", "finally",
    "for", "from", "global", "if", "import", "lambda", "nonlocal", "pass", "raise", "return", "try", "while", "with",
    "yield",
];

const TYPES: &[&str] = &[
    "bool",
    "bytearray",
    "bytes",
    "classmethod",
    "complex",
    "dict",
    "float",
    "frozenset",
    "int",
    "list",
    "object",
    "property",
    "set",
    "slice",
    "staticmethod",
    "str",
    "super",
    "tuple",
    "type",
];

const FUNCTIONS: &[&str] = &[
    "__import__",
    "abs",
    "aiter",
    "all",
    "anext",
    "any",
    "ascii",
    "bin",
    "breakpoint",
    "callable",
    "chr",
    "compile",
    "copyright",
    "credits",
    "delattr",
    "dir",
    "divmod",
    "enumerate",
    "eval",
    "exec",
    "exit",
    "filter",
    "format",
    "getattr",
    "globals",
    "hasattr",
    "hash",
    "help",
    "hex",
    "id",
    "input",
    "isinstance",
    "issubclass",
    "iter",
    "len",
    "license",
    "locals",
    "map",
    "max",
    "memoryview",
    "min",
    "next",
    "oct",
    "open",
    "ord",
    "pow",
    "print",
    "quit",
    "range",
    "reload",
    "repr",
    "reversed",
    "round",
    "setattr",
    "sorted",
    "sum",
    "unichr",
    "vars",
    "zip",
];

/// How deep code inside f-strings is read.
const NESTED: usize = 3;

/// What an open bracket holds.
#[derive(Clone, Copy, PartialEq)]
enum Held {
    /// The parameters of a `def`.
    Parameters,
    /// The classes a class is made from.
    Bases,
    Arguments,
    Other,
}

/// What the last word asks of the next one.
#[derive(Clone, Copy, PartialEq)]
enum Awaits {
    Nothing,
    /// The name after `def` or `class`, then the bracket after that name.
    Name(Held),
    Bracket(Held),
}

struct Reader<'a> {
    text: &'a str,
    to: usize,
    nested: usize,
    open: Vec<Held>,
    awaits: Awaits,
    /// A parameter's name comes next.
    parameter: bool,
    /// How many brackets stood open at each `lambda` whose parameters are being read, and at each
    /// `for` that waits for its `in`.
    lambdas: Vec<usize>,
    loops: Vec<usize>,
    /// Nothing but space came before in this line, outside brackets.
    fresh: bool,
    /// The word or bracket before ends a value, which a bracket after it calls or looks into.
    value: bool,
    after_dot: bool,
}

pub(super) fn python(text: &str, out: &mut Out) {
    read(text, 0, text.len(), 0, out);
}

fn read(text: &str, from: usize, to: usize, nested: usize, out: &mut Out) {
    let reader = Reader {
        text,
        to,
        nested,
        open: Vec::new(),
        awaits: Awaits::Nothing,
        parameter: false,
        lambdas: Vec::new(),
        loops: Vec::new(),
        fresh: nested == 0,
        value: false,
        after_dot: false,
    };
    reader.run(from, out);
}

/// Two capitals or more with digits and underscores, `LIMIT` or `MAX_2`: a constant by its name.
fn is_constant(word: &str) -> bool {
    let name = word.trim_start_matches('_');
    name.starts_with(|c: char| c.is_ascii_uppercase())
        && name.chars().filter(char::is_ascii_uppercase).count() > 1
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

fn is_exception(word: &str) -> bool {
    let named = ["Error", "Exception", "Warning", "Exit", "Interrupt", "Iteration"];
    let word = word.strip_suffix("Group").unwrap_or(word);
    let Some(kind) = named.iter().find_map(|end| word.strip_suffix(end)) else {
        return false;
    };
    const KINDS: &[&str] = &[
        "",
        "Arithmetic",
        "Assertion",
        "Attribute",
        "Base",
        "BlockingIO",
        "BrokenPipe",
        "Buffer",
        "Bytes",
        "ChildProcess",
        "Connection",
        "ConnectionAborted",
        "ConnectionRefused",
        "ConnectionReset",
        "Deprecation",
        "EOF",
        "Encoding",
        "Environment",
        "FileExists",
        "FileNotFound",
        "FloatingPoint",
        "Future",
        "Generator",
        "IO",
        "Import",
        "Indentation",
        "Index",
        "Interrupted",
        "IsADirectory",
        "Key",
        "Keyboard",
        "Lookup",
        "Memory",
        "ModuleNotFound",
        "Name",
        "NotADirectory",
        "NotImplemented",
        "OS",
        "Overflow",
        "PendingDeprecation",
        "Permission",
        "ProcessLookup",
        "Recursion",
        "Reference",
        "Resource",
        "Runtime",
        "Stop",
        "StopAsync",
        "Syntax",
        "System",
        "Tab",
        "Timeout",
        "Type",
        "UnboundLocal",
        "Unicode",
        "UnicodeDecode",
        "UnicodeEncode",
        "UnicodeTranslate",
        "User",
        "Value",
        "ZeroDivision",
    ];
    KINDS.contains(&kind)
}

fn is_word(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

impl Reader<'_> {
    fn byte(&self, at: usize) -> u8 {
        if at < self.to { self.text.as_bytes()[at] } else { 0 }
    }

    /// The first byte at or after `at` that is no blank.
    fn next(&self, at: usize) -> u8 {
        let rest = &self.text.as_bytes()[at.min(self.to)..self.to];
        *rest.iter().find(|byte| !matches!(byte, b' ' | b'\t')).unwrap_or(&0)
    }

    fn run(mut self, from: usize, out: &mut Out) {
        let mut at = from;
        while at < self.to {
            let c = self.byte(at);
            at = match c {
                b' ' | b'\t' | b'\r' => at + 1,
                b'\n' => {
                    if self.open.is_empty() {
                        (self.fresh, self.awaits, self.parameter) = (self.nested == 0, Awaits::Nothing, false);
                        self.lambdas.clear();
                        self.loops.clear();
                        self.value = false;
                    }
                    at + 1
                }
                b'#' => {
                    let end = self.text[at..self.to].find('\n').map_or(self.to, |end| at + end);
                    out.push(at, end, Kind::Comment);
                    end
                }
                b'"' | b'\'' => self.string(at, at, out),
                b'0'..=b'9' => self.number(at, out),
                b'.' if self.byte(at + 1).is_ascii_digit() => self.number(at, out),
                _ if c == b'_' || c.is_ascii_alphabetic() || c >= 0x80 => self.word(at, out),
                _ => self.mark(at, out),
            };
        }
    }

    fn number(&mut self, from: usize, out: &mut Out) -> usize {
        let mut at = from;
        let based = self.byte(at) == b'0' && matches!(self.byte(at + 1) | 0x20, b'x' | b'o' | b'b');
        if based {
            out.push(at, at + 2, Kind::Keyword);
            at += 2;
        }
        let digits = at;
        while at < self.to {
            let c = self.byte(at);
            let sign = matches!(c, b'+' | b'-') && !based && self.byte(at - 1) | 0x20 == b'e' && at > digits;
            let own = c == b'_' || c.is_ascii_digit() || (based && c.is_ascii_hexdigit());
            let part = !based && (c == b'.' || (c | 0x20 == b'e' && !is_word(self.byte(at + 1).into())))
                || (!based && c | 0x20 == b'e' && self.byte(at + 1).is_ascii_digit());
            if !(own || part || sign) {
                break;
            }
            at += 1;
        }
        out.push(digits, at, Kind::Number);
        if !based && self.byte(at) | 0x20 == b'j' {
            out.push(at, at + 1, Kind::Keyword);
            at += 1;
        }
        (self.fresh, self.value, self.after_dot) = (false, true, false);
        at.max(from + 1)
    }

    /// The string whose prefix starts at `from` and whose quotes at `quote`.
    fn string(&mut self, from: usize, quote: usize, out: &mut Out) -> usize {
        let bytes = &self.text.as_bytes()[..self.to];
        let mark = bytes[quote];
        let long = bytes[quote..].starts_with(&[mark; 3]);
        let inside = quote + if long { 3 } else { 1 };
        let (mut end, mut closed) = (inside, false);
        while end < self.to {
            match bytes[end] {
                b'\\' => end += 1,
                b'\n' if !long => break,
                c if c == mark && (!long || bytes[end..].starts_with(&[mark; 3])) => {
                    closed = true;
                    break;
                }
                _ => {}
            }
            end += 1;
        }
        let end = end.min(self.to);
        let after = if closed { end + inside - quote } else { end };
        let prefix = self.text[from..quote].to_ascii_lowercase();
        out.push(from, quote, Kind::Keyword);
        self.inside(
            quote,
            inside,
            end,
            after,
            prefix.contains('f') || prefix.contains('t'),
            out,
        );
        (self.fresh, self.value, self.after_dot) = (false, true, false);
        after
    }

    /// A string's words from its `opening` quotes to `after` its closing ones, with its escapes and,
    /// in one that is `filled`, the code between braces.
    fn inside(&self, opening: usize, from: usize, to: usize, after: usize, filled: bool, out: &mut Out) {
        let bytes = self.text.as_bytes();
        let (mut plain, mut at) = (opening, from);
        let mut filled = filled && self.nested < NESTED;
        while at < to {
            let c = bytes[at];
            let twice = at + 1 < to && bytes[at + 1] == c;
            let end = match c {
                b'\\' => self.escape(at, to),
                b'{' | b'}' if filled && twice => at + 2,
                b'{' if filled => {
                    let Some(end) = self.filling(at + 1, to) else {
                        // nothing closes it, nor what comes after it
                        filled = false;
                        continue;
                    };
                    out.push(plain, at, Kind::String);
                    self.placeholder(at + 1, end, out);
                    (plain, at) = (end + 1, end + 1);
                    continue;
                }
                _ => {
                    at += 1;
                    continue;
                }
            };
            out.push(plain, at, Kind::String);
            out.push(at, end, Kind::Regexp);
            (plain, at) = (end, end);
        }
        out.push(plain, after, Kind::String);
    }

    fn escape(&self, at: usize, to: usize) -> usize {
        let bytes = self.text.as_bytes();
        let hex = |most: usize| {
            let digits = bytes[(at + 2).min(to)..to].iter().take(most);
            at + 2 + digits.take_while(|byte| byte.is_ascii_hexdigit()).count()
        };
        match bytes.get(at + 1).filter(|_| at + 1 < to) {
            None => at + 1,
            Some(b'x') => hex(2),
            Some(b'u') => hex(4),
            Some(b'U') => hex(8),
            Some(_) => at + 1 + self.text[at + 1..].chars().next().map_or(1, char::len_utf8),
        }
    }

    /// Where the brace that opened before `from` closes.
    fn filling(&self, from: usize, to: usize) -> Option<usize> {
        let mut deep = 0_usize;
        for (at, byte) in self.text.as_bytes()[from..to].iter().enumerate() {
            match byte {
                b'{' | b'[' | b'(' => deep += 1,
                b']' | b')' => deep = deep.saturating_sub(1),
                b'}' if deep == 0 => return Some(from + at),
                b'}' => deep -= 1,
                _ => {}
            }
        }
        None
    }

    /// The code between an f-string's braces, then how it is written: `!r`, `:.2f`.
    fn placeholder(&self, from: usize, to: usize, out: &mut Out) {
        let bytes = self.text.as_bytes();
        let mut deep = 0_usize;
        let written = (from..to).find(|&at| {
            match bytes[at] {
                b'{' | b'[' | b'(' => deep += 1,
                b'}' | b']' | b')' => deep = deep.saturating_sub(1),
                b':' if deep == 0 => return true,
                b'!' if deep == 0 => return at + 1 < to && bytes[at + 1] != b'=',
                _ => {}
            }
            false
        });
        let end = written.unwrap_or(to);
        read(self.text, from, end, self.nested + 1, out);
        out.push(end, to, Kind::Keyword);
    }

    fn word(&mut self, from: usize, out: &mut Out) -> usize {
        let rest = &self.text[from..self.to];
        let end = from + rest.find(|c| !is_word(c)).unwrap_or(rest.len());
        if end == from {
            // a sign of more than one byte
            return from + rest.chars().next().map_or(1, char::len_utf8);
        }
        let word = &self.text[from..end];
        let next = self.byte(end);
        let prefix = word.len() <= 2 && word.bytes().all(|c| b"rbftuRBFTU".contains(&c));
        if matches!(next, b'"' | b'\'') && prefix {
            return self.string(from, end, out);
        }
        let (fresh, after_dot) = (self.fresh, self.after_dot);
        (self.fresh, self.after_dot, self.value) = (false, false, true);
        if after_dot {
            return end;
        }
        let deep = self.open.len();
        let own = self.open.last().copied().unwrap_or(Held::Other);
        let parameter = std::mem::take(&mut self.parameter);
        let soft = |reader: &Self| {
            // `match` and `case` are names too, and open a block only where a line does
            let line = &reader.text[end..reader.to];
            let line = line.split('\n').next().unwrap_or(line).trim_end();
            fresh && next == b' ' && !matches!(reader.next(end), b'=' | b'.' | b',' | b')') && line.contains(':')
        };
        let kind = match word {
            "True" | "False" | "None" | "NotImplemented" | "Ellipsis" => Some(Kind::Constant),
            "and" | "or" | "not" | "is" => {
                self.value = false;
                Some(Kind::Operator)
            }
            "in" => {
                self.value = false;
                let of_loop = self.loops.last() == Some(&deep);
                if of_loop {
                    self.loops.pop();
                }
                Some(if of_loop { Kind::Keyword } else { Kind::Operator })
            }
            _ if KEYWORDS.contains(&word) => {
                self.value = false;
                match word {
                    "def" => self.awaits = Awaits::Name(Held::Parameters),
                    "class" => self.awaits = Awaits::Name(Held::Bases),
                    "for" => self.loops.push(deep),
                    "lambda" => {
                        self.lambdas.push(deep);
                        self.parameter = true;
                    }
                    _ => {}
                }
                Some(Kind::Keyword)
            }
            "match" | "case" if soft(self) => {
                self.value = false;
                Some(Kind::Keyword)
            }
            _ => match self.awaits {
                Awaits::Name(held) => {
                    self.awaits = Awaits::Bracket(held);
                    Some(if held == Held::Bases {
                        Kind::Type
                    } else {
                        Kind::Function
                    })
                }
                _ if parameter => Some(Kind::Variable),
                _ if own == Held::Bases => Some(Kind::Type),
                _ if matches!(word, "self" | "cls") => Some(Kind::Variable),
                _ if own == Held::Arguments && self.next(end) == b'=' && !self.compares(end) => Some(Kind::Variable),
                _ if TYPES.contains(&word) && next != b'[' => Some(Kind::Type),
                _ if is_exception(word) => Some(Kind::Type),
                _ if FUNCTIONS.contains(&word) => Some(Kind::Function),
                _ if is_constant(word) => Some(Kind::Constant),
                _ => None,
            },
        };
        if let Some(kind) = kind {
            out.push(from, end, kind);
        }
        end
    }

    /// Whether the `=` after a word is the first of `==`.
    fn compares(&self, end: usize) -> bool {
        let rest = self.text[end..self.to].trim_start_matches([' ', '\t']);
        rest.starts_with("==")
    }

    /// `@name.name(` at a line's start.
    fn decorator(&mut self, from: usize, out: &mut Out) -> usize {
        out.push(from, from + 1, Kind::Punctuation);
        let mut at = from + 1;
        loop {
            let rest = &self.text[at..self.to];
            let end = at + rest.find(|c| !is_word(c)).unwrap_or(rest.len());
            let built_in = TYPES.contains(&&self.text[at..end]);
            out.push(at, end, if built_in { Kind::Type } else { Kind::Function });
            at = end;
            if self.byte(at) != b'.' {
                break;
            }
            out.push(at, at + 1, Kind::Punctuation);
            at += 1;
        }
        (self.fresh, self.value) = (false, true);
        at
    }

    fn mark(&mut self, at: usize, out: &mut Out) -> usize {
        let c = self.byte(at);
        if c == b'@' && self.fresh && self.open.is_empty() {
            return self.decorator(at, out);
        }
        let was_value = std::mem::take(&mut self.value);
        (self.fresh, self.after_dot) = (false, false);
        let deep = self.open.len();
        let named = matches!(self.open.last(), Some(Held::Parameters)) || self.lambdas.last() == Some(&deep);
        match c {
            b'(' | b'[' | b'{' => {
                let held = match (c, self.awaits) {
                    (b'(', Awaits::Bracket(held)) => held,
                    (b'(', _) if was_value => Held::Arguments,
                    _ => Held::Other,
                };
                self.awaits = Awaits::Nothing;
                self.parameter = held == Held::Parameters;
                self.open.push(held);
                out.push(at, at + 1, Kind::Punctuation);
            }
            b')' | b']' | b'}' => {
                self.open.pop();
                let deep = self.open.len();
                // each is at its place or deeper than the one before it
                for open in [&mut self.lambdas, &mut self.loops] {
                    while open.pop_if(|open| *open > deep).is_some() {}
                }
                (self.parameter, self.value) = (false, true);
                out.push(at, at + 1, Kind::Punctuation);
            }
            b',' => {
                self.parameter = named;
                out.push(at, at + 1, Kind::Punctuation);
            }
            b':' if self.byte(at + 1) == b'=' => {
                out.push(at, at + 2, Kind::Operator);
                return at + 2;
            }
            b':' => {
                if self.lambdas.last() == Some(&deep) {
                    self.lambdas.pop();
                }
                self.parameter = false;
                out.push(at, at + 1, Kind::Punctuation);
            }
            b'.' if self.text[at..self.to].starts_with("...") => {
                self.value = true;
                out.push(at, at + 3, Kind::Constant);
                return at + 3;
            }
            b'.' => {
                self.after_dot = true;
                out.push(at, at + 1, Kind::Punctuation);
            }
            b'-' if self.byte(at + 1) == b'>' => {
                out.push(at, at + 2, Kind::Punctuation);
                return at + 2;
            }
            // the stars before a parameter leave its name to come
            b'*' => out.push(at, at + 1, Kind::Operator),
            b'=' | b'+' | b'-' | b'/' | b'%' | b'@' | b'|' | b'&' | b'^' | b'~' | b'<' | b'>' | b'!' => {
                self.parameter = false;
                out.push(at, at + 1, Kind::Operator);
            }
            _ => {}
        }
        at + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CodeLanguage;
    use crate::widgets::chat::code::highlight::tokens;

    /// The words of each kind, in their order.
    fn of(text: &str, kind: Kind) -> Vec<&str> {
        let found = tokens(CodeLanguage::Python, text);
        assert!(found.windows(2).all(|pair| pair[0].to <= pair[1].from), "{found:?}");
        let own = found.into_iter().filter(|token| token.kind == kind);
        own.map(|token| &text[token.from..token.to]).collect()
    }

    #[test]
    fn a_function_its_parameters_and_its_calls() {
        let text = "@dataclass(frozen=True)\nasync def total(self, *rows: int, key=None) -> float:\n    \
            return sum(row.amount for row in rows if not row in key)\n";
        assert_eq!(of(text, Kind::Function), ["dataclass", "total", "sum"]);
        assert_eq!(of(text, Kind::Variable), ["frozen", "self", "rows", "key"]);
        assert_eq!(of(text, Kind::Type), ["int", "float"]);
        assert_eq!(of(text, Kind::Constant), ["True", "None"]);
        // the `in` of a loop belongs to it, and the one of a test is an operator
        let keywords = ["async", "def", "return", "for", "in", "if"];
        assert_eq!(of(text, Kind::Keyword), keywords);
        assert_eq!(of(text, Kind::Operator), ["=", "*", "=", "not", "in"]);
    }

    #[test]
    fn a_class_and_what_it_is_made_from() {
        let text = "class Order(Base):\n    LIMIT = 0x1F + 1_000 + 3.5e-2j\n    @property\n    def x(self): ...\n";
        assert_eq!(of(text, Kind::Type), ["Order", "Base", "property"]);
        assert_eq!(of(text, Kind::Number), ["1F", "1_000", "3.5e-2"]);
        assert_eq!(of(text, Kind::Constant), ["LIMIT", "..."]);
        assert_eq!(of(text, Kind::Keyword), ["class", "0x", "j", "def"]);
    }

    #[test]
    fn words_that_open_a_block_only_at_a_line() {
        let text = "match text:\n    case \"a\" | _: pass\nmatch = match(1)\nraise KeyError(match.case) from None\n";
        assert_eq!(of(text, Kind::Keyword), ["match", "case", "pass", "raise", "from"]);
        assert_eq!(of(text, Kind::Type), ["KeyError"]);
    }

    #[test]
    fn strings_their_escapes_and_what_fills_them() {
        let text = r#"f"no {key!r:>{width}} in {{rows}}\n" + b'\x00a' + r"\d" + 'it\'s' + f"{min(a, 2):.2f}""#;
        assert_eq!(of(text, Kind::Regexp), ["{{", "}}", "\\n", "\\x00", "\\d", "\\'"]);
        assert_eq!(of(text, Kind::Keyword), ["f", "!r:>{width}", "b", "r", "f", ":.2f"]);
        assert_eq!(of(text, Kind::Function), ["min"]);
        assert_eq!(of(text, Kind::Number), ["2"]);
        let long = "\"\"\"Doc\ntwo\"\"\"\n# note\nx = 'open\ny = 1";
        assert_eq!(of(long, Kind::String), ["\"\"\"Doc\ntwo\"\"\"", "'open"]);
        assert_eq!(of(long, Kind::Comment), ["# note"]);
    }

    #[test]
    fn lambdas_have_parameters_too() {
        let text = "x = lambda a, b=2: a ** b\ny = {k: v for k in rows}";
        assert_eq!(of(text, Kind::Variable), ["a", "b"]);
        assert_eq!(of(text, Kind::Keyword), ["lambda", "for", "in"]);
    }

    #[test]
    fn broken_and_long_texts_are_read_in_time() {
        for text in [
            "\u{e5}\u{2713} = '\u{1f600}",
            "f'{",
            "f'\\",
            "0x",
            "1e",
            "@",
            "def",
            ")]}",
            "'\\\u{e5}",
            "x.1.",
            "f'{a!",
        ] {
            of(text, Kind::Keyword);
        }
        let start = crate::work::Work::start();
        for mark in [
            "f'{", "{", "f'{{{a", "lambda ", "for ", "(", "'''", "\\", "f\"{f'{", "0x", "@a.", "match :",
        ] {
            of(&mark.repeat(50_000 / mark.len()), Kind::Keyword);
            of(&format!("f'''{}'''", mark.repeat(50_000 / mark.len())), Kind::Keyword);
        }
        start.under(8);
    }
}
