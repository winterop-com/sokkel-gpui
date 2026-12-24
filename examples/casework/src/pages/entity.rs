//! An entity beside the list: what is known of it, how sure, its tags, its links, the evidence about
//! it and the notes that name it.

use gpui::{App, Context, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::wiki_links::wiki_links_in;
use sokkel_gpui::{
    Button, Cell, Column, ControlSize, DescriptionList, Fact, InlineEdit, PaneTab, PanelSection, Rating, RowAction,
    SidePanel, StackPlace, Table, TagsField, TextExt, TextRole, Tokens, col, icons, row, tokens,
};
use sokkel_gpui_tracking::to_mgrs;
use tidevann_shared::Demo as _;

use super::{muted, two_lines};
use crate::app::{Casework, Hand};
use crate::desk::{CaseView, Done};
use crate::dialogs::Asked;
use crate::format::Clock;
use crate::model::{Capture, Entity, Link, ME, Note, Tone, confidence_word};

/// The digits a grid reference is written with: to a meter.
const GRID: u8 = 5;

/// The notes that link to an entity by its name.
pub fn mentions(entity: &Entity, notes: &[Note]) -> Vec<Note> {
    let name = entity.name.to_lowercase();
    let names = |note: &&Note| {
        let mut links = wiki_links_in(&note.body).into_iter();
        links.any(|link| link.target.to_lowercase() == name)
    };
    notes.iter().filter(names).cloned().collect()
}

/// A link as its entity's panel lists it: the other end, and how the one stands to the other.
#[derive(Clone)]
struct Linked {
    link: Link,
    other: SharedString,
    name: SharedString,
    says: SharedString,
}

fn linked(view: &CaseView, entity: &Entity, link: &Link) -> Linked {
    let outward = link.from == entity.id;
    let other = if outward { &link.to } else { &link.from };
    Linked {
        name: view
            .entity(other)
            .map_or("Removed entity".into(), |row| row.name.clone()),
        other: other.clone(),
        says: match outward {
            true => link.relation.clone(),
            false => format!("{} this", link.relation).into(),
        },
        link: link.clone(),
    }
}

/// A table in a panel: rows alone, without a frame or heads.
fn listed<R: 'static>(
    id: &'static str,
    label: &'static str,
    rows: Vec<R>,
    key: impl Fn(&R) -> SharedString + 'static,
    columns: impl IntoIterator<Item = Column<R>>,
) -> Table<R> {
    Table::new(id, label, rows, key, columns)
        .auto_rows()
        .list()
        .unframed()
        .min_width(None)
}

fn links(view: &CaseView, entity: &Entity, hand: &Hand) -> Table<Linked> {
    let mine = view.links.iter().filter(|link| link.touches(&entity.id));
    let columns = [
        Column::drawn("link", "Link", |one: &Linked, window, cx| {
            let t = tokens(window, cx);
            Cell::element(two_lines(one.name.clone(), one.says.clone(), &t))
        })
        .share(px(160.0), 1.0)
        .free_title(),
        Column::drawn("confidence", "Confidence", |one: &Linked, _, _| {
            let stars = one.link.confidence as f64;
            Cell::element(Rating::new("confidence", "Confidence").value(stars).small())
        })
        .width(px(96.0))
        .stack(StackPlace::Secondary),
    ];
    let rows = mine.map(|link| linked(view, entity, link)).collect();
    let (case, acts) = (entity.case.clone(), hand.clone());
    listed("links", "Links", rows, |one| one.link.id.clone(), columns)
        .named(|one| one.name.clone())
        .on_open(hand.hear(move |app, one: &Linked, _, _| app.go(&format!("cases/{case}/entities/{}", one.other))))
        .actions(move |one| {
            let id = one.link.id.clone();
            let remove = acts.act(move |app, _, cx| {
                app.change(|rows| rows.links.remove(&id), cx);
            });
            vec![
                RowAction::new("Remove the link", remove)
                    .icon(icons::TRASH_2)
                    .destructive(),
            ]
        })
        .empty("Not linked to any other entity.")
}

