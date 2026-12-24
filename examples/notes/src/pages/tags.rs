//! Every tag with how many notes carry it, or one tag's notes.

use gpui::{Context, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    BarItem, BarList, Cell, Column, PageHeader, Section, ShellPage, Sort, StackPlace, Table, icons, tokens,
};
use tidevann_shared::Demo as _;

use super::list::{Named, changed, counted, listing};
use crate::app::{Hand, Notes};

#[derive(Clone)]
struct Tagged {
    tag: SharedString,
    notes: usize,
    /// When a note under it last changed.
    latest: i64,
}

/// How many tags stand in "Most used".
const MOST: usize = 8;

pub fn draw(app: &Notes, hand: &Hand, window: &mut Window, cx: &mut Context<Notes>) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let vault = app.vault();
    let rows: Vec<Tagged> = vault
        .tags()
        .iter()
        .map(|(tag, notes)| Tagged {
            tag: tag.clone().into(),
            notes: notes.len(),
            latest: notes
                .iter()
                .filter_map(|id| vault.note(id))
                .map(|note| note.updated)
                .max()
                .unwrap_or(0),
        })
        .collect();
    let header = PageHeader::new("header", "Tags")
        .count(format!("{} tags", rows.len()))
        .description("Write # and a word in a note to tag it.");

    let mut used: Vec<&Tagged> = rows.iter().collect();
    used.sort_by_key(|row| std::cmp::Reverse(row.notes));
    let bars = used
        .iter()
        .take(MOST)
        .map(|row| BarItem::new(format!("#{}", row.tag), row.notes as f64));
    let most = used.first().map_or(1, |row| row.notes);
    let bars = BarList::new("used", "Tags by how many notes carry them", bars)
        .max(most as f64)
        .format(|notes| notes.to_string());

    let columns = [
        Column::new("tag", "Tag", |row: &Tagged| {
            Cell::element(Named(icons::HASH, row.tag.clone())).strong()
        })
        .share(px(192.0), 1.0)
        .sort(|row| row.tag.clone()),
        Column::new("notes", "Notes", |row: &Tagged| row.notes.to_string())
            .width(px(96.0))
            .end()
            .sort(|row| row.notes as f64),
        Column::new("latest", "Last used", |row: &Tagged| changed(&row.tag, row.latest))
            .width(px(136.0))
            .stack(StackPlace::Secondary)
            .sort(|row| row.latest as f64),
    ];
    let table = Table::new("tags", "Tags", rows, |row: &Tagged| row.tag.clone(), columns)
        .list()
        .compact()
        .min_width(None)
        .default_sort(Sort::down("notes"))
        .on_open(hand.hear(|app, row: &Tagged, _, _| app.go(&format!("tags/{}", row.tag))))
        .chevron()
        .search_by(|row| format!("#{}", row.tag))
        .search_words("Filter")
        .empty("No tag is named like that.");

    let beside = window.viewport_size().width >= t.length("breakpoint-lg");
    let used = Section::new("most-used", "Most used").child(bars);
    let page = div()
        .flex()
        .gap(t.density("section-gap"))
        .when(!beside, |page| page.flex_col())
        .when(beside, |page| page.items_start())
        .child(div().min_w_0().when(beside, |list| list.flex_1()).child(table))
        .child(div().when(beside, |used| used.flex_none().w(px(320.0))).child(used));
    ShellPage::new().child(header).child(page)
}

pub fn one(app: &Notes, tag: &str, hand: &Hand) -> impl IntoElement + use<> {
    let vault = app.vault();
    let notes: Vec<_> = vault.tagged(tag).iter().filter_map(|id| vault.note(id)).collect();
    let back = hand.press(|app, _, _| app.go("tags"));
    let header = PageHeader::new("header", format!("#{tag}"))
        .count(counted(notes.len()))
        .on_back(back)
        .description("The notes that carry this tag.");
    let table = listing(vault, notes, false, hand).empty(format!("No note carries #{tag} now."));
    ShellPage::new().child(header).child(table)
}
