//! Names in the order a reader looks for them, as the web's `localeCompare` puts them.

use std::cmp::Ordering;

/// The marks and spaces the collator orders before digits and letters, in its order; the
/// characters of one entry weigh the same.
const MARKS: &[&str] = &[
    "\t", "\n", "\u{b}", "\u{c}", "\r", "\u{85}", " ", "\u{a0}", "_", "-", "\u{2013}", "\u{2014}", ",", ";", ":", "!",
    "\u{a1}", "?", "\u{bf}", ".", "\u{2026}", "\u{b7}", "'", "\u{2018}", "\u{2019}", "\"", "\u{201c}", "\u{201d}",
    "\u{ab}", "\u{bb}", "(", ")", "[", "]", "{", "}", "\u{a7}", "\u{b6}", "@", "*", "/", "\\", "&", "#", "%",
    "\u{2022}", "`", "\u{b4}", "^", "\u{af}", "\u{a8}", "\u{b8}", "\u{b0}", "\u{a9}", "\u{ae}", "\u{2190}", "\u{2192}",
    "+", "\u{b1}", "\u{f7}", "\u{d7}", "<", "=", ">", "\u{ac}", "|", "\u{a6}", "~", "\u{2713}", "\u{a4}", "\u{a2}",
    "$", "\u{a3}", "\u{a5}", "\u{20ac}", "\u{2122}",
];

/// The Latin letters with a mark the collator reads as their plain letter first, each followed by
/// that letter.
const FOLDS: &str = "ÀaÁaÂaÃaÄaÅaÇcÈeÉeÊeËeÌiÍiÎiÏiÐdÑnÒoÓoÔoÕoÖoØoÙuÚuÛuÜuÝyàaáaâaãaäaåaçcèeéeêeëeìiíiîiïiðdñnòoóoôoõoöoøoùuúuûuüuýyÿyĀaāaĂaăaĄaąaĆcćcĈcĉcĊcċcČcčcĎdďdĐdđdĒeēeĔeĕeĖeėeĘeęeĚeěeĜgĝgĞgğgĠgġgĢgģgĤhĥhĦhħhĨiĩiĪiīiĬiĭiĮiįiİiĴjĵjĶkķkĹlĺlĻlļlĽlľlĿlŀlŁlłlŃnńnŅnņnŇnňnŌoōoŎoŏoŐoőoŔrŕrŖrŗrŘrřrŚsśsŜsŝsŞsşsŠsšsŢtţtŤtťtŨuũuŪuūuŬuŭuŮuůuŰuűuŲuųuŴwŵwŶyŷyŸyŹzźzŻzżzŽzžzſsƠoơoƯuưuǍaǎaǏiǐiǑoǒoǓuǔuǕuǖuǗuǘuǙuǚuǛuǜuǞaǟaǠaǡaǦgǧgǨkǩkǪoǫoǬoǭoǰjǴgǵgǸnǹnǺaǻaǾoǿoȀaȁaȂaȃaȄeȅeȆeȇeȈiȉiȊiȋiȌoȍoȎoȏoȐrȑrȒrȓrȔuȕuȖuȗuȘsșsȚtțtȞhȟhȦaȧaȨeȩeȪoȫoȬoȭoȮoȯoȰoȱoȲyȳy";

/// The plain letter a Latin letter with a mark is read as first, if it is one.
fn fold(c: char) -> Option<char> {
    let mut pairs = FOLDS.chars();
    while let (Some(marked), Some(plain)) = (pairs.next(), pairs.next()) {
        if marked == c {
            return Some(plain);
        }
    }
    None
}

/// One unit the collator weighs: a character, or with `numeric` a run of digits by its value.
#[derive(Debug)]
enum Unit {
    Char {
        /// The group (marks, other symbols, digits, letters) and the weight within it.
        primary: (u8, u32),
        /// Whether it carries a mark over its plain form.
        accent: bool,
        upper: bool,
    },
    /// A run of digits without its leading zeros.
    Number(String),
}

