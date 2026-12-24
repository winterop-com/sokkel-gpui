//! The collectors: each reads its public source about the entities it targets and hands back what it
//! took. AIS reports are the sentences a receiver hears, flight reports a readsb answer, registry
//! extracts CSV, web captures the page's HTML, public records a notice's text and imagery a scene
//! drawn from above.

use gpui::SharedString;
use serde_json::{Value, json};
use sokkel_gpui::dates::on_clock;
use sokkel_gpui::{Day, Zone};
use sokkel_gpui_tracking::distance;
use sokkel_gpui_tracking::simulate::{AisPositionReport, AisStaticReport, encode_ais_position, encode_ais_static};

use crate::imagery::{Scene, picture};
use crate::model::{Capture, Content, Entity, EntityKind, Event, EventKind, Mark, Source, SourceKind, Tone};
use crate::sim::{fix_at, sha256};

const DAY: i64 = 86_400_000;

/// What one run of a collector took, before it is hashed and kept.
pub struct Take {
    pub name: String,
    pub content: Content,
    pub marks: Vec<Mark>,
    pub entities: Vec<SharedString>,
    /// What it showed happening, for the timeline.
    pub events: Vec<Seen>,
}

/// Something a take shows happening.
pub struct Seen {
    pub title: String,
    pub detail: String,
    pub tone: Tone,
    pub entity: SharedString,
}

impl Take {
    fn text(name: String, text: String, entities: Vec<SharedString>) -> Self {
        Self {
            name,
            content: Content::Text(text.into()),
            marks: Vec::new(),
            entities,
            events: Vec::new(),
        }
    }

    /// The capture it becomes under `id`, and its events.
    pub fn keep(self, id: SharedString, source: &Source, at: i64) -> (Capture, Vec<Event>) {
        let events = self.events.into_iter().enumerate().map(|(index, seen)| Event {
            id: format!("{id}-e{index}").into(),
            case: source.case.clone(),
            kind: EventKind::Observed,
            at,
            title: seen.title.into(),
            detail: seen.detail.into(),
            tone: seen.tone,
            entity: Some(seen.entity),
            capture: Some(id.clone()),
        });
        let events = events.collect();
        let bytes = content_bytes(&self.content);
        let capture = Capture {
            case: source.case.clone(),
            source: Some(source.id.clone()),
            kind: Some(source.kind),
            name: self.name.into(),
            marks: self.marks,
            at,
            size: bytes.len() as u64,
            hash: sha256(&bytes).into(),
            by: format!("{} collector", source.kind.key()).into(),
            entities: self.entities,
            reviewed: false,
            content: self.content,
            id,
        };
        (capture, events)
    }
}

/// What a capture's content is in a file.
pub fn content_bytes(content: &Content) -> Vec<u8> {
    use base64::prelude::{BASE64_STANDARD, Engine};
    match content {
        Content::Text(text) => text.as_bytes().to_vec(),
        Content::Scene(scene, seed) => picture(*scene, *seed).0.into_bytes(),
        Content::Picture(picture) => BASE64_STANDARD.decode(picture.as_bytes()).unwrap_or_default(),
        Content::Nothing => Vec::new(),
    }
}

/// A stamp for a file name: `20261130-140205`.
fn stamp(at: i64, zone: &Zone) -> String {
    let (day, minutes) = on_clock(at, zone);
    let seconds = at.div_euclid(1000).rem_euclid(60);
    let day = day.to_string().replace('-', "");
    format!("{day}-{:02}{:02}{seconds:02}", minutes / 60, minutes % 60)
}

/// A day as the records write it: `2026-11-30`, by UTC.
pub fn iso_day(at: i64) -> Day {
    Zone::utc().day_at(at)
}

/// How close a vessel or an aircraft comes to a site before the timeline says so, in kilometers.
const NEAR: f64 = 3.0;

