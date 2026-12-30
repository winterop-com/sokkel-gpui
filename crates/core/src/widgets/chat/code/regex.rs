//! JavaScript's regular expressions, for the `pattern` of a schema and the regexp of the find bar. The `regex` crate
//! does the match. Its time increases only with the length of the text, so a pattern from outside cannot block the app.
//! A look-around or a back-reference is not possible in that engine, so such a pattern is not read.
//!
//! This is public as `sokkel_gpui::regex`. An app can use it to test a value as the web tests it with a `RegExp`, such
//! as for FHIRPath's `matches`.

use std::fmt::Write as _;
use std::time::{Duration, Instant};

/// A compiled pattern.
#[derive(Debug, Clone)]
pub struct Regex {
    inner: ::regex::Regex,
    /// About how many places in the pattern a letter is tried at.
    weight: usize,
}

/// The most a compiled pattern may take, enough for `^.{1,4000}$`.
const SIZE: usize = 10_000_000;
/// The most groups within each other.
const NESTED: usize = 100;
/// The most work one search may be: the pattern's weight for each byte of the text.
const WORK: usize = 200_000_000;
/// The longest a search for every match goes on; one match's search is short, their sum is not.
const SEARCH: Duration = Duration::from_millis(200);

impl Regex {
    /// The pattern compiled, or `None` for one this engine does not read.
    pub fn new(pattern: &str, ignore_case: bool) -> Option<Self> {
        Self::compiled(pattern, ignore_case, false)
    }

    /// The pattern with `^` and `$` at the ends of each line.
    pub(crate) fn lines(pattern: &str, ignore_case: bool) -> Option<Self> {
        Self::compiled(pattern, ignore_case, true)
    }

    /// The text itself as a pattern.
    pub(crate) fn literal(text: &str, ignore_case: bool) -> Option<Self> {
        Self::build(&::regex::escape(text), ignore_case, text.len())
    }

    fn compiled(pattern: &str, ignore_case: bool, lines: bool) -> Option<Self> {
        let (pattern, weight) = Reader::new(pattern, lines).read()?;
        Self::build(&pattern, ignore_case, weight)
    }

    fn build(pattern: &str, ignore_case: bool, weight: usize) -> Option<Self> {
        let inner = ::regex::RegexBuilder::new(pattern)
            .case_insensitive(ignore_case)
            .size_limit(SIZE)
            .build()
            .ok()?;
        Some(Self { inner, weight })
    }

    fn too_much(&self, text: &str) -> bool {
        self.weight.saturating_mul(text.len()) > WORK
    }

    /// Whether the pattern matches anywhere in `text`; `None` when telling would take too long.
    pub fn is_match(&self, text: &str) -> Option<bool> {
        (!self.too_much(text)).then(|| self.inner.is_match(text))
    }

    /// Every match in `text` that takes at least one character, as byte ranges, leftmost first; those
    /// found in time where there is much to search.
    pub fn find_all(&self, text: &str) -> Vec<(usize, usize)> {
        if self.too_much(text) {
            return Vec::new();
        }
        let until = Instant::now() + SEARCH;
        self.inner
            .find_iter(text)
            .take_while(|_| Instant::now() < until)
            .filter(|found| !found.is_empty())
            .map(|found| (found.start(), found.end()))
            .collect()
    }

    /// What `template` puts in place of the match at a range: `$1` and `$<name>` its groups, `$&` the
    /// match and `$$` a dollar.
    pub(crate) fn expand(&self, text: &str, (from, to): (usize, usize), template: &str) -> String {
        let groups = self.inner.captures_at(text, from);
        let groups = groups.filter(|groups| groups.get(0).is_some_and(|all| (all.start(), all.end()) == (from, to)));
        let group = |at: usize| groups.as_ref()?.get(at).map_or(Some(""), |group| Some(group.as_str()));
        let mut out = String::new();
        let mut rest = template;
        while let Some(at) = rest.find('$') {
            out.push_str(&rest[..at]);
            rest = &rest[at + 1..];
            let digits = rest.bytes().take(2).take_while(u8::is_ascii_digit).count();
            // `$12` is group 12 where there is one, else group 1 and a 2
            let numbered = (1..=digits).rev().find_map(|len| {
                let at: usize = rest[..len].parse().ok()?;
                (at > 0 && at < self.inner.captures_len()).then_some((at, len))
            });
            if let Some((at, len)) = numbered {
                out.push_str(group(at).unwrap_or_default());
                rest = &rest[len..];
            } else if let Some(after) = rest.strip_prefix('$') {
                out.push('$');
                rest = after;
            } else if let Some(after) = rest.strip_prefix('&') {
                out.push_str(&text[from..to]);
                rest = after;
            } else if let Some((name, after)) = rest.strip_prefix('<').and_then(|rest| rest.split_once('>'))
                && self.inner.capture_names().flatten().any(|known| known == name)
            {
                let named = groups.as_ref().and_then(|groups| groups.name(name));
                out.push_str(named.map_or("", |group| group.as_str()));
                rest = after;
            } else {
                out.push('$');
            }
        }
        out.push_str(rest);
        out
    }
}

