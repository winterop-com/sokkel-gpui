//! A case's entities, narrowed by kind; a row opens its panel beside the list.

use gpui::{SharedString, prelude::*, px};
use sokkel_gpui::{
    Button, Cell, Column, PageHeader, Rating, ShellPage, Sort, StackPlace, Table, Tabs, TagChips, col, icons, row,
    tokens,
};
use tidevann_shared::Demo as _;

use super::{quiet_icon, strong, two_lines};
use crate::app::{Casework, Hand};
use crate::desk::{CaseView, EntityLine};
use crate::dialogs::Asked;
use crate::model::EntityKind;

const ALL: &str = "all";

fn columns() -> [Column<EntityLine>; 6] {
    [
        Column::drawn("name", "Name", |line: &EntityLine, window, cx| {
            let t = tokens(window, cx);
            let icon = quiet_icon(line.row.kind.icon(), &t);
            let words = two_lines(strong(&line.row.name, &t), line.row.summary.clone(), &t);
            Cell::element(row().min_w_0().gap(px(8.0)).child(icon).child(words))
        })
        .share(px(224.0), 2.0)
        .always()
        .free_title()
        .sort(|line| line.row.name.clone()),
        Column::new("kind", "Kind", |line: &EntityLine| line.row.kind.word())
            .width(px(120.0))
            .stack(StackPlace::Secondary)
            .sort(|line| line.row.kind.word()),
        Column::drawn("confidence", "Confidence", |line: &EntityLine, _, _| {
            let stars = line.row.confidence as f64;
            Cell::element(Rating::new("confidence", "Confidence").value(stars).small())
        })
        .width(px(112.0))
        .stack(StackPlace::None)
        .sort(|line| line.row.confidence as f64),
        Column::drawn("tags", "Tags", |line: &EntityLine, _, _| {
            Cell::element(TagChips::new("tags", line.row.tags.iter().cloned()).most(2))
        })
        .share(px(128.0), 1.0)
        .stack(StackPlace::None),
        Column::new("links", "Links", |line: &EntityLine| line.links.to_string())
            .width(px(72.0))
            .end()
            .stack(StackPlace::None)
            .sort(|line| line.links as f64),
        Column::new("evidence", "Evidence", |line: &EntityLine| line.captures.to_string())
            .width(px(88.0))
            .end()
            .stack(StackPlace::Secondary)
            .sort(|line| line.captures as f64),
    ]
}

pub fn draw(app: &Casework, view: &CaseView, shown: Option<SharedString>, hand: &Hand) -> ShellPage {
    let id = view.row.id.clone();
    let new = Button::new("new", "New").icon(icons::PLUS).on_click(hand.press({
        let id = id.clone();
        move |app, window, cx| app.asked = Some(Asked::entity(&id, window, cx))
    }));
    let header = PageHeader::new("header", "Entities")
        .count(view.entities.len().to_string())
        .description(
            "The public organizations, vessels, aircraft, sites, domains, documents and accounts the case looks at.",
        )
        .action(new);
    let count = |kind: EntityKind| view.entities.iter().filter(|row| row.kind == kind).count();
    let kinds = view
        .kinds()
        .map(|kind| (kind.key(), format!("{} {}", kind.plural(), count(kind))));
    let tabs = [(ALL.to_owned(), format!("All {}", view.entities.len()))]
        .into_iter()
        .chain(kinds);
    let kind = app.open.kind;
    let tabs = Tabs::new("kinds", "Kind", tabs, kind.map_or(ALL.to_owned(), EntityKind::key)).on_change(hand.hear(
        |app, to: &SharedString, _, _| {
            app.open.kind = EntityKind::ALL.into_iter().find(|kind| kind.key() == to.as_ref());
        },
    ));
    let table = Table::new(
        "entities",
        "Entities",
        view.lines(kind),
        |line| line.row.id.clone(),
        columns(),
    )
    .named(|line| line.row.name.clone())
    .auto_rows()
    .on_open(hand.hear(move |app, line: &EntityLine, _, _| app.go(&format!("cases/{id}/entities/{}", line.row.id))))
    .opened(shown)
    .search_by(|line| {
        let row = &line.row;
        let facts: Vec<_> = row.facts.iter().map(|(_, value)| value.as_ref()).collect();
        format!(
            "{} {} {} {}",
            row.name,
            row.summary,
            row.tags.join(" "),
            facts.join(" ")
        )
    })
    .default_sort(Sort::up("name"))
    .empty("No entity of this kind.");
    ShellPage::new()
        .child(header)
        .child(col().gap(px(8.0)).child(tabs).child(table))
}