/// The sites a moving entity is near at `at`.
fn near<'a>(entity: &Entity, sites: &[&'a Entity], at: i64) -> Vec<&'a Entity> {
    let Some(fix) = entity.route.as_ref().and_then(|route| fix_at(route, at)) else {
        return Vec::new();
    };
    let close = |site: &&&Entity| {
        site.position
            .is_some_and(|position| distance(fix.position, position) < NEAR * 1000.0)
    };
    sites.iter().filter(close).copied().collect()
}

/// A moving entity coming within reach of a site between two runs.
fn arrivals(entity: &Entity, sites: &[&Entity], from: i64, to: i64) -> Vec<Seen> {
    let before = near(entity, sites, from);
    let reports = match entity.kind {
        EntityKind::Vessel => "AIS reports",
        _ => "flight reports",
    };
    let come = near(entity, sites, to);
    come.into_iter()
        .filter(|site| before.iter().all(|one| one.id != site.id))
        .map(|site| Seen {
            title: format!("{} near {}", entity.name, site.name),
            detail: format!("Within {NEAR} km of the site, by its {reports}."),
            tone: Tone::Waiting,
            entity: entity.id.clone(),
        })
        .collect()
}

/// What a collector run has to go by.
struct Run<'a> {
    source: &'a Source,
    targets: Vec<&'a Entity>,
    sites: Vec<&'a Entity>,
    at: i64,
    zone: &'a Zone,
}

impl<'a> Run<'a> {
    fn stamp(&self) -> String {
        stamp(self.at, self.zone)
    }

