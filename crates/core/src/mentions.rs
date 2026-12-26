//! Mentions in the text of a message, after sokkel-ui's `lib/mentions`. A mention of a person is
//! `@` and their handle (`@ada`). All parts that show a text read mentions in the same way.

use gpui::SharedString;

/// A person that a text can mention.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MentionPerson {
    pub id: SharedString,
    /// The name on hover and in the suggestions: "Ada Berg".
    pub name: SharedString,
    /// The text after the `@`: letters, digits, `.`, `_` and `-`. Without a handle, it is the id.
    pub handle: Option<SharedString>,
    /// A second line in the suggestions, such as their role.
    pub detail: Option<SharedString>,
}

impl MentionPerson {
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            handle: None,
            detail: None,
        }
    }

    /// A second line in the suggestions, such as their role.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn handle(mut self, handle: impl Into<SharedString>) -> Self {
        self.handle = Some(handle.into());
        self
    }

    /// The handle for a mention of the person: their own handle, or their id.
    pub fn handle_of(&self) -> &str {
        self.handle.as_ref().unwrap_or(&self.id)
    }
}

/// A character a handle is made of: a letter with its marks, a digit, `.`, `_` or `-`.
pub(crate) fn handle_char(c: char) -> bool {
    use unicode_general_category::{GeneralCategory as G, get_general_category};
    c.is_alphanumeric()
        || "._-".contains(c)
        || matches!(
            get_general_category(c),
            G::NonspacingMark | G::SpacingMark | G::EnclosingMark
        )
}

/// Whether the character before an `@` lets it start a mention: the start, a space, or an opening
/// mark.
pub(crate) fn opens(before: Option<char>) -> bool {
    before.is_none_or(|c| c.is_whitespace() || "([{\"'\u{201c}\u{2018}".contains(c))
}

/// One mention in a text: the start of its `@` and the end of its handle, in characters, and the id
/// of the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentionSpan {
    pub start: usize,
    pub end: usize,
    pub id: SharedString,
}

/// The mention whose `@` stands at `at` in `chars`, if it names one of `people`: its handle read
/// in any case, a full stop or a dash after it not its own.
pub(crate) fn mention_at(chars: &[char], at: usize, people: &[MentionPerson]) -> Option<MentionSpan> {
    if chars.get(at) != Some(&'@') || !opens(at.checked_sub(1).map(|i| chars[i])) {
        return None;
    }
    let mut end = at + 1 + chars[at + 1..].iter().take_while(|c| handle_char(**c)).count();
    while end > at + 1 && "._-".contains(chars[end - 1]) {
        end -= 1;
    }
    let handle: String = chars[at + 1..end].iter().collect::<String>().to_lowercase();
    if handle.is_empty() {
        return None;
    }
    let person = people.iter().find(|p| p.handle_of().to_lowercase() == handle)?;
    Some(MentionSpan {
        start: at,
        end,
        id: person.id.clone(),
    })
}

/// All mentions of `people` in the text, in order.
pub fn mention_spans(text: &str, people: &[MentionPerson]) -> Vec<MentionSpan> {
    let chars: Vec<char> = text.chars().collect();
    let mut spans = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        match mention_at(&chars, i, people) {
            Some(span) => {
                i = span.end;
                spans.push(span);
            }
            None => i += 1,
        }
    }
    spans
}

/// The ids of the people that the text mentions, each one time, in the order of their first
/// mention.
pub fn mentions_in(text: &str, people: &[MentionPerson]) -> Vec<SharedString> {
    let mut ids: Vec<SharedString> = Vec::new();
    for span in mention_spans(text, people) {
        if !ids.contains(&span.id) {
            ids.push(span.id);
        }
    }
    ids
}

/// The longest handle a query reads before it gives up on the `@`.
const LONGEST: usize = 48;

/// The mention that the user types at `caret` (in characters), if there is one. The result is the
/// position of its `@` and the text between it and the caret. An `@` inside a word (an address)
/// does not start a mention.
pub fn mention_query(text: &str, caret: usize) -> Option<(usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    let caret = caret.min(chars.len());
    let mut index = caret;
    while index > 0 && caret - (index - 1) <= LONGEST + 1 {
        let c = chars[index - 1];
        if c == '@' {
            let at = index - 1;
            return opens(at.checked_sub(1).map(|i| chars[i])).then(|| (at, chars[at + 1..caret].iter().collect()));
        }
        if !handle_char(c) {
            return None;
        }
        index -= 1;
    }
    None
}

