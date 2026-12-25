//! Discover: every show by category, and a search across the shows and their episodes. The address
//! holds both.

use gpui::{AnyElement, prelude::*, px};
use sokkel_gpui::{ChipBar, PageHeader, SearchField, Section, col, icons};

use crate::app::{Hand, Podcast};
use crate::catalog::{Category, Episode, SHOWS, Show};
use crate::discover::find;
use crate::parts::{EpisodeList, nothing, show_grid, small};

const ALL: &str = "all";

/// The most episodes a search lists.
const LISTED: usize = 30;

pub fn draw(app: &Podcast, hand: &Hand) -> Vec<AnyElement> {
    let podcasts = &app.podcasts;
    let chosen = Category::from_id(app.category());
    let typed = app.frame.path.get(2).cloned().unwrap_or_default();
    let words = typed.clone();
    let chips = [(ALL, "All")]
        .into_iter()
        .chain(Category::ALL.map(|category| (category.id(), category.label())));
    let chips = ChipBar::new("categories", "Categories", chips, chosen.map_or(ALL, Category::id))
        .on_change(hand.hear(move |app: &mut Podcast, to: &gpui::SharedString, _, _| app.discover(to, &words)));
    let search = SearchField::new(&app.query).placeholder("Search shows and episodes");
    let header =
        PageHeader::new("header", "Discover").description("Shows about the sea, the land and the work in between.");
    let mut page = vec![
        header.into_any_element(),
        col().gap(px(12.0)).child(search).child(chips).into_any_element(),
    ];

    let searching = !typed.is_empty();
    let (mut shows, mut episodes): (Vec<&Show>, Vec<&Episode>) = match searching {
        true => find(&typed, |id| podcasts.is_out(id)),
        false => (SHOWS.iter().collect(), Vec::new()),
    };
    if let Some(category) = chosen {
        shows.retain(|show| show.category == category);
        episodes.retain(|episode| episode.of().category == category);
    }
    if searching && shows.is_empty() && episodes.is_empty() {
        let within = chosen.map_or(String::new(), |category| format!("in {} ", category.label()));
        let clear = small("clear-search", "Clear the search");
        let nothing = nothing(
            icons::SEARCH_X,
            "Nothing found",
            format!("No show or episode {within}mentions \u{201c}{typed}\u{201d}."),
            Some(clear.on_click(hand.press(|app, _, _| app.discover(ALL, "")))),
        );
        page.push(nothing.into_any_element());
        return page;
    }
    if !shows.is_empty() {
        let title = match chosen {
            _ if searching => "Shows",
            Some(category) => category.label(),
            None => "All shows",
        };
        let grid = show_grid(app, shows, "Shows", hand);
        page.push(Section::new("shows-found", title).child(grid).into_any_element());
    }
    if !episodes.is_empty() {
        let section = Section::new("episodes-found", "Episodes")
            .flush()
            .meta(episodes.len().to_string());
        episodes.truncate(LISTED);
        let list = EpisodeList::plain(episodes).draw("episodes", app, hand);
        page.push(section.child(list).into_any_element());
    }
    page
}
