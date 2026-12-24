//! Every case searched at once: the entities, captures, notes and findings holding every word,
//! narrowed by kind and by case.

use gpui::{Context, Window, prelude::*};
use sokkel_gpui::{
    PageHeader, SearchChosen, SearchFacet, SearchHit, SearchResults, ShellPage, count_facets, filter_groups,
};
use tidevann_shared::Demo as _;

use crate::app::{Casework, Hand};
use crate::format::Clock;
use crate::search::{address, search};

pub fn draw(app: &mut Casework, hand: &Hand, window: &mut Window, cx: &mut Context<Casework>) -> ShellPage {
    if let Some(asked) = app.searched.take() {
        app.query.update(cx, |query, cx| {
            if query.value().trim() != asked {
                query.set_value(asked, window, cx);
            }
        });
    }
    let typed = app.query.read(cx).value();
    let groups = search(&app.desk, &typed, &Clock::read(cx));
    let facets = count_facets(&groups, [SearchFacet::new("case", "Case")], &app.chosen, "Found");
    let empty = match typed.trim() {
        "" => "Type a word to search every case.".to_owned(),
        words => format!("Nothing in any case holds \u{201c}{words}\u{201d}."),
    };
    let results = SearchResults::new("results", &app.query, filter_groups(&groups, &app.chosen))
        .facets(facets)
        .chosen(app.chosen.clone())
        .on_chosen_change(hand.hear(|app, chosen: &SearchChosen, _, _| app.chosen = chosen.clone()))
        .on_open(hand.hear(|app, hit: &SearchHit, _, _| app.go(&address(&hit.result.id))))
        .placeholder("Search every case")
        .empty(empty);
    let header = PageHeader::new("header", "Search")
        .description("Every case at once: entities, evidence, notes and findings holding all the words.");
    ShellPage::new().child(header).child(results)
}
