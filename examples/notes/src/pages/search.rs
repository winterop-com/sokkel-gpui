//! The vault searched in full: every note holding the words, with the line each says them in.

use gpui::{Context, IntoElement, Window, prelude::*};
use sokkel_gpui::{PageHeader, SearchChosen, SearchHit, SearchResults, ShellPage};

use crate::app::{Hand, Notes};
use crate::search::search_vault;

pub fn draw(app: &mut Notes, hand: &Hand, window: &mut Window, cx: &mut Context<Notes>) -> impl IntoElement + use<> {
    if let Some(asked) = app.asked.take() {
        app.query.update(cx, |query, cx| {
            if query.value().trim() != asked {
                query.set_value(asked, window, cx);
            }
        });
    }
    let typed = app.query.read(cx).value();
    let (groups, facets) = search_vault(app.vault(), &typed, &app.chosen);
    let empty = if typed.is_empty() {
        "Type a word to search every note.".to_owned()
    } else {
        format!("No note holds \u{201c}{typed}\u{201d}.")
    };
    let results = SearchResults::new("results", &app.query, groups)
        .facets(facets)
        .chosen(app.chosen.clone())
        .on_chosen_change(hand.hear(|app, chosen: &SearchChosen, _, _| app.chosen = chosen.clone()))
        .on_open(hand.hear(|app, hit: &SearchHit, _, _| app.open(&hit.result.id, None)))
        .placeholder("Search the vault")
        .empty(empty);
    ShellPage::new()
        .child(
            PageHeader::new("header", "Search")
                .description("Every note holding all the words, in its name or its text."),
        )
        .child(results)
}
