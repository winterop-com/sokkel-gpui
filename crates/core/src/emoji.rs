//! The emoji a picker offers, as sokkel-ui's `emoji-data` keeps them: each with its English name,
//! keywords and group, from the list sokkel-ui carries (`data/emoji-en.json`, after
//! `emojibase-data`), and the search that ranks them.

use std::sync::OnceLock;

/// The groups the emoji are sorted into, in the order a picker shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EmojiGroup {
    Smileys,
    People,
    Animals,
    Food,
    Activities,
    Travel,
    Objects,
    Symbols,
    Flags,
}

impl EmojiGroup {
    pub const ALL: [EmojiGroup; 9] = [
        Self::Smileys,
        Self::People,
        Self::Animals,
        Self::Food,
        Self::Activities,
        Self::Travel,
        Self::Objects,
        Self::Symbols,
        Self::Flags,
    ];
}

/// One emoji of the full list: the character, its English name and keywords, and its group.
#[derive(Clone, Debug, PartialEq)]
pub struct EmojiItem {
    pub emoji: String,
    pub name: String,
    pub keywords: Vec<String>,
    pub group: EmojiGroup,
    /// The same emoji in the five skin tones, lightest first, where it takes one.
    pub tones: Vec<String>,
}

/// One emoji as the list holds it: the character, its name, its keywords, the index of its group,
/// the emoji version that brought it, and the same emoji in the five skin tones where it takes one.
#[derive(serde::Deserialize)]
struct Row(
    String,
    String,
    Vec<String>,
    usize,
    #[allow(dead_code)] f32,
    #[serde(default)] Option<Vec<String>>,
);

const DATA: &str = include_str!("../data/emoji-en.json");

/// Every emoji, in the picker's order; read once.
pub fn emoji_list() -> &'static [EmojiItem] {
    static LIST: OnceLock<Vec<EmojiItem>> = OnceLock::new();
    LIST.get_or_init(|| {
        let rows: Vec<Row> = serde_json::from_str(DATA).expect("the emoji list is valid");
        rows.into_iter()
            .filter_map(|Row(emoji, name, keywords, group, _, tones)| {
                let group = *EmojiGroup::ALL.get(group)?;
                Some(EmojiItem {
                    emoji,
                    name,
                    keywords,
                    group,
                    tones: tones.unwrap_or_default(),
                })
            })
            .collect()
    })
}

/// The emoji a query finds: every word of it in the name or a keyword; those named by it first,
/// then those with a word of their name being its first word, whose name starts with it, with a
/// word starting with it, with a keyword starting with it; shorter names first among equals.
pub fn search_emoji<'a>(list: &'a [EmojiItem], query: &str) -> Vec<&'a EmojiItem> {
    let query = query.trim().to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let Some(first) = words.first().copied() else {
        return Vec::new();
    };
    let mut scored: Vec<(&EmojiItem, u8)> = list
        .iter()
        .filter_map(|item| {
            let name = item.name.to_lowercase();
            let keywords: Vec<String> = item.keywords.iter().map(|keyword| keyword.to_lowercase()).collect();
            let found = words
                .iter()
                .all(|word| name.contains(word) || keywords.iter().any(|keyword| keyword.contains(word)));
            if !found {
                return None;
            }
            let parts: Vec<&str> = name.split([' ', ':', '-']).filter(|part| !part.is_empty()).collect();
            let score = if name == query {
                0
            } else if parts.contains(&first) {
                1
            } else if name.starts_with(first) {
                2
            } else if parts.iter().any(|part| part.starts_with(first)) {
                3
            } else if keywords.iter().any(|keyword| keyword.starts_with(first)) {
                4
            } else {
                5
            };
            Some((item, score))
        })
        .collect();
    scored.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.name.len().cmp(&b.0.name.len())));
    scored.into_iter().map(|(item, _)| item).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(emoji: &str, name: &str, keywords: &[&str]) -> EmojiItem {
        EmojiItem {
            emoji: emoji.into(),
            name: name.into(),
            keywords: keywords.iter().map(|k| (*k).into()).collect(),
            group: EmojiGroup::Smileys,
            tones: Vec::new(),
        }
    }

    #[test]
    fn the_named_come_first_then_shorter_names() {
        let list = vec![
            item("a", "smiling cat", &["cat"]),
            item("b", "cat", &["pet"]),
            item("c", "cat face", &["pet"]),
            item("d", "dog", &["pet", "catch"]),
        ];
        let found: Vec<&str> = search_emoji(&list, "cat").iter().map(|i| i.emoji.as_str()).collect();
        assert_eq!(found, ["b", "c", "a", "d"]);
        let both: Vec<&str> = search_emoji(&list, "cat pet")
            .iter()
            .map(|i| i.emoji.as_str())
            .collect();
        // "catch" holds "cat", as the web's includes finds it
        assert_eq!(both, ["b", "c", "d"]);
        assert!(search_emoji(&list, "  ").is_empty());
    }

    #[test]
    fn the_list_reads() {
        assert!(emoji_list().len() > 1000);
        assert!(emoji_list().iter().any(|item| item.tones.len() == 5));
    }
}