/// Replaces the mention from `start` to `caret` with `@handle` and a space, and gives the new text
/// and caret. The caret is after the space, in characters. There is no second space if one follows
/// already. If the caret is inside a handle, the full handle is replaced.
pub fn insert_mention(text: &str, start: usize, caret: usize, handle: &str) -> (String, usize) {
    let chars: Vec<char> = text.chars().collect();
    let start = start.min(chars.len());
    let mut end = caret.clamp(start, chars.len());
    while end < chars.len() && handle_char(chars[end]) {
        end += 1;
    }
    let after: String = chars[end..].iter().collect();
    let token = format!("@{handle}");
    let space = if after.starts_with(char::is_whitespace) {
        ""
    } else {
        " "
    };
    let before: String = chars[..start].iter().collect();
    let caret = start + token.chars().count() + 1;
    (format!("{before}{token}{space}{after}"), caret)
}

/// The people whose handle or name matches `query`, with a maximum of `limit`. A match at the start
/// of the handle or the name is first, then at the start of a later word, then in any place. An
/// empty query gives all people, up to the limit.
pub fn match_people(people: &[MentionPerson], query: &str, limit: usize) -> Vec<MentionPerson> {
    let wanted = query.trim().to_lowercase();
    let rank = |person: &MentionPerson| -> Option<usize> {
        let handle = person.handle_of().to_lowercase();
        let name = person.name.to_lowercase();
        if handle.starts_with(&wanted) || name.starts_with(&wanted) {
            Some(0)
        } else if name
            .split(|c: char| c.is_whitespace() || "._-".contains(c))
            .any(|word| word.starts_with(&wanted))
        {
            Some(1)
        } else if handle.contains(&wanted) || name.contains(&wanted) {
            Some(2)
        } else {
            None
        }
    };
    let mut ranked: Vec<(usize, usize, &MentionPerson)> = people
        .iter()
        .enumerate()
        .filter_map(|(index, person)| rank(person).map(|r| (r, index, person)))
        .collect();
    ranked.sort_by_key(|(rank, index, _)| (*rank, *index));
    ranked
        .into_iter()
        .take(limit)
        .map(|(_, _, person)| person.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn people() -> Vec<MentionPerson> {
        vec![
            MentionPerson::new("ada", "Ada Berg"),
            MentionPerson::new("u-7", "Grace Lind").handle("grace.l"),
        ]
    }

    #[test]
    fn mentions_are_read_as_sokkel_ui_reads_them() {
        let text = "@Ada and (@grace.l). Mail ada@example.org, ask @linus or @ada-";
        let spans = mention_spans(text, &people());
        let ids: Vec<&str> = spans.iter().map(|s| s.id.as_ref()).collect();
        // an address's @ and a handle naming no one start none; a full stop or dash after is not
        // the handle's own
        assert_eq!(ids, ["ada", "u-7", "ada"]);
        let words: Vec<String> = spans
            .iter()
            .map(|s| text.chars().skip(s.start).take(s.end - s.start).collect())
            .collect();
        assert_eq!(words, ["@Ada", "@grace.l", "@ada"]);
        assert_eq!(mentions_in(text, &people()), ["ada", "u-7"]);
    }

    #[test]
    fn a_query_insert_and_match_read_as_the_web_reads_them() {
        assert_eq!(mention_query("hi @ad", 6), Some((3, "ad".into())));
        assert_eq!(mention_query("mail@ad", 7), None);
        assert_eq!(mention_query("hi @ad x", 8), None);
        assert_eq!(insert_mention("hi @ad", 3, 6, "ada"), ("hi @ada ".into(), 8));
        // a handle the caret stands inside is replaced whole, and a space after is kept
        assert_eq!(insert_mention("@gr ok", 0, 2, "grace.l"), ("@grace.l ok".into(), 9));
        let found: Vec<SharedString> = match_people(&people(), "l", 8).into_iter().map(|p| p.id).collect();
        assert_eq!(found, ["u-7"]);
        assert_eq!(match_people(&people(), "", 1).len(), 1);
    }
}
