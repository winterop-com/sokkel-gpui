//! What the workbench holds: the cases and everything in them, each case's own rows as its pages
//! read them, and the collectors, which bring their captures into the evidence log.

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Deref;
use std::rc::Rc;

use gpui::SharedString;
use serde::{Deserialize, Serialize};
use sokkel_gpui::Zone;
use tidevann_shared::backend::{Answer, Collection};

use crate::collect::collect;
use crate::model::{
    Capture, Case, CaseStatus, Entity, EntityKind, Event, EventKind, Finding, InCase, Link, Note, Source, Tone,
};
use crate::seed::{Seed, seeded};
use crate::tracks::placed;
use sokkel_gpui_maps::Track;

/// How many captures a source keeps in the log; older ones no finding cites are let go.
const KEEP_PER_SOURCE: usize = 24;

/// Every collection.
pub struct Rows {
    pub cases: Collection<Case>,
    pub entities: Collection<Entity>,
    pub links: Collection<Link>,
    pub sources: Collection<Source>,
    pub captures: Collection<Capture>,
    pub events: Collection<Event>,
    pub notes: Collection<Note>,
    pub findings: Collection<Finding>,
}

/// What is kept of them for the next start: those that changed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    cases: Option<Vec<Case>>,
    entities: Option<Vec<Entity>>,
    links: Option<Vec<Link>>,
    sources: Option<Vec<Source>>,
    captures: Option<Vec<Capture>>,
    events: Option<Vec<Event>>,
    notes: Option<Vec<Note>>,
    findings: Option<Vec<Finding>>,
}

/// An entity as its case's list shows it.
#[derive(Clone)]
pub struct EntityLine {
    pub row: Entity,
    pub links: usize,
    pub captures: usize,
}

/// A case as the list of cases shows it.
#[derive(Clone)]
pub struct CaseLine {
    pub row: Case,
    pub entities: usize,
    pub captures: usize,
    pub unreviewed: usize,
    pub findings: usize,
}

/// What a case holds.
pub struct CaseView {
    pub row: Case,
    pub entities: Rc<Vec<Entity>>,
    pub links: Rc<Vec<Link>>,
    pub sources: Rc<Vec<Source>>,
    pub captures: Rc<Vec<Capture>>,
    pub events: Rc<Vec<Event>>,
    pub notes: Rc<Vec<Note>>,
    pub findings: Rc<Vec<Finding>>,
    /// The vessels and aircraft where the captures put them, once the map asks.
    placed: OnceCell<Vec<Track>>,
}

fn by_id<'a, T: tidevann_shared::backend::Row>(rows: &'a [T], id: &str) -> Option<&'a T> {
    rows.iter().find(|row| row.id() == id)
}

impl CaseView {
    pub fn entity(&self, id: &str) -> Option<&Entity> {
        by_id(&self.entities, id)
    }

    pub fn capture(&self, id: &str) -> Option<&Capture> {
        by_id(&self.captures, id)
    }

    pub fn source(&self, id: &str) -> Option<&Source> {
        by_id(&self.sources, id)
    }

    pub fn note(&self, id: &str) -> Option<&Note> {
        by_id(&self.notes, id)
    }

    /// How many captures nobody has looked at.
    pub fn unreviewed(&self) -> usize {
        self.captures.iter().filter(|capture| !capture.reviewed).count()
    }

    /// The captures a finding cites that are still in the log.
    pub fn cited<'a>(&'a self, finding: &'a Finding) -> impl Iterator<Item = &'a Capture> {
        finding.evidence.iter().filter_map(|id| self.capture(id))
    }

    pub fn placed(&self) -> &[Track] {
        self.placed.get_or_init(|| placed(&self.captures, &self.entities))
    }

