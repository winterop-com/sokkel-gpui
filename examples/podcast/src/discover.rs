//! What a search finds: every word of it somewhere in a show's or an episode's own words.

use crate::catalog::{Episode, SHOWS, Show, episodes};

/// Whether every word of `query` is in one of `texts`.
pub fn matches(query: &str, texts: &[&str]) -> bool {
    let texts = texts.join(" ").to_lowercase();
    query.to_lowercase().split_whitespace().all(|word| texts.contains(word))
}

/// The shows and the episodes that are out a query finds.
pub fn find(query: &str, is_out: impl Fn(&str) -> bool) -> (Vec<&'static Show>, Vec<&'static Episode>) {
    let show = |show: &&Show| {
        let hosts = show.host_names().join(" ");
        matches(query, &[show.title, show.blurb, &hosts, show.category.label()])
    };
    let episode = |episode: &&Episode| {
        let texts = [episode.title, episode.summary, episode.place, episode.of().title];
        is_out(&episode.id) && matches(query, &[&texts[..], episode.chapters].concat())
    };
    (
        SHOWS.iter().filter(show).collect(),
        episodes().iter().filter(episode).collect(),
    )
}