    fn all(&self, kind: EntityKind) -> impl Iterator<Item = &'a Entity> {
        self.targets.iter().copied().filter(move |entity| entity.kind == kind)
    }

    /// The one of `them` whose turn it is.
    fn turn<T: Copy>(&self, them: &[T]) -> Option<T> {
        them.get(self.source.runs % them.len().max(1)).copied()
    }

    fn arrivals(&self, movers: &[&Entity]) -> Vec<Seen> {
        let Some(last) = self.source.last_run else {
            return Vec::new();
        };
        let come = movers.iter().flat_map(|one| arrivals(one, &self.sites, last, self.at));
        come.collect()
    }

    fn ais(&self) -> Take {
        let vessels: Vec<_> = self
            .all(EntityKind::Vessel)
            .filter_map(|vessel| Some((vessel, vessel.mmsi?)))
            .collect();
        let mut lines = Vec::new();
        for (index, (vessel, mmsi)) in vessels.iter().enumerate() {
            if self.source.runs.is_multiple_of(5) {
                let report = AisStaticReport {
                    mmsi: *mmsi,
                    imo: 0,
                    callsign: vessel.callsign.clone().unwrap_or_default(),
                    name: vessel.name.to_uppercase().into(),
                    ship_type: 70,
                    length: 120,
                    beam: 18,
                    draught: 0.0,
                    destination: SharedString::default(),
                };
                lines.extend(encode_ais_static(&report, index as u32 % 10));
            }
            for back in [120, 60, 0] {
                let when = self.at - back * 1000;
                let Some(fix) = vessel.route.as_ref().and_then(|route| fix_at(route, when)) else {
                    continue;
                };
                lines.push(encode_ais_position(&AisPositionReport {
                    mmsi: *mmsi,
                    position: fix.position,
                    speed: fix.knots,
                    course: fix.course,
                    heading: Some(fix.course),
                    status: 0,
                    second: when.div_euclid(1000).rem_euclid(60) as u8,
                }));
            }
        }
        let vessels: Vec<_> = vessels.into_iter().map(|(vessel, _)| vessel).collect();
        Take {
            events: self.arrivals(&vessels),
            ..Take::text(
                format!("ais-{}.nmea", self.stamp()),
                lines.join("\n") + "\n",
                ids(&vessels),
            )
        }
    }

    fn flights(&self) -> Take {
        // whole figures without a decimal, as a feed writes them
        let number = |value: f64| match value.fract() == 0.0 {
            true => json!(value as i64),
            false => json!(value),
        };
        let place = |degrees: f64| number((degrees * 1e5).round() / 1e5);
        let planes: Vec<_> = self
            .all(EntityKind::Aircraft)
            .filter(|plane| plane.hex.is_some())
            .collect();
        let seen = planes.iter().filter_map(|plane| {
            let fix = fix_at(plane.route.as_ref()?, self.at)?;
            Some(json!({
                "hex": plane.hex,
                "flight": format!("{:<8}", plane.callsign.clone().unwrap_or_default().as_ref()),
                "lat": place(fix.position.0),
                "lon": place(fix.position.1),
                "alt_baro": plane.feet.map_or(json!("ground"), |feet| json!(feet)),
                "gs": number(fix.knots),
                "track": number(fix.course),
                "seen_pos": 0.4,
                "seen": 0.2,
            }))
        });
        let seen: Vec<Value> = seen.collect();
        let answer = json!({ "now": self.at, "total": seen.len(), "ac": seen });
        Take {
            events: self.arrivals(&planes),
            ..Take::text(
                format!("flights-{}.json", self.stamp()),
                format!("{answer:#}\n"),
                ids(&planes),
            )
        }
    }

    fn registry(&self) -> Take {
        let organizations: Vec<_> = self.all(EntityKind::Organization).collect();
        let mut rows = vec!["organization,number,filing,filed".to_owned()];
        let mut events = Vec::new();
        let runs = self.source.runs;
        let count = 2 + runs / 3;
        let filing = |index: usize| FILINGS[index % FILINGS.len()];
        for organization in &organizations {
            let number = organization
                .fact("Registry number")
                .map_or("Not given", |number| number);
            for index in 0..count {
                let filed = iso_day(self.at - (count - 1 - index) as i64 * DAY * 9);
                rows.push(format!("\"{}\",{number},{},{filed}", organization.name, filing(index)));
            }
            if runs > 0 && runs.is_multiple_of(3) {
                let filing = filing(count - 1);
                events.push(Seen {
                    title: format!("{}: {}", organization.name, filing.to_lowercase()),
                    detail: format!("A new filing in the registry, number {number}."),
                    tone: if filing.contains("overdue") {
                        Tone::Failed
                    } else {
                        Tone::Neutral
                    },
                    entity: organization.id.clone(),
                });
            }
        }
        Take {
            events,
            ..Take::text(
                format!("registry-{}.csv", self.stamp()),
                rows.join("\n") + "\n",
                ids(&organizations),
            )
        }
    }

    fn web(&self) -> Take {
        let domains: Vec<_> = self.all(EntityKind::Domain).collect();
        let domain = self.turn(&domains);
        let host = domain.map_or("example.org", |domain| domain.name.as_ref());
        let runs = self.source.runs;
        let count = 2 + runs / 2;
        let news = |index: usize| NEWS[index % NEWS.len()];
        let items = (0..count).rev().map(|index| {
            let day = iso_day(self.at - (count - 1 - index) as i64 * DAY * 4);
            format!("      <li><time>{day}</time> {}</li>\n", news(index))
        });
        let items: String = items.collect();
        let about = domain.map_or(host, |domain| domain.summary.as_ref());
        let html = format!(
            r#"<!doctype html>
<html lang="en">
  <head>
    <title>{host}</title>
    <link rel="canonical" href="https://{host}/">
  </head>
  <body>
    <h1>{about}</h1>
    <ul class="news">
{items}    </ul>
    <footer>Captured from https://{host}/ for the record.</footer>
  </body>
</html>
"#
        );
        let changed = domain
            .filter(|_| runs > 0 && runs.is_multiple_of(2))
            .map(|domain| Seen {
                title: format!("{host} changed"),
                detail: format!("The page now lists \"{}\".", news(count - 1)),
                tone: Tone::Running,
                entity: domain.id.clone(),
            });
        Take {
            events: changed.into_iter().collect(),
            ..Take::text(
                format!("{}-{}.html", host.replace('.', "-"), self.stamp()),
                html,
                ids(domain.as_slice()),
            )
        }
    }

    fn records(&self) -> Take {
        let subject = self.turn(&self.targets);
        let name = subject.map_or("the subject", |subject| subject.name.as_ref());
        let kind = NOTICES[self.source.runs % NOTICES.len()];
        let about = match subject.map(|subject| (&subject.callsign, subject.kind)) {
            Some((Some(callsign), _)) => format!("Callsign: {callsign}"),
            Some((None, kind)) => format!("Kind: {}", kind.key()),
            None => "Kind: unknown".to_owned(),
        };
        let text = format!(
            "{}\nPublished {}\n\nSubject: {name}\n{about}\n\nThe notice concerning {name} is entered in the public record \
             under reference {}.\nIt is published as filed, and may be corrected by a later notice.\n",
            kind.to_uppercase(),
            iso_day(self.at),
            1000 + self.source.runs * 7,
        );
        let file = kind.to_lowercase().replace(' ', "-");
        Take::text(format!("{file}-{}.txt", self.stamp()), text, ids(subject.as_slice()))
    }

    fn imagery(&self) -> Take {
        let sites: Vec<_> = self.all(EntityKind::Site).collect();
        let site = self.turn(&sites);
        let scene = site.and_then(|site| site.scene).unwrap_or(Scene::Quay);
        let seed = self.at.div_euclid(1000) as u32;
        let marks = picture(scene, seed).1;
        let (one, several) = scene.counts();
        let count = marks.iter().filter(|mark| mark.label.as_deref() == Some(one)).count();
        let events = site.map(|site| Seen {
            title: format!("{} pictured", site.name),
            detail: format!("{count} {} seen from above.", if count == 1 { one } else { several }),
            tone: Tone::Neutral,
            entity: site.id.clone(),
        });
        let name = site.map_or("site", |site| site.name.as_ref());
        Take {
            name: format!("{}-{}.svg", file_name(name), self.stamp()),
            content: Content::Scene(scene, seed),
            marks,
            entities: ids(site.as_slice()),
            events: events.into_iter().collect(),
        }
    }
}