    /// The entities of one kind, or all of them, as the list shows them.
    pub fn lines(&self, kind: Option<EntityKind>) -> Vec<EntityLine> {
        let shown = self
            .entities
            .iter()
            .filter(|row| kind.is_none_or(|kind| row.kind == kind));
        shown
            .map(|row| EntityLine {
                links: self.links.iter().filter(|link| link.touches(&row.id)).count(),
                captures: self
                    .captures
                    .iter()
                    .filter(|capture| capture.entities.contains(&row.id))
                    .count(),
                row: row.clone(),
            })
            .collect()
    }

    /// The kinds of entity the case has.
    pub fn kinds(&self) -> impl Iterator<Item = EntityKind> {
        let has = |kind: &EntityKind| self.entities.iter().any(|row| row.kind == *kind);
        EntityKind::ALL.into_iter().filter(has)
    }

    /// Where a `[[link]]` leads: the address of the entity or the note it names.
    pub fn resolve(&self, target: &str) -> Option<String> {
        let name = target.trim().to_lowercase();
        let case = &self.row.id;
        let entity = self.entities.iter().find(|row| row.name.to_lowercase() == name);
        let note = || self.notes.iter().find(|row| row.title.to_lowercase() == name);
        entity
            .map(|row| format!("cases/{case}/entities/{}", row.id))
            .or_else(|| note().map(|row| format!("cases/{case}/notes/{}", row.id)))
    }
}

pub struct Desk {
    rows: Rows,
    /// Each case as its pages read it, until something changes.
    views: RefCell<HashMap<SharedString, Rc<CaseView>>>,
}

impl Deref for Desk {
    type Target = Rows;

    fn deref(&self) -> &Rows {
        &self.rows
    }
}

impl Desk {
    pub fn new(now: i64, zone: &Zone) -> Self {
        let Seed {
            cases,
            entities,
            links,
            sources,
            captures,
            events,
            notes,
            findings,
        } = seeded(now, zone);
        Self {
            rows: Rows {
                cases: Collection::new("case", cases),
                entities: Collection::new("entity", entities),
                links: Collection::new("link", links),
                sources: Collection::new("source", sources),
                captures: Collection::new("capture", captures),
                events: Collection::new("event", events),
                notes: Collection::new("note", notes),
                findings: Collection::new("finding", findings),
            },
            views: RefCell::default(),
        }
    }

    pub fn kept(&self) -> Kept {
        Kept {
            cases: self.cases.kept(),
            entities: self.entities.kept(),
            links: self.links.kept(),
            sources: self.sources.kept(),
            captures: self.captures.kept(),
            events: self.events.kept(),
            notes: self.notes.kept(),
            findings: self.findings.kept(),
        }
    }

    pub fn restore(&mut self, kept: Kept) {
        let rows = self.edit();
        rows.cases.restore(kept.cases);
        rows.entities.restore(kept.entities);
        rows.links.restore(kept.links);
        rows.sources.restore(kept.sources);
        rows.captures.restore(kept.captures);
        rows.events.restore(kept.events);
        rows.notes.restore(kept.notes);
        rows.findings.restore(kept.findings);
    }

    /// The rows, to change them.
    pub fn edit(&mut self) -> &mut Rows {
        self.views.get_mut().clear();
        &mut self.rows
    }

    /// A case's rows; none where the desk has no case under `id`.
    pub fn view(&self, id: &str) -> Option<Rc<CaseView>> {
        if let Some(view) = self.views.borrow().get(id) {
            return Some(view.clone());
        }
        fn mine<T: InCase + Clone>(rows: &[T], id: &str) -> Rc<Vec<T>> {
            Rc::new(rows.iter().filter(|row| row.case() == id).cloned().collect())
        }
        let row = self.cases.get(id)?.clone();
        let view = Rc::new(CaseView {
            entities: mine(self.entities.rows(), id),
            links: mine(self.links.rows(), id),
            sources: mine(self.sources.rows(), id),
            captures: mine(self.captures.rows(), id),
            events: mine(self.events.rows(), id),
            notes: mine(self.notes.rows(), id),
            findings: mine(self.findings.rows(), id),
            placed: OnceCell::new(),
            row,
        });
        self.views.borrow_mut().insert(view.row.id.clone(), view.clone());
        Some(view)
    }