fn captures(rows: Vec<Capture>, clock: Clock, hand: &Hand) -> Table<Capture> {
    let column = Column::drawn("name", "Capture", move |capture: &Capture, window, cx| {
        let t = tokens(window, cx);
        let name = div()
            .truncate()
            .code_role(&t, TextRole::Body)
            .child(capture.name.clone());
        let from = match capture.kind {
            Some(kind) => kind.word(),
            None => "Added file",
        };
        Cell::element(two_lines(name, format!("{from}, {}", clock.when(capture.at)), &t))
    });
    listed(
        "captures",
        "Captures",
        rows,
        |capture| capture.id.clone(),
        [column.share(px(160.0), 1.0).free_title()],
    )
    .named(|capture| capture.name.clone())
    .on_open(hand.hear(|app, capture: &Capture, _, _| {
        app.go(&format!("cases/{}/evidence/{}", capture.case, capture.id));
    }))
    .empty("No capture names it yet.")
}

fn notes(entity: &Entity, rows: Vec<Note>, clock: Clock, hand: &Hand) -> Table<Note> {
    let column = Column::drawn("title", "Note", move |note: &Note, window, cx| {
        let t = tokens(window, cx);
        let says = format!("{}, {}", note.author, clock.when(note.updated));
        Cell::element(two_lines(note.title.clone(), says, &t))
    });
    listed(
        "notes",
        "Notes",
        rows,
        |note| note.id.clone(),
        [column.share(px(160.0), 1.0).free_title()],
    )
    .named(|note| note.title.clone())
    .on_open(hand.hear(|app, note: &Note, _, _| app.go(&format!("cases/{}/notes/{}", note.case, note.id))))
    .empty(format!("No note links to [[{}]] yet.", entity.name))
}

fn record(entity: &Entity, clock: &Clock) -> DescriptionList {
    let mut facts = vec![Fact::new("Kind", entity.kind.word())];
    facts.extend(
        entity
            .facts
            .iter()
            .map(|(term, value)| Fact::new(term.clone(), value.clone())),
    );
    if let Some(callsign) = &entity.callsign {
        facts.push(Fact::new("Callsign", callsign.clone()).code());
    }
    if let Some((lat, lon)) = entity.position {
        facts.push(Fact::new("Position", format!("{lat:.4}, {lon:.4}")).numeric());
        if let Some(grid) = to_mgrs((lat, lon), GRID) {
            facts.push(Fact::new("Grid reference", grid).code());
        }
    }
    facts.push(Fact::new("Added", clock.when(entity.added)).numeric());
    DescriptionList::new(facts).small()
}

fn known(app: &Casework, entity: &Entity, hand: &Hand, t: &Tokens) -> impl IntoElement + use<> {
    let id = &entity.id;
    // hears a change of this entity
    fn put<V: ToOwned + ?Sized + 'static>(
        hand: &Hand,
        id: &SharedString,
        put: fn(&mut Entity, &V),
    ) -> impl Fn(&V, &mut Window, &mut App) + 'static
    where
        V::Owned: 'static,
    {
        let id = id.clone();
        hand.hear(move |app, value: &V, _, cx| {
            app.change(|rows| rows.entities.update(&id, |entity| put(entity, value)), cx);
        })
    }
    let name = InlineEdit::text(SharedString::from(format!("name-{id}")), "Name", entity.name.clone())
        .title()
        .check(|name: &SharedString| name.trim().is_empty().then_some("Give the entity a name."))
        .on_save(put(hand, id, |row, name: &SharedString| {
            row.name = name.trim().to_owned().into()
        }));
    let said = InlineEdit::lines(
        SharedString::from(format!("known-{id}")),
        "What is known",
        entity.summary.clone(),
    )
    .placeholder("Say what is known of it")
    .on_save(put(hand, id, |row, words: &SharedString| {
        row.summary = words.trim().to_owned().into();
    }));
    let stars = Rating::new("confidence", "Confidence")
        .value(entity.confidence as f64)
        .on_change(put(hand, id, |row, stars: &usize| row.confidence = *stars));
    let tags = TagsField::new(SharedString::from(format!("tags-{id}")), "Tags")
        .value(entity.tags.iter().cloned())
        .suggestions(app.desk.entity_tags())
        .on_change(put(hand, id, |row, tags: &[SharedString]| row.tags = tags.to_vec()));
    let sure = row()
        .gap(px(8.0))
        .child(stars)
        .child(muted(confidence_word(entity.confidence), t));
    col().gap(px(12.0)).child(name).child(said).child(sure).child(tags)
}

