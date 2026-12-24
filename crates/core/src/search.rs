//! What a search finds, in groups by kind, and how its results are narrowed and counted by facet:
//! the shapes [`crate::Search`] and [`crate::SearchResults`] draw.

use std::rc::Rc;

use gpui::{AnyElement, App, IntoElement, SharedString, Window};

use crate::Icon;

type Artwork = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// One thing a search found: a job, a person, a file.
#[derive(Clone)]
pub struct SearchResult {
    pub id: SharedString,
    pub title: SharedString,
    /// The line under the title: where it lives, what it is.
    pub detail: Option<SharedString>,
    /// A quiet fact at the row's end, such as a state or a time.
    pub meta: Option<SharedString>,
    pub icon: Option<Icon>,
    /// Its value for each of the app's facets, by the facet's id.
    pub facets: Vec<(SharedString, SharedString)>,
    pub(crate) artwork: Option<Artwork>,
    pub(crate) round: bool,
}

impl SearchResult {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            detail: None,
            meta: None,
            icon: None,
            facets: Vec::new(),
            artwork: None,
            round: false,
        }
    }

    pub fn detail(mut self, detail: impl Into<Option<SharedString>>) -> Self {
        self.detail = detail.into();
        self
    }

    pub fn meta(mut self, meta: impl Into<Option<SharedString>>) -> Self {
        self.meta = meta.into();
        self
    }

    pub fn icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// A picture in the icon's place, which fills the tile it is given.
    pub fn artwork<E: IntoElement>(mut self, draw: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        self.artwork = Some(Rc::new(move |window, cx| draw(window, cx).into_any_element()));
        self
    }

    /// Its picture is round, as a person's is.
    pub fn round(mut self) -> Self {
        self.round = true;
        self
    }

    /// Its value for one of the app's facets.
    pub fn facet(mut self, facet: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        self.facets.push((facet.into(), value.into()));
        self
    }

    fn value_of(&self, facet: &str) -> Option<&SharedString> {
        self.facets.iter().find(|(id, _)| id == facet).map(|(_, value)| value)
    }
}

/// The results of one kind, under that kind's heading.
#[derive(Clone)]
pub struct SearchGroup {
    /// The kind's key, which the kind facet filters by.
    pub kind: SharedString,
    pub title: SharedString,
    pub results: Vec<SearchResult>,
    /// How many of this kind match in all, when more match than are listed.
    pub total: Option<usize>,
}

impl SearchGroup {
    pub fn new(
        kind: impl Into<SharedString>,
        title: impl Into<SharedString>,
        results: impl IntoIterator<Item = SearchResult>,
    ) -> Self {
        Self {
            kind: kind.into(),
            title: title.into(),
            results: results.into_iter().collect(),
            total: None,
        }
    }

    pub fn total(mut self, total: impl Into<Option<usize>>) -> Self {
        self.total = total.into();
        self
    }

    pub(crate) fn all(&self) -> usize {
        self.total.unwrap_or(self.results.len())
    }
}

/// A result somebody chose, and the kind it was listed under.
#[derive(Clone)]
pub struct SearchHit {
    pub kind: SharedString,
    pub result: SearchResult,
}

/// One value of a facet and how many results carry it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchFacetValue {
    pub value: SharedString,
    pub label: SharedString,
    pub count: usize,
}

/// What results are filtered by: their kind, or one of the app's facets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchFacet {
    pub id: SharedString,
    pub title: SharedString,
    pub values: Vec<SearchFacetValue>,
}

impl SearchFacet {
    /// A facet of the app's before anything is counted; [`count_facets`] fills it.
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            values: Vec::new(),
        }
    }
}

/// The facet made of the groups themselves, a value for each kind.
pub const KIND_FACET: &str = "kind";

/// The values chosen in each facet. A facet with none chosen keeps every result.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchChosen(Vec<(SharedString, SharedString)>);

impl SearchChosen {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn has(&self, facet: &str, value: &str) -> bool {
        self.0.iter().any(|(f, v)| f == facet && v == value)
    }

    /// With one value of one facet turned on, or off.
    pub fn toggled(mut self, facet: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        let pair = (facet.into(), value.into());
        match self.0.iter().position(|held| *held == pair) {
            Some(at) => {
                self.0.remove(at);
            }
            None => self.0.push(pair),
        }
        self
    }

    fn keeps(&self, kind: &str, result: &SearchResult, skip: Option<&str>) -> bool {
        self.0.iter().all(|(facet, _)| {
            if Some(facet.as_ref()) == skip {
                return true;
            }
            let value = if facet == KIND_FACET {
                Some(kind)
            } else {
                result.value_of(facet).map(SharedString::as_ref)
            };
            value.is_some_and(|value| self.has(facet, value))
        })
    }
}

