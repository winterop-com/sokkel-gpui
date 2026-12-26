//! HTML in the tags of the web's grammar: tags, their attributes and values, comments and the names of characters. The
//! content of a `script` or a `style` is in another language, so it has the color of the text.

use super::highlight::{CodeTag as Kind, Out};

pub(super) fn html(text: &str, out: &mut Out) {
    let bytes = text.as_bytes();
    let mut at = 0;
    while let Some(found) = text[at..].find(['<', '&']) {
        at += found;
        at = match (bytes[at], bytes.get(at + 1)) {
            (b'&', _) => entity(text, at, None, out),
            _ if text[at..].starts_with("<!--") => {
                let end = text[at + 4..].find("-->").map_or(text.len(), |end| at + 4 + end + 3);
                out.push(at, end, Kind::Comment);
                end
            }
            (_, Some(b'!')) => tag(text, at, at + 2, out),
            (_, Some(b'/')) if starts_name(bytes, at + 2) => tag(text, at, at + 2, out),
            _ if starts_name(bytes, at + 1) => {
                let end = tag(text, at, at + 1, out);
                match raw(&text[at + 1..end]) {
                    Some(name) if !text[..end].ends_with("/>") => closing(text, end, name),
                    _ => end,
                }
            }
            _ => at + 1,
        };
    }
}

fn starts_name(bytes: &[u8], at: usize) -> bool {
    bytes.get(at).is_some_and(u8::is_ascii_alphabetic)
}

/// The element a tag opens whose text is not HTML.
fn raw(tag: &str) -> Option<&'static str> {
    let end = tag.find(|c: char| !c.is_ascii_alphanumeric() && c != '-');
    let name = &tag[..end.unwrap_or(tag.len())];
    ["script", "style"]
        .into_iter()
        .find(|raw| name.eq_ignore_ascii_case(raw))
}

/// Where the tag that closes `name` begins.
fn closing(text: &str, from: usize, name: &str) -> usize {
    let mut at = from;
    while let Some(found) = text[at..].find("</") {
        at += found;
        let own = text.as_bytes().get(at + 2..at + 2 + name.len());
        if own.is_some_and(|own| own.eq_ignore_ascii_case(name.as_bytes())) {
            return at;
        }
        at += 2;
    }
    text.len()
}

/// `&amp;` or `&#38;` at `at`, its name in `ink`; a lone `&` is a letter as another.
fn entity(text: &str, at: usize, ink: Option<Kind>, out: &mut Out) -> usize {
    /// Longer than the longest name HTML gives.
    const LONGEST: usize = 40;
    let bytes = text.as_bytes();
    let name = bytes[at + 1..].iter().take(LONGEST);
    let end = at + 1 + name.take_while(|c| c.is_ascii_alphanumeric() || **c == b'#').count();
    if end == at + 1 || bytes.get(end) != Some(&b';') {
        out.push(at, at + 1, ink.unwrap_or(Kind::Literal));
        return at + 1;
    }
    out.push(at, at + 1, Kind::Punctuation);
    if let Some(ink) = ink {
        out.push(at + 1, end, ink);
    }
    out.push(end, end + 1, Kind::Punctuation);
    end + 1
}

fn is_blank(byte: u8) -> bool {
    byte.is_ascii_whitespace()
}