/// JavaScript's white space and line ends.
const SPACE: &str = r"\t-\r \x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}\x{feff}";

/// A pattern written anew as the engine reads one, in one pass and without recursion. What stands
/// for itself is written as its code, so nothing in it means something else there.
struct Reader {
    from: Vec<char>,
    at: usize,
    lines: bool,
    out: String,
    /// The weight of what stands before each open group.
    groups: Vec<usize>,
    weight: usize,
    /// The weight of what a quantifier here repeats, none where there is nothing to repeat.
    last: Option<usize>,
}

/// One member of a class: a character, or a set such as `\d`.
enum Member {
    One(char),
    Set(String),
}

impl Reader {
    fn new(pattern: &str, lines: bool) -> Self {
        Self {
            from: pattern.chars().collect(),
            at: 0,
            lines,
            out: String::with_capacity(pattern.len() * 2),
            groups: Vec::new(),
            weight: 0,
            last: None,
        }
    }

    fn peek(&self) -> Option<char> {
        self.from.get(self.at).copied()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += 1;
        Some(c)
    }

    fn eat(&mut self, words: &str) -> bool {
        let found = words
            .chars()
            .enumerate()
            .all(|(i, c)| self.from.get(self.at + i) == Some(&c));
        if found {
            self.at += words.chars().count();
        }
        found
    }

    fn atom(&mut self, words: &str) {
        self.out.push_str(words);
        self.weight = self.weight.saturating_add(1);
        self.last = Some(1);
    }

    fn place(&mut self, words: &str) {
        self.out.push_str(words);
        self.last = None;
    }

    fn read(mut self) -> Option<(String, usize)> {
        while let Some(c) = self.next() {
            match c {
                '^' => self.place(if self.lines { "(?mR:^)" } else { "^" }),
                '$' => self.place(if self.lines { "(?mR:$)" } else { "$" }),
                '|' => self.place("|"),
                '.' => self.atom(r"[^\n\r\x{2028}\x{2029}]"),
                '(' => self.open()?,
                ')' => {
                    let before = self.groups.pop()?;
                    let inner = self.weight.max(1);
                    self.weight = before.saturating_add(inner);
                    self.out.push(')');
                    self.last = Some(inner);
                }
                '[' => self.class()?,
                '*' | '+' | '?' => self.quantity(&c.to_string(), 2)?,
                '{' => match self.counts() {
                    Some((words, most)) => self.quantity(&words, most)?,
                    None => self.atom(&one('{')),
                },
                '\\' => self.escape()?,
                c => self.atom(&one(c)),
            }
        }
        self.groups.is_empty().then_some((self.out, self.weight.max(1)))
    }

    fn open(&mut self) -> Option<()> {
        if self.groups.len() == NESTED {
            return None;
        }
        self.groups.push(std::mem::take(&mut self.weight));
        self.last = None;
        if self.eat("?:") {
            self.out.push_str("(?:");
        } else if self.eat("?<") {
            // a name; `=` and `!` start a look-behind
            let name: String = self.from[self.at..].iter().take_while(|c| **c != '>').collect();
            if name.is_empty() || name.starts_with(['=', '!']) {
                return None;
            }
            self.at += name.chars().count();
            self.next()?;
            let _ = write!(self.out, "(?<{name}>");
        } else if self.peek() == Some('?') {
            return None;
        } else {
            self.out.push('(');
        }
        Some(())
    }