pub fn panel(app: &Casework, view: &CaseView, id: &str, hand: &Hand, window: &Window, cx: &App) -> SidePanel {
    let panel = |tabs: Vec<PaneTab>| SidePanel::new("entity", tabs).default_size(px(400.0));
    let Some(entity) = view.entity(id) else {
        let gone = PanelSection::new("Not found")
            .last(true)
            .child("This entity was removed.");
        return panel(vec![PaneTab::new("entity", "Entity").content(gone)]);
    };
    let clock = Clock::read(cx);
    let from = entity.clone();
    let link = Button::new("link", "Link")
        .size(ControlSize::Sm)
        .outline()
        .icon(icons::LINK_2)
        .disabled(view.entities.len() < 2)
        .on_click(hand.press(move |app, window, cx| {
            let first = app.desk.entities.rows().iter();
            let first = first.clone().find(|row| row.case == from.case && row.id != from.id);
            let first = first.map(|row| row.id.clone());
            app.asked = Some(Asked::link(&from, first, window, cx));
        }));
    let removed = entity.id.clone();
    let remove = Button::new("remove", "Remove the entity")
        .outline()
        .icon(icons::TRASH_2)
        .on_click(hand.press(move |app, _, _| app.asked = Some(Asked::RemoveEntity(removed.clone()))));
    let details = col()
        .child(PanelSection::new(entity.kind.word()).child(known(app, entity, hand, &tokens(window, cx))))
        .child(PanelSection::new("Record").child(record(entity, &clock)))
        .child(PanelSection::new("Links").action(link).child(links(view, entity, hand)))
        .child(PanelSection::new("Remove").last(true).child(div().flex().child(remove)));

    let about = view
        .captures
        .iter()
        .filter(|capture| capture.entities.contains(&entity.id));
    let mut about: Vec<Capture> = about.cloned().collect();
    about.sort_by_key(|capture| std::cmp::Reverse(capture.at));
    let named = mentions(entity, &view.notes);
    let (evidence, linking) = (format!("Evidence {}", about.len()), format!("Notes {}", named.len()));
    let about = PanelSection::new("Captures about it")
        .last(true)
        .child(captures(about, clock.clone(), hand));
    let named = PanelSection::new("Notes that link to it")
        .last(true)
        .child(notes(entity, named, clock, hand));
    panel(vec![
        PaneTab::new("entity", "Entity")
            .icon(entity.kind.icon())
            .content(details),
        PaneTab::new("evidence", evidence)
            .icon(icons::FILE_SEARCH)
            .content(about),
        PaneTab::new("mentions", linking)
            .icon(icons::NOTEBOOK_TEXT)
            .content(named),
    ])
}

impl Casework {
    /// Takes an entity out of its case, with its links.
    pub fn remove_entity(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(entity) = self.desk.entities.get(id).cloned() else {
            return;
        };
        self.change(
            |rows| {
                let links = rows.links.rows().iter().filter(|link| link.touches(id));
                for link in links.map(|link| link.id.clone()).collect::<Vec<_>>() {
                    rows.links.remove(&link)?;
                }
                rows.entities.remove(id)
            },
            cx,
        );
        let done = Done::new(format!("{} removed", entity.name), format!("By {ME}."));
        self.noted(&entity.case, done.tone(Tone::Skipped), cx);
        self.touch(&entity.case, cx);
        self.go(&format!("cases/{}/entities", entity.case));
    }
}