/// The tag that starts at `from`, its name at `name`, to after its `>`.
fn tag(text: &str, from: usize, name: usize, out: &mut Out) -> usize {
    let bytes = text.as_bytes();
    let until = |at: usize, ends: &dyn Fn(u8) -> bool| {
        let rest = bytes[at..].iter();
        at + rest.take_while(|byte| !ends(**byte)).count()
    };
    out.push(from, name, Kind::Punctuation);
    let ends = |byte: u8| is_blank(byte) || matches!(byte, b'>' | b'/' | b'<');
    let mut at = until(name, &ends);
    // an element of the app's own has a dash in its name
    let own = bytes[name..at].contains(&b'-');
    out.push(name, at, if own { Kind::Type } else { Kind::Tag });
    let mut value = false;
    while at < bytes.len() {
        at = match bytes[at] {
            byte if is_blank(byte) => at + 1,
            b'>' => {
                out.push(at, at + 1, Kind::Punctuation);
                return at + 1;
            }
            b'/' if !value => {
                let end = at + if bytes.get(at + 1) == Some(&b'>') { 2 } else { 1 };
                out.push(at, end, Kind::Punctuation);
                if end == at + 2 {
                    return end;
                }
                end
            }
            // the tag was never closed
            b'<' => return at,
            b'=' => {
                out.push(at, at + 1, Kind::Operator);
                value = true;
                at + 1
            }
            quote @ (b'"' | b'\'') => {
                let end = (until(at + 1, &|byte| byte == quote) + 1).min(bytes.len());
                quoted(text, at, end, out);
                value = false;
                end
            }
            _ if value => {
                let end = until(at, &|byte| is_blank(byte) || byte == b'>');
                out.push(at, end, Kind::String);
                value = false;
                end
            }
            _ => {
                let end = until(at + 1, &|byte| ends(byte) || byte == b'=');
                out.push(at, end, Kind::Attribute);
                end
            }
        };
    }
    at
}

fn quoted(text: &str, from: usize, to: usize, out: &mut Out) {
    let mut at = from;
    while let Some(found) = text[at..to].find('&') {
        out.push(at, at + found, Kind::String);
        at = entity(&text[..to], at + found, Some(Kind::String), out);
    }
    out.push(at, to, Kind::String);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CodeLanguage;
    use crate::widgets::chat::code::highlight::tokens;

    fn of(text: &str, kind: Kind) -> Vec<&str> {
        let found = tokens(CodeLanguage::Html, text);
        assert!(found.windows(2).all(|pair| pair[0].to <= pair[1].from), "{found:?}");
        let own = found.into_iter().filter(|token| token.kind == kind);
        own.map(|token| &text[token.from..token.to]).collect()
    }

    #[test]
    fn tags_attributes_and_values() {
        let text = "<!DOCTYPE html>\n<!-- a <b> -->\n<body class='wide' hidden data-count=3>\n  A < b\n  \
            <tide-chart lang=\"en\"/>\n</body>";
        assert_eq!(of(text, Kind::Tag), ["DOCTYPE", "body", "body"]);
        assert_eq!(of(text, Kind::Type), ["tide-chart"]);
        assert_eq!(
            of(text, Kind::Attribute),
            ["html", "class", "hidden", "data-count", "lang"]
        );
        assert_eq!(of(text, Kind::String), ["'wide'", "3", "\"en\""]);
        assert_eq!(of(text, Kind::Comment), ["<!-- a <b> -->"]);
        let marks = ["<!", ">", "<", ">", "<", "/>", "</", ">"];
        assert_eq!(of(text, Kind::Punctuation), marks);
    }

    #[test]
    fn characters_by_name_and_the_text_of_a_script() {
        let text = "<p title=\"a &amp; b\">Runs &amp; jobs & more</p><Script>if (a</b/) \"<p>\"</SCRIPT><p>";
        assert_eq!(of(text, Kind::String), ["\"a ", "amp", " b\""]);
        assert_eq!(of(text, Kind::Tag), ["p", "p", "Script", "SCRIPT", "p"]);
        assert_eq!(of(text, Kind::Literal), ["&"]);
    }

    #[test]
    fn broken_and_long_texts_are_read_in_time() {
        for text in [
            "<",
            "</",
            "<a",
            "<a b",
            "<a b=",
            "<a b='\u{e5}",
            "<\u{e5}>",
            "&",
            "<!",
            "<!--",
            "<script",
            "<a \u{e5}\u{2713}=1>",
        ] {
            of(text, Kind::Tag);
        }
        let start = crate::work::Work::start();
        for mark in [
            "<",
            "<a ",
            "&a",
            "<!--",
            "<script>",
            "</",
            "<a b='",
            "<a b=&",
            "<style></",
        ] {
            of(&mark.repeat(50_000 / mark.len()), Kind::Tag);
        }
        start.under(8);
    }
}