/// The groups narrowed to the results the chosen values keep, without those left empty.
pub fn filter_groups(groups: &[SearchGroup], chosen: &SearchChosen) -> Vec<SearchGroup> {
    let mut kept: Vec<SearchGroup> = groups.to_vec();
    if !chosen.is_empty() {
        for group in &mut kept {
            let kind = group.kind.clone();
            group.results.retain(|result| chosen.keeps(&kind, result, None));
            group.total = Some(group.results.len());
        }
    }
    kept.retain(|group| !group.results.is_empty());
    kept
}

/// The facets with their values counted over results held here: the kind, called `kind_title`,
/// then each of `facets`. A value is counted under what is chosen in the other facets, so its count
/// says what choosing it would show.
pub fn count_facets(
    groups: &[SearchGroup],
    facets: impl IntoIterator<Item = SearchFacet>,
    chosen: &SearchChosen,
    kind_title: impl Into<SharedString>,
) -> Vec<SearchFacet> {
    let mut kinds = SearchFacet::new(KIND_FACET, kind_title);
    kinds.values = groups
        .iter()
        .map(|group| SearchFacetValue {
            value: group.kind.clone(),
            label: group.title.clone(),
            count: group
                .results
                .iter()
                .filter(|result| chosen.keeps(&group.kind, result, Some(KIND_FACET)))
                .count(),
        })
        .collect();
    let mut out = vec![kinds];
    for mut facet in facets {
        for group in groups {
            for result in &group.results {
                let Some(value) = result.value_of(&facet.id) else {
                    continue;
                };
                if !chosen.keeps(&group.kind, result, Some(facet.id.as_ref())) {
                    continue;
                }
                match facet.values.iter_mut().find(|held| held.value == *value) {
                    Some(held) => held.count += 1,
                    None => facet.values.push(SearchFacetValue {
                        value: value.clone(),
                        label: value.clone(),
                        count: 1,
                    }),
                }
            }
        }
        facet
            .values
            .sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.value.cmp(&b.value)));
        out.push(facet);
    }
    out
}

/// The words of a query in lower case, each once; a word inside another is left out.
pub fn query_words(query: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for word in query.to_lowercase().split_whitespace() {
        if !words.iter().any(|held| held == word) {
            words.push(word.to_owned());
        }
    }
    let all = words.clone();
    words.retain(|word| !all.iter().any(|other| other != word && other.contains(word.as_str())));
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn groups() -> Vec<SearchGroup> {
        vec![
            SearchGroup::new(
                "jobs",
                "Jobs",
                [
                    SearchResult::new("export", "Nightly export").facet("project", "harbor"),
                    SearchResult::new("import", "Import orders").facet("project", "atlas"),
                    SearchResult::new("tides", "Tide tables").facet("project", "harbor"),
                ],
            )
            .total(12),
            SearchGroup::new("people", "People", [SearchResult::new("ada", "Ada")]),
            SearchGroup::new("files", "Files", []),
        ]
    }

    fn counts(facet: &SearchFacet) -> Vec<(&str, usize)> {
        facet.values.iter().map(|v| (v.value.as_ref(), v.count)).collect()
    }

    #[test]
    fn a_query_is_its_words_each_once() {
        assert_eq!(query_words("  Harbor plan harbor "), ["harbor", "plan"]);
        assert_eq!(query_words("har harbor"), ["harbor"]);
        assert_eq!(query_words("BLÅBÆR"), ["blåbær"]);
        assert!(query_words("  ").is_empty());
    }

    #[test]
    fn chosen_values_narrow_the_groups() {
        let all = filter_groups(&groups(), &SearchChosen::default());
        assert_eq!(all.len(), 2, "an empty group is dropped");
        assert_eq!(all[0].total, Some(12));
        let harbor = SearchChosen::default().toggled("project", "harbor");
        let kept = filter_groups(&groups(), &harbor);
        assert_eq!(kept.len(), 1, "a result without the facet is dropped");
        assert_eq!((kept[0].results.len(), kept[0].total), (2, Some(2)));
        let both = harbor.clone().toggled("project", "atlas");
        assert_eq!(filter_groups(&groups(), &both)[0].results.len(), 3);
        assert_eq!(harbor.toggled("project", "harbor"), SearchChosen::default());
    }

    #[test]
    fn a_value_is_counted_under_the_other_facets() {
        let ask = || [SearchFacet::new("project", "Project")];
        let none = count_facets(&groups(), ask(), &SearchChosen::default(), "Kind");
        assert_eq!(counts(&none[0]), [("jobs", 3), ("people", 1), ("files", 0)]);
        assert_eq!(counts(&none[1]), [("harbor", 2), ("atlas", 1)]);
        let atlas = SearchChosen::default().toggled("project", "atlas");
        let one = count_facets(&groups(), ask(), &atlas, "Kind");
        assert_eq!(counts(&one[0]), [("jobs", 1), ("people", 0), ("files", 0)]);
        assert_eq!(
            counts(&one[1]),
            [("harbor", 2), ("atlas", 1)],
            "its own choice does not count"
        );
    }
}