    /// Every case with its counts, the latest changed first.
    pub fn lines(&self) -> Vec<CaseLine> {
        let views = self.cases.rows().iter().filter_map(|row| self.view(&row.id));
        let mut lines: Vec<_> = views
            .map(|view| CaseLine {
                row: view.row.clone(),
                entities: view.entities.len(),
                captures: view.captures.len(),
                unreviewed: view.unreviewed(),
                findings: view.findings.len(),
            })
            .collect();
        lines.sort_by_key(|line| std::cmp::Reverse(line.row.updated));
        lines
    }

    /// The tags of every case, each once, in order; with `entities`, those of the entities too.
    pub fn tags(&self, entities: bool) -> Vec<SharedString> {
        let own = self.cases.rows().iter().flat_map(|row| &row.tags);
        let theirs = self
            .entities
            .rows()
            .iter()
            .filter(|_| entities)
            .flat_map(|row| &row.tags);
        sorted(own.chain(theirs))
    }

    /// The tags of every entity, each once, in order.
    pub fn entity_tags(&self) -> Vec<SharedString> {
        sorted(self.entities.rows().iter().flat_map(|row| &row.tags))
    }

    fn open(&self, case: &str) -> bool {
        self.cases
            .get(case)
            .is_some_and(|case| case.status != CaseStatus::Closed)
    }

    /// The sources whose collectors run: those not paused, in cases not closed.
    pub fn collecting(&self) -> impl Iterator<Item = &Source> {
        let sources = self.sources.rows().iter();
        sources.filter(|source| source.active && self.open(&source.case))
    }

    /// The one that has waited longest.
    pub fn due(&self) -> Option<SharedString> {
        let waited = self.collecting().min_by_key(|source| source.last_run.unwrap_or(0));
        waited.map(|source| source.id.clone())
    }

    pub fn last_run(&self) -> i64 {
        let runs = self.sources.rows().iter().filter_map(|source| source.last_run);
        runs.max().unwrap_or(0)
    }

    /// Runs a source's collector: its capture goes into the log, what it saw onto the timeline, and
    /// the oldest captures past what a source keeps leave the log unless a finding cites them. Gives
    /// what it saw last, to be told.
    pub fn run(&mut self, source: &str, at: i64, zone: &Zone) -> Answer<Option<Event>> {
        let Some(source) = self.sources.get(source).cloned() else {
            return Err("The source was removed.".into());
        };
        let take = collect(&source, self.entities.rows(), at, zone);
        let id = self.capture_id(&source.id, at);
        let (capture, events) = take.keep(id.clone(), &source, at);
        let told = events.last().cloned();
        let cited: HashSet<_> = self.findings.rows().iter().flat_map(|one| &one.evidence).collect();
        let mut old: Vec<_> = self
            .captures
            .rows()
            .iter()
            .filter(|capture| capture.source.as_ref() == Some(&source.id) && !cited.contains(&capture.id))
            .map(|capture| (capture.at, capture.id.clone()))
            .collect();
        old.sort();
        let past = (old.len() + 1).saturating_sub(KEEP_PER_SOURCE);
        let rows = self.edit();
        for (_, id) in &old[..past] {
            rows.captures.remove(id)?;
        }
        rows.captures.insert([capture])?;
        if !events.is_empty() {
            rows.events.insert(events)?;
        }
        rows.sources.update(&source.id, |row| {
            row.runs += 1;
            row.last_run = Some(at);
        })?;
        self.touch(&source.case, at)?;
        Ok(told)
    }

    /// An id no capture has. It holds the moment, so one that left the log is not named again.
    pub fn capture_id(&self, from: &str, at: i64) -> SharedString {
        let mut ids = (at..).map(|at| SharedString::from(format!("{from}-{at}")));
        ids.find(|id| self.captures.get(id).is_none()).unwrap_or_default()
    }

