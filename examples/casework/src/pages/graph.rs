//! A case's entities and the links between them as a network, each entity a dot in its kind's color
//! and each link labeled with how it reads, along its arrow.

use std::collections::HashSet;

use gpui::{SharedString, div, prelude::*, px};
use sokkel_gpui::{ChipBar, PageHeader, ShellPage, col};
use sokkel_gpui_graph::{GraphOptioned as _, NetworkGraph, NetworkLink, NetworkNode};
use tidevann_shared::Demo as _;

use crate::app::{Casework, Hand};
use crate::desk::CaseView;
use crate::format::counted;
use crate::model::{Entity, EntityKind};

const ALL: &str = "all";

/// The confidence of a link no better than an even chance, drawn dashed.
const EVEN: usize = 2;

pub fn draw(app: &Casework, view: &CaseView, hand: &Hand) -> ShellPage {
    let kind = app.open.kind;
    let shown = view
        .entities
        .iter()
        .filter(|row| kind.is_none_or(|kind| row.kind == kind));
    let shown: Vec<&Entity> = shown.collect();
    let ids: HashSet<_> = shown.iter().map(|row| &row.id).collect();
    let links = view
        .links
        .iter()
        .filter(|link| ids.contains(&link.from) && ids.contains(&link.to));
    let links = links.map(|link| {
        let line = NetworkLink::new(link.from.clone(), link.to.clone())
            .label(link.relation.clone())
            .directed();
        if link.confidence <= EVEN { line.dashed() } else { line }
    });
    let links: Vec<_> = links.collect();
    let nodes = shown
        .iter()
        .map(|row| NetworkNode::new(row.id.clone(), row.name.clone()).group(row.kind.word()));

    let count = format!(
        "{}, {}",
        counted(shown.len(), "entity", "entities"),
        counted(links.len(), "link", "links")
    );
    let header = PageHeader::new("header", "Graph").count(count).description(
        "Each entity, colored by its kind, and how it links to the others, read along the arrows. A dashed link is no \
         better than an even chance. Point at an entity to light its links; press it to open it.",
    );
    let chips = [(ALL.to_owned(), "All".to_owned())];
    let chips = chips
        .into_iter()
        .chain(view.kinds().map(|kind| (kind.key(), kind.plural())));
    let chips = ChipBar::new("kinds", "Kind", chips, kind.map_or(ALL.to_owned(), EntityKind::key)).on_change(
        hand.hear(|app, to: &SharedString, _, _| {
            app.open.kind = EntityKind::ALL.into_iter().find(|kind| kind.key() == to.as_ref());
        }),
    );
    let case = view.row.id.clone();
    let graph = NetworkGraph::new("graph", nodes.collect::<Vec<_>>(), links)
        .label("The entities and their links")
        .on_select(hand.hear(move |app, id: &Option<SharedString>, _, _| {
            if let Some(id) = id {
                app.go(&format!("cases/{case}/entities/{id}"));
            }
        }));
    ShellPage::new().fill().child(header).child(
        col()
            .flex_1()
            .min_h_0()
            .gap(px(16.0))
            .child(chips)
            .child(div().flex().flex_col().flex_1().min_h(px(384.0)).child(graph)),
    )
}
