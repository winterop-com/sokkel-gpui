//! Search across every case: the entities, the captures, the notes and the findings that hold every
//! word of a query, each result carrying the address it opens.

use gpui::SharedString;
use sokkel_gpui::{SearchGroup, SearchResult, icons, query_words};

use crate::desk::Desk;
use crate::format::Clock;
use crate::model::Content;

/// How many captures are listed at most.
const MOST: usize = 50;

/// How much of a text is shown around a word found in it.
const ROOM: usize = 100;

/// The line of a text around where a word first stands in it.
fn around(text: &str, word: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let at = flat.to_lowercase().find(word);
    let letters: Vec<char> = flat.chars().collect();
    let cut = |from: usize| letters.iter().skip(from).take(ROOM).collect::<String>();
    let Some(at) = at else { return cut(0) };
    let start = flat[..flat.floor_char_boundary(at)]
        .chars()
        .count()
        .saturating_sub(ROOM / 2);
    let before = if start > 0 { "…" } else { "" };
    let after = if start + ROOM < letters.len() { "…" } else { "" };
    format!("{before}{}{after}", cut(start).trim())
}

/// The address a result opens, from its id: `entities/harbor/silver-tern` opens that entity.
pub fn address(id: &str) -> String {
    let mut parts = id.splitn(3, '/');
    let (section, case) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let item = parts.next().unwrap_or("");
    format!("cases/{case}/{section}/{item}")
}

/// Every entity, capture, note and finding holding every word of `query`, grouped by kind.
pub fn search(desk: &Desk, query: &str, clock: &Clock) -> Vec<SearchGroup> {
    let words = query_words(query);
    let Some(first) = words.first() else {
        return Vec::new();
    };
    let holds = |texts: &[&str]| {
        let all = texts.join(" ").to_lowercase();
        words.iter().all(|word| all.contains(word))
    };
    let found = |section: &str, case: &SharedString, id: &str, title: &SharedString| {
        let name = desk.cases.get(case).map_or(case, |row| &row.name);
        SearchResult::new(format!("{section}/{case}/{id}"), title.clone()).facet("case", name.clone())
    };
    let entities = desk.entities.rows().iter().filter(|row| {
        let own = [row.name.as_ref(), row.summary.as_ref()];
        let facts = row.facts.iter().map(|(_, value)| value.as_ref());
        let all: Vec<_> = own
            .into_iter()
            .chain(row.tags.iter().map(AsRef::as_ref))
            .chain(facts)
            .collect();
        holds(&all)
    });
    let entities = entities.map(|row| {
        found("entities", &row.case, &row.id, &row.name)
            .detail(row.summary.clone())
            .meta(SharedString::from(row.kind.word()))
            .icon(row.kind.icon())
    });
    let captures = desk.captures.rows().iter().filter(|row| {
        let text = match &row.content {
            Content::Text(text) => text.as_ref(),
            _ => "",
        };
        let marks = row.marks.iter().filter_map(|mark| mark.label.as_deref());
        let all: Vec<_> = [row.name.as_ref(), row.hash.as_ref(), text]
            .into_iter()
            .chain(marks)
            .collect();
        holds(&all)
    });
    let captures = captures.take(MOST).map(|row| {
        let detail = match &row.content {
            Content::Text(text) => around(text, first),
            _ => format!("{}, {}", row.came_from(), clock.when(row.at)),
        };
        found("evidence", &row.case, &row.id, &row.name)
            .detail(SharedString::from(detail))
            .meta(SharedString::from(row.hash[..12].to_owned()))
            .icon(icons::FILE_SEARCH)
    });
    let notes = desk.notes.rows().iter().filter(|row| holds(&[&row.title, &row.body]));
    let notes = notes.map(|row| {
        found("notes", &row.case, &row.id, &row.title)
            .detail(SharedString::from(around(&row.body, first)))
            .meta(row.author.clone())
            .icon(icons::BOOK_OPEN_TEXT)
    });
    let findings = desk.findings.rows().iter().filter(|row| holds(&[&row.statement]));
    let findings = findings.map(|row| {
        let case = desk.cases.get(&row.case).map(|case| case.name.clone());
        found("report", &row.case, &row.id, &row.statement)
            .detail(case)
            .meta(row.author.clone())
            .icon(icons::SCALE)
    });
    let groups = [
        SearchGroup::new("entities", "Entities", entities),
        SearchGroup::new("evidence", "Evidence", captures),
        SearchGroup::new("notes", "Notes", notes),
        SearchGroup::new("findings", "Findings", findings),
    ];
    groups.into_iter().filter(|group| !group.results.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desk::tests::desk;
    use crate::format::tests::clock;

    fn found(query: &str) -> Vec<(String, usize, String, String)> {
        let groups = search(&desk(), query, &clock());
        let said = groups.iter().map(|group| {
            let first = &group.results[0];
            let detail = first.detail.clone().unwrap_or_default();
            (
                group.kind.to_string(),
                group.results.len(),
                first.id.to_string(),
                detail.to_string(),
            )
        });
        said.collect()
    }

    /// Against what the web finds in the same cases.
    #[test]
    fn every_word_is_held_by_each_result() {
        let all = found("silver tern");
        let counts: Vec<_> = all
            .iter()
            .map(|(kind, count, first, _)| (kind.as_str(), *count, first.as_str()))
            .collect();
        assert_eq!(
            counts,
            [
                ("entities", 4, "entities/harbor/silver-tern"),
                ("evidence", 2, "evidence/harbor/harbor-records-2"),
                ("notes", 2, "notes/harbor/harbor-ownership"),
                ("findings", 2, "report/harbor/finding-1"),
            ]
        );
        assert_eq!(
            all[1].3,
            "…LOT REQUEST GRANTED Published 2026-11-18 Subject: Silver Tern Callsign: V7TN3 The notice concerning…"
        );
        assert_eq!(all[3].3, "Reflagged tanker");
        assert_eq!(
            found("vessel").iter().map(|group| group.1).collect::<Vec<_>>(),
            [2, 16, 2, 1]
        );
        assert_eq!(found("OWNER 448210").len(), 1);
        assert!(found("  ").is_empty());
    }

    #[test]
    fn a_result_opens_where_it_stands() {
        assert_eq!(
            address("entities/harbor/silver-tern"),
            "cases/harbor/entities/silver-tern"
        );
        assert_eq!(address("report/larkspur/finding-5"), "cases/larkspur/report/finding-5");
    }
}