fn units(text: &str, numeric: bool) -> Vec<Unit> {
    let mut out: Vec<Unit> = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if ('\u{300}'..='\u{36f}').contains(&c) {
            // A combining mark weighs nothing alone and marks the character before it.
            if let Some(Unit::Char { accent, .. }) = out.last_mut() {
                *accent = true;
            }
            continue;
        }
        if c == '\u{ad}' || (c.is_control() && !matches!(c, '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | '\u{85}')) {
            continue;
        }
        if c.is_ascii_digit() {
            if numeric {
                let mut run = String::from(c);
                while let Some(&next) = chars.peek().filter(|next| next.is_ascii_digit()) {
                    run.push(next);
                    chars.next();
                }
                let value = run.trim_start_matches('0');
                out.push(Unit::Number(if value.is_empty() { "0" } else { value }.to_owned()));
            } else {
                out.push(Unit::Char {
                    primary: (3, c as u32),
                    accent: false,
                    upper: false,
                });
            }
            continue;
        }
        let mut buffer = [0; 4];
        let written: &str = c.encode_utf8(&mut buffer);
        if let Some(place) = MARKS.iter().position(|mark| mark.contains(written)) {
            out.push(Unit::Char {
                primary: (1, place as u32),
                accent: false,
                upper: false,
            });
            continue;
        }
        if c.is_alphabetic() {
            let upper = c.is_uppercase();
            let folded = fold(c);
            let (weight, accent) = match folded {
                Some(plain) => (plain as u32, true),
                None => {
                    let lower = c.to_lowercase().next().unwrap_or(c);
                    if lower.is_ascii_lowercase() {
                        (lower as u32, false)
                    } else {
                        (0x10000 + lower as u32, false)
                    }
                }
            };
            out.push(Unit::Char {
                primary: (4, weight),
                accent,
                upper,
            });
            continue;
        }
        out.push(Unit::Char {
            primary: (2, c as u32),
            accent: false,
            upper: false,
        });
    }
    out
}

/// Two texts in the order `localeCompare(b, 'en', { numeric })` gives them, as ICU's root order
/// has it for the characters the vault holds: spaces and marks, then digits (with `numeric` a run
/// of them by its value), then letters; a letter's mark after it, and lower case before upper.
pub fn locale_compare(a: &str, b: &str, numeric: bool) -> Ordering {
    let (left, right) = (units(a, numeric), units(b, numeric));
    let primary = |unit: &Unit| -> (u8, u32) {
        match unit {
            Unit::Char { primary, .. } => *primary,
            Unit::Number(_) => (3, 0),
        }
    };
    for (one, other) in left.iter().zip(&right) {
        let order = match (one, other) {
            (Unit::Number(x), Unit::Number(y)) => x.len().cmp(&y.len()).then_with(|| x.cmp(y)),
            _ => primary(one).cmp(&primary(other)),
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    let by_length = left.len().cmp(&right.len());
    if by_length != Ordering::Equal {
        return by_length;
    }
    let accents = |units: &[Unit]| -> Vec<bool> {
        units
            .iter()
            .map(|unit| matches!(unit, Unit::Char { accent: true, .. }))
            .collect()
    };
    let cases = |units: &[Unit]| -> Vec<bool> {
        units
            .iter()
            .map(|unit| matches!(unit, Unit::Char { upper: true, .. }))
            .collect()
    };
    accents(&left)
        .cmp(&accents(&right))
        .then_with(|| cases(&left).cmp(&cases(&right)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_sort_as_the_web_sorts_them() {
        let sorted = |numeric: bool| {
            let mut list = vec![
                "a",
                "A",
                "b",
                "B",
                "a-b",
                "a b",
                "ab",
                "a_b",
                "a:b",
                "a.b",
                "item 2",
                "item 10",
                "Item 2",
                "x9",
                "x10",
                "x09",
                "2026-11-05",
                "2026-11-17",
                "10",
                "9",
                "Zebra",
                "apple",
                "#tag",
                "(x)",
                "",
            ];
            list.sort_by(|a, b| locale_compare(a, b, numeric));
            list
        };
        assert_eq!(
            sorted(true),
            [
                "",
                "(x)",
                "#tag",
                "9",
                "10",
                "2026-11-05",
                "2026-11-17",
                "a",
                "A",
                "a b",
                "a_b",
                "a-b",
                "a:b",
                "a.b",
                "ab",
                "apple",
                "b",
                "B",
                "item 2",
                "Item 2",
                "item 10",
                "x9",
                "x09",
                "x10",
                "Zebra"
            ]
        );
        assert_eq!(
            sorted(false),
            [
                "",
                "(x)",
                "#tag",
                "10",
                "2026-11-05",
                "2026-11-17",
                "9",
                "a",
                "A",
                "a b",
                "a_b",
                "a-b",
                "a:b",
                "a.b",
                "ab",
                "apple",
                "b",
                "B",
                "item 10",
                "item 2",
                "Item 2",
                "x09",
                "x10",
                "x9",
                "Zebra"
            ]
        );
        assert_eq!(locale_compare("\u{e4}", "a", true), Ordering::Greater);
        assert_eq!(locale_compare("\u{e4}", "b", true), Ordering::Less);
        assert_eq!(locale_compare("\u{e9}", "e\u{301}", true), Ordering::Equal);
        assert_eq!(locale_compare("A1", "a01", true), Ordering::Greater);
    }
}
