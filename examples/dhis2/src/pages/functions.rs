//! Every function and program variable the latest server knows, with the version each came in and
//! whether the running version knows it.

use gpui::{App, IntoElement, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{Badge, Cell, Chip, Column, KindColor, PageHeader, SearchField, ShellPage, StackPlace, Table, row};

use super::indicators::{filter, lets};
use crate::app::{Hand, Listing, Workbench};
use crate::data::evaluate::evaluated;
use crate::data::program::rule_context;
use crate::data::versions::{LATEST, VERSIONS, Version, added, names_of};
use crate::ui::count;

/// A name the latest version knows.
struct Name {
    key: SharedString,
    name: SharedString,
    kind: &'static str,
    /// Known to program rules alone.
    rule: bool,
    since: SharedString,
    known: bool,
    evaluated: bool,
}

fn names(version: Version) -> Vec<Name> {
    let (all, known) = (names_of(LATEST), names_of(version));
    let since = |name: &str| match added(name) {
        Some(version) => SharedString::from(version),
        None => format!("{} or before", VERSIONS[0]).into(),
    };
    let tried = rule_context(version).evaluated_variables;
    let functions = all.functions.iter().map(|name| Name {
        key: format!("f:{name}").into(),
        name: SharedString::from(*name),
        kind: "function",
        rule: name.starts_with("d2:"),
        since: since(name),
        known: known.functions.contains(name),
        evaluated: evaluated(name).is_some(),
    });
    let variables = all.variables.iter().map(|name| Name {
        key: format!("v:{name}").into(),
        name: format!("V{{{name}}}").into(),
        kind: "variable",
        rule: true,
        since: since(name),
        known: known.variables.contains(name),
        evaluated: tried.contains(name),
    });
    functions.chain(variables).collect()
}

fn known(one: &Name) -> &'static str {
    if one.known { "known" } else { "unknown" }
}

fn columns(version: Version) -> Vec<Column<Name>> {
    vec![
        Column::new("name", "Name", |one: &Name| Cell::code(one.name.clone()))
            .share(px(192.0), 1.4)
            .sort(|one: &Name| one.name.clone()),
        Column::new("kind", "Kind", |one: &Name| Cell::text(one.kind))
            .width(px(112.0))
            .sort(|one: &Name| one.kind),
        Column::new("languages", "Language", |one: &Name| {
            let (label, kind) = if one.rule {
                ("dhis2-rule", KindColor::Pink)
            } else {
                ("both", KindColor::Teal)
            };
            let id = SharedString::from(format!("language-{}", one.key));
            Cell::element(Badge::new(id, label).kind(kind))
        })
        .width(px(160.0))
        .sort(|one: &Name| if one.rule { "rule" } else { "both" }),
        Column::new("since", "Since", |one: &Name| Cell::text(one.since.clone()))
            .width(px(144.0))
            .sort(|one: &Name| one.since.clone()),
        Column::drawn("known", format!("On {version}"), |one: &Name, _, cx| {
            let state = if one.known { "valid" } else { "invalid" };
            Cell::element(Chip::status(one.key.clone(), state, cx).label(known(one)))
        })
        .width(px(128.0))
        .sort(|one: &Name| usize::from(one.known))
        .stack(StackPlace::End),
        Column::new("evaluated", "Run here", |one: &Name| match one.evaluated {
            true => Cell::text("yes"),
            false => Cell::text("no").muted(),
        })
        .width(px(112.0))
        .sort(|one: &Name| usize::from(one.evaluated)),
    ]
}

pub fn draw(app: &Workbench, listing: &Listing, hand: &Hand, _: &mut Window, cx: &App) -> impl IntoElement + use<> {
    let version = app.version;
    let names = names(version);
    let missing = names.iter().filter(|one| !one.known).count();
    let asked = listing.search.read(cx).value().trim().to_lowercase();
    let [kinds, states] = &listing.filters;
    let shown = names
        .into_iter()
        .filter(|one| one.name.to_lowercase().contains(&asked) && lets(kinds, one.kind) && lets(states, known(one)));
    let shown: Vec<Name> = shown.collect();
    let header = PageHeader::new("header", "Functions").description(format!(
        "The names DHIS2's expression languages know, as the server lists them. Switching the version hands the \
         editors another list: on {version}, {} of the latest are read as plain names and checked as unknown. \"Run \
         here\" says which the workbench's own evaluator runs.",
        count(missing, "name")
    ));
    let kinds = [("function", "function"), ("variable", "variable")];
    let states = [("known", "known"), ("unknown", "unknown")];
    let chips = row()
        .flex_wrap()
        .gap(px(8.0))
        .child(filter(0, "Kind", kinds, listing, hand))
        .child(filter(1, format!("On {version}"), states, listing, hand));
    let table = Table::new(
        "names",
        "Functions",
        shown,
        |one: &Name| one.key.clone(),
        columns(version),
    )
    .named(|one: &Name| one.name.clone())
    .search(SearchField::new(&listing.search).placeholder("Search"))
    .toolbar(chips)
    .min_width(px(768.0))
    .empty("No name matches the search and the filters.")
    .fill();
    ShellPage::new()
        .fill()
        .child(header)
        .child(div().flex_1().min_h_0().child(table))
}