    /// Marks a case as changed, so the list of cases sorts it to the top.
    pub fn touch(&mut self, case: &str, at: i64) -> Answer<Case> {
        self.edit().cases.update(case, |row| row.updated = at)
    }

    /// Notes on the timeline that an analyst did something.
    pub fn noted(&mut self, case: &SharedString, at: i64, done: Done) -> Answer<Event> {
        self.edit().events.create(|id| Event {
            id: id.into(),
            case: case.clone(),
            kind: EventKind::Analysis,
            at,
            title: done.title,
            detail: done.detail,
            tone: done.tone,
            entity: done.entity,
            capture: None,
        })
    }
}

/// Something an analyst did, for the timeline.
pub struct Done {
    title: SharedString,
    detail: SharedString,
    tone: Tone,
    entity: Option<SharedString>,
}

impl Done {
    pub fn new(title: impl Into<SharedString>, detail: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            detail: detail.into(),
            tone: Tone::Succeeded,
            entity: None,
        }
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn about(mut self, entity: &SharedString) -> Self {
        self.entity = Some(entity.clone());
        self
    }
}

fn sorted<'a>(tags: impl Iterator<Item = &'a SharedString>) -> Vec<SharedString> {
    let mut tags: Vec<_> = tags.cloned().collect();
    tags.sort();
    tags.dedup();
    tags
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const NOW: i64 = 1_794_992_400_000;

    pub fn desk() -> Desk {
        Desk::new(NOW, &Zone::utc())
    }

    #[test]
    fn the_source_that_waited_longest_is_due() {
        let mut desk = desk();
        assert_eq!(desk.due().as_deref(), Some("harbor-ais"));
        desk.run("harbor-ais", NOW, &Zone::utc()).unwrap();
        assert_eq!(desk.due().as_deref(), Some("harbor-registry"));
        let shut = |row: &mut Case| row.status = CaseStatus::Closed;
        desk.edit().cases.update("harbor", shut).unwrap();
        assert_eq!(desk.due().as_deref(), Some("juniper-flights"));
        desk.edit()
            .sources
            .update("juniper-flights", |row| row.active = false)
            .unwrap();
        assert_eq!(desk.due().as_deref(), Some("juniper-registry"));
    }

    #[test]
    fn a_run_brings_a_capture_and_what_it_saw() {
        let mut desk = desk();
        let told = desk.run("harbor-imagery", NOW, &Zone::utc()).unwrap().unwrap();
        assert_eq!(told.title, "North Quay, Bergen pictured");
        let view = desk.view("harbor").unwrap();
        let capture = view.capture(told.capture.as_ref().unwrap()).unwrap();
        assert!(!capture.reviewed && capture.at == NOW);
        assert_eq!(desk.sources.get("harbor-imagery").map(|row| row.runs), Some(5));
    }

    #[test]
    fn a_source_keeps_its_latest_captures_and_those_cited() {
        let mut desk = desk();
        for run in 0..30 {
            desk.run("harbor-ais", NOW + run * 30_000, &Zone::utc()).unwrap();
        }
        let view = desk.view("harbor").unwrap();
        let mine = view
            .captures
            .iter()
            .filter(|capture| capture.source.as_deref() == Some("harbor-ais"));
        assert_eq!(mine.count(), KEEP_PER_SOURCE + 2);
        assert!(view.capture("harbor-ais-0").is_none());
        assert!(view.capture("harbor-ais-2").is_some() && view.capture("harbor-ais-3").is_some());
    }

    #[test]
    fn a_link_in_a_note_leads_to_what_it_names() {
        let view = desk().view("harbor").unwrap();
        let to = |name: &str| view.resolve(name);
        assert_eq!(to(" silver tern").as_deref(), Some("cases/harbor/entities/silver-tern"));
        assert_eq!(
            to("Ownership chain").as_deref(),
            Some("cases/harbor/notes/harbor-ownership")
        );
        assert_eq!(to("Quillon Domains"), None);
    }
}
