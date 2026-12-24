//! The vault as a network of its notes and their links, or the notes around the one open.

use std::collections::{BTreeMap, HashMap, HashSet};

use gpui::{Context, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    KindColor, MarkdownNote, PageHeader, Segment, Segmented, ShellPage, SwitchField, TextExt, TextRole, Toolbar, col,
    dot, row, tokens,
};
use sokkel_gpui_graph::{GraphOptioned as _, NetworkGraph, NetworkLayout, NetworkLink, NetworkNode};

use crate::app::{Hand, Notes};
use crate::model::{Folder, Note, Order};
use crate::vault::{Vault, folders_in};

/// How many links away from the open note "around" goes.
const NEAR: usize = 2;

/// The room the two switches over the graph take.
const SWITCHES: f32 = 356.0;

/// What the id of a note not made yet begins with.
const MISSING: &str = "missing:";

/// The folder at the top of the vault a note sits under, which colors it.
fn top_folder<'a>(vault: &'a Vault, note: &Note) -> Option<&'a Folder> {
    let mut at = vault.folder(note.folder.as_deref()?)?;
    for _ in 0..32 {
        let Some(parent) = at.parent.as_deref().and_then(|parent| vault.folder(parent)) else {
            break;
        };
        at = parent;
    }
    Some(at)
}

/// The notes within `depth` links of one note, either way.
fn around(vault: &Vault, id: &str, depth: usize) -> HashSet<String> {
    let mut near = HashSet::from([id.to_owned()]);
    for _ in 0..depth {
        let mut next = near.clone();
        for note in &vault.notes {
            for to in vault
                .links(&note.id)
                .iter()
                .filter_map(|link| vault.resolve(&link.target))
            {
                if near.contains(&note.id) {
                    next.insert(to.id.clone());
                }
                if near.contains(&to.id) {
                    next.insert(note.id.clone());
                }
            }
        }
        near = next;
    }
    near
}

struct Network {
    nodes: Vec<NetworkNode>,
    links: Vec<NetworkLink>,
    /// The names of the notes linked to and not made yet, by their dots' ids.
    ghosts: BTreeMap<String, String>,
}

/// The dots and links to draw: all the notes, or those `near` one; those with no link and those not
/// made yet as asked.
fn network(
    vault: &Vault,
    near: Option<&HashSet<String>>,
    orphans: bool,
    missing: bool,
    colors: &HashMap<&str, KindColor>,
) -> Network {
    let shows = |id: &String| near.is_none_or(|near| near.contains(id));
    let mut links = Vec::new();
    let mut ghosts = BTreeMap::new();
    let mut linked = HashSet::new();
    for note in vault.notes.iter().filter(|note| shows(&note.id)) {
        for link in vault.links(&note.id) {
            let to = match vault.resolve(&link.target) {
                Some(to) if shows(&to.id) && to.id != note.id => to.id.clone(),
                None if missing => {
                    let id = format!("{MISSING}{}", link.target.to_lowercase());
                    ghosts.insert(id.clone(), link.target.clone());
                    id
                }
                _ => continue,
            };
            links.push(NetworkLink::new(note.id.clone(), to.clone()));
            linked.extend([note.id.clone(), to]);
        }
    }
    let notes = vault
        .notes
        .iter()
        .filter(|note| shows(&note.id) && (orphans || linked.contains(&note.id)));
    let dots = notes.map(|note| {
        let dot = NetworkNode::new(note.id.clone(), note.title.clone());
        match top_folder(vault, note).and_then(|top| colors.get(top.id.as_str())) {
            Some(color) => dot.color(*color),
            None => dot,
        }
    });
    let faint = ghosts
        .iter()
        .map(|(id, name)| NetworkNode::new(id.clone(), name.clone()).faint());
    Network {
        nodes: dots.chain(faint).collect(),
        links,
        ghosts,
    }
}

pub fn draw(app: &Notes, hand: &Hand, window: &mut Window, cx: &mut Context<Notes>) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let vault = app.vault();
    let prefs = &app.backend.prefs;
    let current = prefs.active.clone().filter(|id| vault.note(id).is_some());
    let near = current
        .as_ref()
        .filter(|_| app.around)
        .map(|id| around(vault, id, NEAR));
    let tops = folders_in(vault, None, Order::Name);
    let colors: HashMap<&str, KindColor> = tops
        .iter()
        .zip(KindColor::ALL.into_iter().cycle())
        .map(|(folder, color)| (folder.id.as_str(), color))
        .collect();
    let Network { nodes, links, ghosts } = network(vault, near.as_ref(), prefs.orphans, app.missing, &colors);

    let header = PageHeader::new("header", "Graph")
        .count(format!("{} notes, {} links", nodes.len(), links.len()))
        .description(
            "Each dot a note, colored by its folder, larger the more it links; point at one to see its neighbors, \
             drag it to pull them along, press it to open it.",
        );
    let mut near_choice = Segment::new("around", "Around the open note").disabled(current.is_none());
    if current.is_none() {
        near_choice = near_choice.hint("Open a note first.");
    }
    let scope = Segmented::new("scope", "Show", [Segment::new("vault", "Whole vault"), near_choice])
        .value(SharedString::from(if near.is_some() { "around" } else { "vault" }))
        .on_change(hand.hear(|app, to: &SharedString, _, _| app.around = to == "around"));
    let orphans = SwitchField::new("orphans", "Notes with no link")
        .checked(prefs.orphans)
        .on_change(hand.hear(|app, on: &bool, _, _| app.backend.prefs.orphans = *on));
    let missing = SwitchField::new("missing", "Notes not made yet")
        .checked(app.missing)
        .on_change(hand.hear(|app, on: &bool, _, _| app.missing = *on));
    let switches = row()
        .gap(px(16.0))
        .child(div().flex_none().child(orphans))
        .child(div().flex_none().child(missing));
    let bar = Toolbar::new("bar", []).lead(switches, px(SWITCHES)).end(scope);

    let graph = NetworkGraph::new("graph", nodes, links)
        .layout(NetworkLayout::Force)
        .current(current.map(SharedString::from))
        .label("The notes and their links")
        .empty_words("No note to show.")
        .on_select(hand.hear(move |app, id: &Option<SharedString>, window, cx| {
            let Some(id) = id else { return };
            match ghosts.get(id.as_ref()) {
                Some(name) => {
                    let link = MarkdownNote {
                        note: name.clone().into(),
                        heading: None,
                    };
                    app.follow(&link, None, window, cx);
                }
                None => app.open(id, None),
            }
        }));

    let quiet = t.color("muted-foreground");
    let named = tops
        .iter()
        .map(|folder| (colors[folder.id.as_str()].fill(&t), folder.name.clone()));
    let legend = named.chain([
        (quiet, "At the top".to_owned()),
        (quiet.opacity(0.5), "Not made yet".to_owned()),
    ]);
    let legend = legend.map(|(color, name)| row().gap(px(4.0)).child(dot(px(8.0), color)).child(name));
    ShellPage::new().fill().child(header).child(bar).child(
        col()
            .flex_1()
            .min_h_0()
            .gap(px(12.0))
            .child(div().flex().flex_col().flex_1().min_h(px(320.0)).child(graph))
            .child(
                row()
                    .flex_wrap()
                    .gap_x(px(20.0))
                    .gap_y(px(4.0))
                    .text_role(&t, TextRole::Xs)
                    .text_color(quiet)
                    .children(legend),
            ),
    )
}