    /// `{2}`, `{2,}` or `{2,5}` after its brace, and the most it repeats; none for a brace that
    /// stands for itself.
    fn counts(&mut self) -> Option<(String, usize)> {
        let end = self.from[self.at..].iter().take(24).position(|c| *c == '}')?;
        let inner: String = self.from[self.at..self.at + end].iter().collect();
        let (least, most) = inner.split_once(',').unwrap_or((&inner, &inner));
        let number = |text: &str| (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())).then_some(());
        number(least)?;
        if !most.is_empty() {
            number(most)?;
        }
        let count = |text: &str| text.parse::<usize>().unwrap_or(usize::MAX);
        let times = if most.is_empty() {
            count(least).saturating_add(1)
        } else {
            count(most)
        };
        self.at += end + 1;
        Some((format!("{{{inner}}}"), times))
    }

    fn quantity(&mut self, words: &str, most: usize) -> Option<()> {
        let repeated = self.last.take()?;
        let more = repeated.saturating_mul(most.saturating_sub(1));
        self.weight = self.weight.saturating_add(more);
        self.out.push_str(words);
        if self.eat("?") {
            self.out.push('?');
        }
        Some(())
    }

    fn escape(&mut self) -> Option<()> {
        match self.peek()? {
            'b' => {
                self.at += 1;
                self.place(r"(?-u:\b)");
            }
            'B' => {
                self.at += 1;
                self.place(r"(?-u:\B)");
            }
            '1'..='9' | 'k' => return None,
            _ => match self.escaped()? {
                Member::One(c) => self.atom(&one(c)),
                Member::Set(set) => self.atom(&set),
            },
        }
        Some(())
    }

    /// What an escape stands for, inside a class or out of one.
    fn escaped(&mut self) -> Option<Member> {
        let c = self.next()?;
        Some(Member::One(match c {
            'd' => return Some(Member::Set("[0-9]".into())),
            'D' => return Some(Member::Set("[^0-9]".into())),
            'w' => return Some(Member::Set("[0-9A-Za-z_]".into())),
            'W' => return Some(Member::Set("[^0-9A-Za-z_]".into())),
            's' => return Some(Member::Set(format!("[{SPACE}]"))),
            'S' => return Some(Member::Set(format!("[^{SPACE}]"))),
            'p' | 'P' if self.eat("{") => {
                let name: String = self.from[self.at..].iter().take_while(|c| **c != '}').collect();
                self.at += name.chars().count();
                self.next()?;
                let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '=';
                if name.is_empty() || !name.chars().all(plain) {
                    return None;
                }
                return Some(Member::Set(format!("\\{c}{{{name}}}")));
            }
            't' => '\t',
            'n' => '\n',
            'r' => '\r',
            'f' => '\u{c}',
            'v' => '\u{b}',
            '0' => '\0',
            'c' => match self.peek() {
                Some(letter) if letter.is_ascii_alphabetic() => {
                    self.at += 1;
                    char::from(letter as u8 % 32)
                }
                _ => return None,
            },
            'x' => match self.hex(2) {
                Some(code) => char::from_u32(code)?,
                None => 'x',
            },
            'u' if self.eat("{") => {
                let digits: String = self.from[self.at..].iter().take_while(|c| **c != '}').collect();
                self.at += digits.chars().count();
                self.next()?;
                char::from_u32(u32::from_str_radix(&digits, 16).ok()?)?
            }
            'u' => match self.hex(4) {
                Some(high @ 0xd800..0xdc00) if self.eat("\\u") => {
                    let low = self.hex(4).filter(|low| (0xdc00..0xe000).contains(low))?;
                    char::from_u32(0x10000 + ((high - 0xd800) << 10) + (low - 0xdc00))?
                }
                Some(code) => char::from_u32(code)?,
                None => 'u',
            },
            c => c,
        }))
    }

    fn hex(&mut self, digits: usize) -> Option<u32> {
        let text: String = self.from.get(self.at..self.at + digits)?.iter().collect();
        let plain = text.bytes().all(|b| b.is_ascii_hexdigit());
        let code = u32::from_str_radix(&text, 16).ok().filter(|_| plain)?;
        self.at += digits;
        Some(code)
    }

    /// A class after its `[`. An empty one matches nothing, `[^]` everything.
    fn class(&mut self) -> Option<()> {
        let negated = self.eat("^");
        if self.eat("]") {
            self.atom(if negated {
                r"[\x{0}-\x{10FFFF}]"
            } else {
                r"[^\x{0}-\x{10FFFF}]"
            });
            return Some(());
        }
        let mut out = String::from(if negated { "[^" } else { "[" });
        loop {
            match self.member()? {
                None => break,
                Some(Member::Set(set)) => out.push_str(&set),
                Some(Member::One(from)) => {
                    let ranged = self.peek() == Some('-') && self.from.get(self.at + 1).is_some_and(|c| *c != ']');
                    out.push_str(&one(from));
                    if !ranged {
                        continue;
                    }
                    self.at += 1;
                    match self.member()?? {
                        Member::One(to) if to < from => return None,
                        Member::One(to) => {
                            out.push('-');
                            out.push_str(&one(to));
                        }
                        // `[a-\d]`: the dash stands for itself
                        Member::Set(set) => {
                            out.push_str(&one('-'));
                            out.push_str(&set);
                        }
                    }
                }
            }
        }
        out.push(']');
        self.atom(&out);
        Some(())
    }

    /// The next member of a class, none at its end; `None` around it for a class never closed.
    fn member(&mut self) -> Option<Option<Member>> {
        Some(Some(match self.next()? {
            ']' => return Some(None),
            '\\' if self.eat("b") => Member::One('\u{8}'),
            '\\' if self.eat("-") => Member::One('-'),
            '\\' => self.escaped()?,
            c => Member::One(c),
        }))
    }
}

