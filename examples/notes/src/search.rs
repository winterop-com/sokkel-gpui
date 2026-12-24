//! The vault searched, as the web's Search page and its top bar search it.

use std::cmp::Reverse;

use sokkel_gpui::{
    SearchChosen, SearchFacet, SearchGroup, SearchResult, count_facets, filter_groups, literal_ranges, query_words,
};

use crate::vault::{Vault, line_around, note_icon};

/// Every note holding every word of a query, in its name or its text, in any case: those named by
/// it, then those that say it, each with the line it is said in, newest first.
fn found(vault: &Vault, query: &str) -> [SearchGroup; 2] {
    let words = query_words(query);
    let (mut named, mut said) = (Vec::new(), Vec::new());
    let mut newest: Vec<_> = vault.notes.iter().filter(|_| !words.is_empty()).collect();
    newest.sort_by_key(|note| Reverse(note.updated));
    for note in newest {
        let title = note.title.to_lowercase();
        let first = |word: &String| literal_ranges(&note.body, word).into_iter().next();
        let places: Vec<_> = words.iter().map(first).collect();
        let is_named = |word: &String| title.contains(word.as_str());
        if !words
            .iter()
            .zip(&places)
            .all(|(word, place)| place.is_some() || is_named(word))
        {
            continue;
        }
        let place = vault.place(note);
        let line = match places.into_iter().flatten().next() {
            Some(at) => line_around(&note.body, at.start, at.end, 110),
            None => place.clone(),
        };
        let result = SearchResult::new(note.id.clone(), note.title.clone())
            .detail(Some(line.into()))
            .meta(Some(place.clone().into()))
            .icon(note_icon(note))
            .facet("folder", place);
        if words.iter().all(is_named) {
            named.push(result);
        } else {
            said.push(result);
        }
    }
    [
        SearchGroup::new("names", "In the name", named),
        SearchGroup::new("text", "In the text", said),
    ]
}

/// What the search page shows: the groups narrowed by the choices, and the facets to choose by.
pub fn search_vault(vault: &Vault, query: &str, chosen: &SearchChosen) -> (Vec<SearchGroup>, Vec<SearchFacet>) {
    if query.trim().is_empty() {
        return (Vec::new(), Vec::new());
    }
    let groups = found(vault, query);
    let facets = count_facets(&groups, [SearchFacet::new("folder", "Folder")], chosen, "Found");
    (filter_groups(&groups, chosen), facets)
}

/// How many results of each kind the top bar's search lists before "see all".
const QUICK: usize = 6;

pub fn quick_search(vault: &Vault, query: &str) -> Vec<SearchGroup> {
    let mut groups = found(vault, query).to_vec();
    for group in &mut groups {
        group.results.truncate(QUICK);
    }
    groups.retain(|group| !group.results.is_empty());
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Backend;

    fn ids(group: &SearchGroup) -> Vec<&str> {
        group.results.iter().map(|result| result.id.as_ref()).collect()
    }

    fn vault() -> std::rc::Rc<Vault> {
        let now = 1_794_992_400_000;
        Backend::seeded(now, sokkel_gpui::Day::from_ymd(2026, 11, 18))
            .vault()
            .clone()
    }

    #[test]
    fn a_note_named_by_the_words_comes_before_one_that_says_them() {
        let (groups, facets) = search_vault(&vault(), "retry RUN", &SearchChosen::default());
        assert_eq!(groups[0].title, "In the name");
        assert_eq!(ids(&groups[0]), ["retry"]);
        assert!(groups[1].results.len() > 1);
        assert_eq!(facets[0].title, "Found");
        assert_eq!(facets[1].title, "Folder");
    }

    #[test]
    fn choices_narrow_what_is_found() {
        let vault = vault();
        let chosen = SearchChosen::default().toggled("folder", "Runbooks");
        let (groups, _) = search_vault(&vault, "the", &chosen);
        let found = groups.iter().flat_map(|group| &group.results);
        assert!(found.clone().count() > 0);
        assert!(
            found
                .into_iter()
                .all(|result| result.meta.as_deref() == Some("Runbooks"))
        );
        let (none, _) = search_vault(&vault, "  ", &SearchChosen::default());
        assert!(none.is_empty());
    }
}