fn ids(entities: &[&Entity]) -> Vec<SharedString> {
    entities.iter().map(|entity| entity.id.clone()).collect()
}

/// A name with dashes for all that is no plain letter or digit: `north-quay-bergen`.
pub fn file_name(name: &str) -> String {
    let mut out = String::new();
    for ch in name.to_lowercase().chars() {
        match ch.is_ascii_alphanumeric() {
            true => out.push(ch),
            false if !out.ends_with('-') => out.push('-'),
            false => {}
        }
    }
    out
}

/// The filings each registry extract adds, one more every few runs.
const FILINGS: [&str; 7] = [
    "Annual accounts",
    "Confirmation statement",
    "Change of registered office",
    "Allotment of shares",
    "Change of company name",
    "Notice of a charge",
    "Accounts overdue notice",
];

/// The lines a captured page's news list gains, one more every other run.
const NEWS: [&str; 7] = [
    "Our fleet grows by one more vessel",
    "New routes from the northern ports",
    "Office moved to a new address",
    "Service notice for customers",
    "Partnership with a regional carrier",
    "Annual report published",
    "Change of management announced",
];

const NOTICES: [&str; 5] = [
    "Port call notice",
    "Harbor dues paid",
    "Slot request granted",
    "Notice to the public",
    "Inspection report",
];

/// Runs one source's collector at `at`: what it took from the entities it targets.
pub fn collect(source: &Source, entities: &[Entity], at: i64, zone: &Zone) -> Take {
    let run = Run {
        source,
        targets: entities
            .iter()
            .filter(|entity| source.targets.contains(&entity.id))
            .collect(),
        sites: entities
            .iter()
            .filter(|entity| entity.kind == EntityKind::Site)
            .collect(),
        at,
        zone,
    };
    match source.kind {
        SourceKind::Ais => run.ais(),
        SourceKind::Flights => run.flights(),
        SourceKind::Registry => run.registry(),
        SourceKind::Web => run.web(),
        SourceKind::Records => run.records(),
        SourceKind::Imagery => run.imagery(),
    }
}