fn one(c: char) -> String {
    format!("\\x{{{:x}}}", u32::from(c))
}

#[cfg(test)]
mod tests {

    use super::Regex;

    fn test(pattern: &str, text: &str) -> bool {
        Regex::new(pattern, false).and_then(|r| r.is_match(text)).unwrap()
    }

    #[test]
    fn the_studio_s_patterns_read_as_javascript_reads_them() {
        assert!(test("^[a-z][a-z0-9-]*$", "nightly-export"));
        assert!(!test("^[a-z][a-z0-9-]*$", "Nightly"));
        assert!(test("^\\S+( \\S+){4}$", "0 2 * * *"));
        assert!(!test("^\\S+( \\S+){4}$", "0 2 * *"));
        assert!(test("^[0-9]+(s|m|h)$", "10m"));
        assert!(!test("^[0-9]+(s|m|h)$", "10d"));
        assert!(test("^https://", "https://example.org"));
        assert!(test("a.*?b", "xxaxxbyy"));
    }

    #[test]
    fn ecmascript_s_own_spellings_are_read() {
        assert!(test(r"^\p{L}+$", "Årsrapport"));
        assert!(!test(r"^\P{L}+$", "Å"));
        assert!(test(r"^(?<year>\d{4})-(?:\d\d)$", "2026-07"));
        assert!(test(r"^\u{1f600}\ud83d\ude00$", "\u{1f600}\u{1f600}"));
        assert!(test("^[^]$", "\n") && !test("[]", "a"));
        assert!(test(r"^[\w.-]+$", "sync_inventory.v-2"));
        assert!(test(r"^[a-\d]+$", "a-7"));
        assert!(test("a{,2}", "a{,2}") && test("^{x}$", "{x}"));
        assert!(test("^[&&[~~]+$", "&[~"));
        // `\d` and `\w` are ASCII, `\s` is not
        assert!(!test(r"\d", "\u{663}") && !test(r"\w", "å") && test(r"\s", "\u{a0}"));
        assert!(!test("^.$", "\u{2028}"));
        for unread in [
            r"(?=a)",
            r"(?<!a)b",
            r"(a)\1",
            r"(?<a>b)\k<a>",
            "a**",
            "(",
            ")",
            "[a",
            "[b-a]",
            "a{99999}{99999}",
        ] {
            assert!(Regex::new(unread, false).is_none(), "{unread}");
        }
    }

    #[test]
    fn a_long_text_and_a_hostile_pattern_take_no_stack_and_little_time() {
        assert!(test(r"^[\s\S]*$", &"a".repeat(200_000)));
        let began = crate::work::Work::start();
        assert!(!test("(a+)+$", &format!("{}b", "a".repeat(60_000))));
        assert!(Regex::new(&"(".repeat(100_000), false).is_none());
        assert!(Regex::new(&format!("{}a{}", "(".repeat(5_000), ")".repeat(5_000)), false).is_none());
        let heavy = Regex::new("(?:a{0,900}b{0,900}){9}$", false);
        assert!(heavy.is_none_or(|r| r.is_match(&"a".repeat(1_000_000)).is_none()));
        Regex::new(".*[^A-Z]|[A-Z]", false)
            .unwrap()
            .find_all(&"A".repeat(200_000));
        began.under(5);
    }

    #[test]
    fn find_all_gives_byte_ranges() {
        let r = Regex::new("o+", true).unwrap();
        assert_eq!(r.find_all("fOo bar oo"), vec![(1, 3), (8, 10)]);
        assert_eq!(Regex::literal("ÅR", true).unwrap().find_all("x år"), vec![(2, 5)]);
    }

    #[test]
    fn a_line_mode_ends_at_each_line() {
        let r = Regex::lines("^b.*$", false).unwrap();
        assert_eq!(r.find_all("a\r\nbc\r\nb"), vec![(3, 5), (7, 8)]);
    }

    #[test]
    fn a_replacement_names_its_groups() {
        let r = Regex::new(r"(?<job>\w+)-(\w+)", false).unwrap();
        let text = "run nightly-export";
        let found = r.find_all(text)[0];
        assert_eq!(
            r.expand(text, found, "$2_$1 $& $<job> $$ $9 $20"),
            "export_nightly nightly-export nightly $ $9 export0"
        );
    }
}
