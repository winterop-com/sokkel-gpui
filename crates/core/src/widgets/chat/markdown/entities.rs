//! The characters HTML's entities name: those writers of Markdown use, and any by its number.

use super::parse::foreign;

const NAMED: &[(&str, char)] = &[
    ("AElig", '\u{c6}'),
    ("Aring", '\u{c5}'),
    ("Auml", '\u{c4}'),
    ("Eacute", '\u{c9}'),
    ("Oslash", '\u{d8}'),
    ("Ouml", '\u{d6}'),
    ("Uuml", '\u{dc}'),
    ("aacute", '\u{e1}'),
    ("aelig", '\u{e6}'),
    ("agrave", '\u{e0}'),
    ("amp", '&'),
    ("apos", '\''),
    ("aring", '\u{e5}'),
    ("ast", '*'),
    ("auml", '\u{e4}'),
    ("bull", '\u{2022}'),
    ("ccedil", '\u{e7}'),
    ("cent", '\u{a2}'),
    ("copy", '\u{a9}'),
    ("darr", '\u{2193}'),
    ("deg", '\u{b0}'),
    ("divide", '\u{f7}'),
    ("eacute", '\u{e9}'),
    ("egrave", '\u{e8}'),
    ("emsp", '\u{2003}'),
    ("ensp", '\u{2002}'),
    ("euro", '\u{20ac}'),
    ("frac12", '\u{bd}'),
    ("ge", '\u{2265}'),
    ("gt", '>'),
    ("harr", '\u{2194}'),
    ("hellip", '\u{2026}'),
    ("iexcl", '\u{a1}'),
    ("infin", '\u{221e}'),
    ("iquest", '\u{bf}'),
    ("laquo", '\u{ab}'),
    ("larr", '\u{2190}'),
    ("ldquo", '\u{201c}'),
    ("le", '\u{2264}'),
    ("lowbar", '_'),
    ("lsquo", '\u{2018}'),
    ("lt", '<'),
    ("mdash", '\u{2014}'),
    ("micro", '\u{b5}'),
    ("middot", '\u{b7}'),
    ("minus", '\u{2212}'),
    ("nbsp", '\u{a0}'),
    ("ndash", '\u{2013}'),
    ("ne", '\u{2260}'),
    ("ntilde", '\u{f1}'),
    ("num", '#'),
    ("oslash", '\u{f8}'),
    ("ouml", '\u{f6}'),
    ("para", '\u{b6}'),
    ("plusmn", '\u{b1}'),
    ("pound", '\u{a3}'),
    ("quot", '"'),
    ("raquo", '\u{bb}'),
    ("rarr", '\u{2192}'),
    ("rdquo", '\u{201d}'),
    ("reg", '\u{ae}'),
    ("rsquo", '\u{2019}'),
    ("sect", '\u{a7}'),
    ("shy", '\u{ad}'),
    ("szlig", '\u{df}'),
    ("thinsp", '\u{2009}'),
    ("times", '\u{d7}'),
    ("trade", '\u{2122}'),
    ("uarr", '\u{2191}'),
    ("uuml", '\u{fc}'),
    ("vert", '|'),
    ("yen", '\u{a5}'),
    ("zwj", '\u{200d}'),
    ("zwnj", '\u{200c}'),
];

/// The character an entity at the start of `rest` names, `&lt;`, `&#60;` or `&#x3c;`, and how many
/// characters the entity takes, each of one byte.
pub(super) fn entity(rest: impl Iterator<Item = char>) -> Option<(char, usize)> {
    let mut rest = rest.take(12);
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
    let c = match name.strip_prefix('#') {
        Some(number) => {
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            let c = char::from_u32(code).filter(|c| *c != '\0').unwrap_or('\u{fffd}');
            // the reader's own marks are never the text's
            foreign(c.encode_utf8(&mut [0; 4])).chars().next()?
        }
        None => NAMED[NAMED.binary_search_by_key(&name.as_str(), |one| one.0).ok()?].1,
    };
    Some((c, name.len() + 2))
}

/// A text with its entities as the characters they name.
pub(super) fn decoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let (c, len) = entity(rest.chars()).unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[len..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entities_are_named_and_numbered() {
        assert!(NAMED.is_sorted_by_key(|one| one.0));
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
