//! The characters that HTML's entities name, and any character by its number.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::LazyLock;

use super::parse::foreign;

static NAMED: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
    let named = entities::ENTITIES.iter();
    named
        .filter_map(|one| Some((one.entity.strip_prefix('&')?.strip_suffix(';')?, one.characters)))
        .collect()
});

/// `&CounterClockwiseContourIntegral;`, the longest.
const LONGEST: usize = 33;

/// What an entity at the start of `rest` names, `&lt;`, `&#60;` or `&#x3c;`, and how many characters
/// the entity takes, each of one byte.
pub(super) fn entity(rest: impl Iterator<Item = char>) -> Option<(Cow<'static, str>, usize)> {
    let mut rest = rest.take(LONGEST);
    if rest.next() != Some('&') {
        return None;
    }
    let mut name = String::new();
    loop {
        match rest.next()? {
            ';' => break,
            c if c.is_ascii_alphanumeric() || c == '#' => name.push(c),
            _ => return None,
        }
    }
    let named = match name.strip_prefix('#') {
        Some(number) => {
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            let c = char::from_u32(code).filter(|c| *c != '\0').unwrap_or('\u{fffd}');
            // the reader's own marks are never the text's
            Cow::Owned(foreign(c.encode_utf8(&mut [0; 4])).into_owned())
        }
        None => Cow::Borrowed(*NAMED.get(name.as_str())?),
    };
    Some((named, name.len() + 2))
}

/// A text with its entities as the characters they name.
pub(super) fn decoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let (named, len) = entity(rest.chars()).unwrap_or(("&".into(), 1));
        out.push_str(&named);
        rest = &rest[len..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entities_are_named_and_numbered() {
        assert_eq!(NAMED.keys().map(|name| name.len() + 2).max(), Some(LONGEST));
        assert_eq!(
            decoded("&CounterClockwiseContourIntegral;&NotEqualTilde;"),
            "\u{2233}\u{2242}\u{338}"
        );
        assert_eq!(
            decoded("&lt;b&gt; &#229;pen &#xe5;pen &amp;lt;"),
            "<b> \u{e5}pen \u{e5}pen &lt;"
        );
        // cut nowhere inside a letter
        assert_eq!(
            decoded("& bl\u{e5}b\u{e6}r \u{e5}\u{e5}\u{e5}; &nope; &"),
            "& bl\u{e5}b\u{e6}r \u{e5}\u{e5}\u{e5}; &nope; &"
        );
        assert_eq!(decoded("&#xe001;&#0;&#xd800;"), "\u{fffd}\u{fffd}\u{fffd}");
    }
}
