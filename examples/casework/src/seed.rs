//! The cases the workbench starts with: three questions Tidevann's analysts ask of public
//! information, each with its entities, the links between them, the sources its collectors read, the
//! captures those have brought in over the last hours, its events, notes and findings. Every name in
//! them is made up.

use sokkel_gpui::Zone;
use sokkel_gpui_tracking::Position;

use crate::collect::collect;
use crate::imagery::Scene;
use crate::model::{
    Capture, Case, CaseStatus, Entity,
    EntityKind::{self, *},
    Event, EventKind, Finding, Link, Note, Region, Route, Source, SourceKind, Tone,
};

const HOUR: i64 = 3_600_000;

/// Every collection's first rows, made together so the ids they share agree.
pub struct Seed {
    pub cases: Vec<Case>,
    pub entities: Vec<Entity>,
    pub links: Vec<Link>,
    pub sources: Vec<Source>,
    pub captures: Vec<Capture>,
    pub events: Vec<Event>,
    pub notes: Vec<Note>,
    pub findings: Vec<Finding>,
}

/// One case and all in it, its times in hours before the workbench opens.
struct Plan {
    id: &'static str,
    name: &'static str,
    summary: &'static str,
    status: CaseStatus,
    analysts: &'static [&'static str],
    confidence: usize,
    tags: &'static [&'static str],
    center: Position,
    zoom: f64,
    opened: i64,
    entities: Vec<Entity>,
    /// Each `(id, from, to, relation, confidence)`.
    links: &'static [(&'static str, &'static str, &'static str, &'static str, usize)],
    /// Each `(id, kind, name, targets)`.
    sources: &'static [(&'static str, SourceKind, &'static str, &'static [&'static str])],
    /// Each `(id, kind, hours ago, title, detail, tone, entity)`.
    events: &'static [(
        &'static str,
        EventKind,
        i64,
        &'static str,
        &'static str,
        Tone,
        Option<&'static str>,
    )],
    /// Each `(id, title, author, hours ago, body)`.
    notes: &'static [(&'static str, &'static str, &'static str, i64, &'static str)],
}

fn entity(id: &'static str, kind: EntityKind, name: &'static str, summary: &'static str) -> Entity {
    Entity::new(id, "", kind, name, summary)
}

/// An entity's particulars, as the plans below give them.
impl Entity {
    fn sure(mut self, confidence: usize) -> Self {
        self.confidence = confidence;
        self
    }

    fn tagged(mut self, tags: &[&'static str]) -> Self {
        self.tags = tags.iter().map(|tag| (*tag).into()).collect();
        self
    }

    fn with(mut self, term: &'static str, value: &'static str) -> Self {
        self.facts.push((term.into(), value.into()));
        self
    }

    fn at(mut self, position: Position, scene: Scene) -> Self {
        (self.position, self.scene) = (Some(position), Some(scene));
        self
    }

    fn called(mut self, callsign: &'static str, knots: f64, points: &[Position]) -> Self {
        self.callsign = Some(callsign.into());
        self.route = Some(Route {
            points: points.to_vec(),
            knots,
        });
        self
    }

    fn vessel(mut self, mmsi: u32) -> Self {
        self.mmsi = Some(mmsi);
        self
    }

    fn aircraft(mut self, hex: &'static str, feet: u32) -> Self {
        (self.hex, self.feet) = (Some(hex.into()), Some(feet));
        self
    }
}

fn harbor() -> Plan {
    let entities = vec![
        entity(
            "ferncastle",
            Organization,
            "Ferncastle Trading",
            "The registered owner of the tanker since its change of flag; a holding company with no \
             other vessels on record.",
        )
        .sure(4)
        .tagged(&["owner", "shell"])
        .with("Registry number", "FT-448210")
        .with("Registered in", "Limassol, Cyprus")
        .with("Incorporated", "2019"),
        entity(
            "saltmarsh",
            Organization,
            "Saltmarsh Ship Management",
            "Named as the technical manager of both vessels in the port notices.",
        )
        .tagged(&["manager"])
        .with("Registry number", "SSM-77104")
        .with("Registered in", "Piraeus, Greece"),
        entity(
            "silver-tern",
            Vessel,
            "Silver Tern",
            "A product tanker that changed flag and owner this spring and now trades along the west \
             coast of Norway.",
        )
        .sure(4)
        .tagged(&["tanker", "reflagged"])
        .with("MMSI", "538007311")
        .with("Flag", "Marshall Islands")
        .with("Built", "2006")
        .vessel(538007311)
        .called(
            "V7TN3",
            11.0,
            &[(60.39, 5.29), (60.78, 5.04), (60.95, 4.45), (60.55, 4.75)],
        ),
        entity(
            "kelp-runner",
            Vessel,
            "Kelp Runner",
            "A smaller tanker under the same manager, seen meeting the Silver Tern offshore.",
        )
        .tagged(&["tanker"])
        .with("MMSI", "636092217")
        .with("Flag", "Liberia")
        .vessel(636092217)
        .called("D5KR8", 9.0, &[(60.95, 4.45), (61.2, 4.05), (61.42, 4.7), (61.1, 4.9)]),
        entity(
            "north-quay",
            Site,
            "North Quay, Bergen",
            "The quay where the Silver Tern loads, by the port notices.",
        )
        .with("Port", "Bergen, Norway")
        .at((60.4, 5.3), Scene::Quay),
        entity(
            "fuel-terminal",
            Site,
            "Fuel terminal north of Bergen",
            "A terminal on the Silver Tern’s route north, where it lies for a few hours each lap.",
        )
        .at((60.79, 5.03), Scene::Quay),
        entity(
            "ferncastle-domain",
            Domain,
            "ferncastle-trading.example.org",
            "Ferncastle Trading, shipping and trade",
        )
        .tagged(&["website"])
        .with("Registered", "2019"),
        entity(
            "charter-party",
            Document,
            "Charter party, March",
            "A charter party filed with the port, naming Ferncastle Trading as owner.",
        )
        .sure(2)
        .tagged(&["filed"]),
        entity(
            "saltmarsh-account",
            Account,
            "@saltmarsh_ships",
            "The manager’s public account on social.example.org, which posts the fleet’s port calls.",
        )
        .with("On", "social.example.org"),
    ];
    Plan {
        id: "harbor",
        name: "Reflagged tanker",
        summary: "Who owns and runs the Silver Tern since its change of flag, and whom does it meet off the \
             coast?",
        status: CaseStatus::Open,
        analysts: &["ada", "grace"],
        confidence: 3,
        tags: &["maritime", "ownership"],
        center: (60.75, 4.85),
        zoom: 7.0,
        opened: 9 * 24,
        entities,
        links: &[
            ("h1", "ferncastle", "silver-tern", "owns", 4),
            ("h2", "saltmarsh", "silver-tern", "manages", 4),
            ("h3", "saltmarsh", "kelp-runner", "manages", 3),
            ("h4", "silver-tern", "north-quay", "loads at", 4),
            ("h5", "silver-tern", "fuel-terminal", "calls at", 3),
            ("h6", "kelp-runner", "silver-tern", "met offshore", 2),
            ("h7", "ferncastle", "ferncastle-domain", "runs", 4),
            ("h8", "charter-party", "ferncastle", "names", 3),
            ("h9", "saltmarsh-account", "saltmarsh", "speaks for", 3),
        ],
        sources: &[
            (
                "harbor-ais",
                SourceKind::Ais,
                "AIS receivers, west coast",
                &["silver-tern", "kelp-runner"],
            ),
            (
                "harbor-registry",
                SourceKind::Registry,
                "Company registries",
                &["ferncastle", "saltmarsh"],
            ),
            (
                "harbor-imagery",
                SourceKind::Imagery,
                "Overhead imagery",
                &["north-quay", "fuel-terminal"],
            ),
            ("harbor-web", SourceKind::Web, "Web archive", &["ferncastle-domain"]),
            (
                "harbor-records",
                SourceKind::Records,
                "Port notices",
                &["silver-tern", "kelp-runner"],
            ),
        ],
        events: &[
            (
                "h-opened",
                EventKind::Analysis,
                9 * 24,
                "Case opened",
                "Opened by ada on a tip from the port notices.",
                Tone::Running,
                None,
            ),
            (
                "h-flag",
                EventKind::Observed,
                129 * 24,
                "Silver Tern changed flag",
                "Now flagged in the Marshall Islands.",
                Tone::Waiting,
                Some("silver-tern"),
            ),
            (
                "h-owner",
                EventKind::Observed,
                127 * 24,
                "Ferncastle Trading became owner",
                "By the registry’s record of the sale.",
                Tone::Neutral,
                Some("ferncastle"),
            ),
        ],
        notes: &[
            (
                "harbor-ownership",
                "Ownership chain",
                "ada",
                5,
                "\
# Ownership chain

The [[Silver Tern]] has been owned by [[Ferncastle Trading]] since the spring, by the registry extracts.
Ferncastle has no other vessels on record, and its only public face is [[ferncastle-trading.example.org]].

## Open questions

- Who stands behind Ferncastle? The registry names only a nominee service.
- Is [[Saltmarsh Ship Management]] paid by Ferncastle or by a third party?

See also the [[Charter party, March]].",
            ),
            (
                "harbor-meetings",
                "Meetings offshore",
                "grace",
                2,
                "\
# Meetings offshore

The AIS tracks put the [[Kelp Runner]] close to the [[Silver Tern]] west of the coast once each lap.
Neither vessel reports a port call for those hours.

Next: compare the imagery of the [[Fuel terminal north of Bergen]] before and after each meeting.",
            ),
        ],
    }
}

fn juniper() -> Plan {
    let entities = vec![
        entity(
            "gullwing",
            Organization,
            "Gullwing Air Charter",
            "A charter operator flying two jets on a loop round the Baltic Sea.",
        )
        .sure(4)
        .tagged(&["operator"])
        .with("Registry number", "GAC-20931")
        .with("Registered in", "Tallinn, Estonia"),
        entity(
            "brightwater",
            Organization,
            "Brightwater Aviation Leasing",
            "The lessor of both jets, by the operator certificate.",
        )
        .tagged(&["lessor"])
        .with("Registry number", "BAL-5512"),
        entity(
            "gwc214",
            Aircraft,
            "GWC214",
            "A business jet flying Gdansk, Riga and Visby in turn.",
        )
        .sure(4)
        .tagged(&["jet"])
        .with("Address", "47c2d1")
        .with("Type", "Business jet")
        .aircraft("47c2d1", 31000)
        .called("GWC214", 420.0, &[(54.38, 18.47), (56.92, 23.97), (57.66, 18.35)]),
        entity(
            "gwc377",
            Aircraft,
            "GWC377",
            "The second jet, on the same loop the other way.",
        )
        .tagged(&["jet"])
        .with("Address", "47c2e8")
        .aircraft("47c2e8", 27000)
        .called("GWC377", 400.0, &[(57.66, 18.35), (56.92, 23.97), (54.38, 18.47)]),
        entity(
            "gdansk-apron",
            Site,
            "Apron 2, Gdansk airport",
            "Where both jets park overnight.",
        )
        .at((54.38, 18.47), Scene::Apron),
        entity(
            "riga-stands",
            Site,
            "Cargo stands, Riga airport",
            "A cargo apron the jets use rather than the passenger terminal.",
        )
        .at((56.92, 23.97), Scene::Apron),
        entity(
            "visby-hangars",
            Site,
            "Hangar row, Visby",
            "A row of private hangars on the island.",
        )
        .at((57.66, 18.35), Scene::Apron),
        entity(
            "gullwing-domain",
            Domain,
            "gullwing-air.example.org",
            "Gullwing Air Charter, private flights",
        ),
        entity(
            "gullwing-certificate",
            Document,
            "Air operator certificate",
            "The operator certificate as published by the authority, naming the lessor.",
        )
        .sure(4),
        entity(
            "gullwing-account",
            Account,
            "@gullwing_air",
            "The operator’s account on social.example.org.",
        )
        .with("On", "social.example.org"),
    ];
    Plan {
        id: "juniper",
        name: "Baltic charter flights",
        summary: "Why does a small charter operator fly the same loop round the Baltic Sea every day, and \
             who leases it the jets?",
        status: CaseStatus::Open,
        analysts: &["linus", "ada", "margaret"],
        confidence: 2,
        tags: &["aviation"],
        center: (56.2, 20.8),
        zoom: 5.0,
        opened: 4 * 24,
        entities,
        links: &[
            ("j1", "gullwing", "gwc214", "operates", 4),
            ("j2", "gullwing", "gwc377", "operates", 4),
            ("j3", "brightwater", "gwc214", "leases", 3),
            ("j4", "brightwater", "gwc377", "leases", 3),
            ("j5", "gwc214", "riga-stands", "parks at", 3),
            ("j6", "gwc377", "visby-hangars", "parks at", 2),
            ("j7", "gullwing", "gdansk-apron", "based at", 4),
            ("j8", "gullwing", "gullwing-domain", "runs", 4),
            ("j9", "gullwing-certificate", "brightwater", "names", 4),
            ("j10", "gullwing-account", "gullwing", "speaks for", 3),
        ],
        sources: &[
            (
                "juniper-flights",
                SourceKind::Flights,
                "Flight tracks, Baltic Sea",
                &["gwc214", "gwc377"],
            ),
            (
                "juniper-registry",
                SourceKind::Registry,
                "Company registries",
                &["gullwing", "brightwater"],
            ),
            (
                "juniper-imagery",
                SourceKind::Imagery,
                "Overhead imagery",
                &["gdansk-apron", "riga-stands", "visby-hangars"],
            ),
            ("juniper-web", SourceKind::Web, "Web archive", &["gullwing-domain"]),
            (
                "juniper-records",
                SourceKind::Records,
                "Airport notices",
                &["gwc214", "gwc377"],
            ),
        ],
        events: &[
            (
                "j-opened",
                EventKind::Analysis,
                4 * 24,
                "Case opened",
                "Opened by linus after the same loop was flown a week running.",
                Tone::Running,
                None,
            ),
            (
                "j-lease",
                EventKind::Observed,
                64 * 24,
                "Jets leased to Gullwing",
                "By the published operator certificate.",
                Tone::Neutral,
                Some("brightwater"),
            ),
        ],
        notes: &[(
            "juniper-loop",
            "The daily loop",
            "linus",
            6,
            "\
# The daily loop

[[GWC214]] flies Gdansk, Riga, Visby; [[GWC377]] flies it the other way.
At Riga both use the [[Cargo stands, Riga airport]] rather than the terminal.

The lessor, [[Brightwater Aviation Leasing]], is named only in the [[Air operator certificate]].",
        )],
    }
}

fn larkspur() -> Plan {
    let entities = vec![
        entity(
            "thornfield",
            Organization,
            "Thornfield Hosting",
            "A hosting provider whose customers were sent to look-alike sign-in pages.",
        )
        .sure(5)
        .tagged(&["target"])
        .with("Registry number", "TH-90211"),
        entity(
            "quillon",
            Organization,
            "Quillon Domains",
            "The registrar of every look-alike domain in the case.",
        )
        .tagged(&["registrar"])
        .with("Registry number", "QD-31873"),
        entity(
            "thornfield-real",
            Domain,
            "thornfield-hosting.example.org",
            "Thornfield Hosting, servers in Frankfurt and Amsterdam",
        )
        .sure(5)
        .tagged(&["genuine"]),
        entity(
            "thornfield-fake",
            Domain,
            "thornfield-host1ng.example.org",
            "Thornfield Hosting, sign in to your account",
        )
        .sure(4)
        .tagged(&["look-alike"]),
        entity(
            "thornfield-billing",
            Domain,
            "thornfield-billing.example.org",
            "Thornfield billing, pay your invoice",
        )
        .sure(4)
        .tagged(&["look-alike"]),
        entity(
            "thornfield-login",
            Domain,
            "login-thornfield.example.org",
            "Thornfield Hosting, sign in",
        )
        .tagged(&["look-alike"]),
        entity(
            "frankfurt-hall",
            Site,
            "Data hall, Frankfurt",
            "Where the look-alike domains are hosted, by their addresses.",
        )
        .at((50.11, 8.68), Scene::Hall),
        entity(
            "amsterdam-hall",
            Site,
            "Data hall, Amsterdam",
            "Thornfield’s own second site.",
        )
        .at((52.37, 4.9), Scene::Hall),
        entity(
            "fake-support",
            Account,
            "@thornfield_support",
            "An account on social.example.org posing as Thornfield’s support, linking to the look-alikes.",
        )
        .sure(4)
        .tagged(&["impostor"]),
        entity(
            "takedown",
            Document,
            "Takedown request",
            "The request to the registrar, drafted from the findings.",
        ),
    ];
    Plan {
        id: "larkspur",
        name: "Look-alike domains",
        summary: "Which domains imitate Thornfield Hosting’s sign-in, who registered them, and where are \
             they hosted?",
        status: CaseStatus::Review,
        analysts: &["margaret", "grace"],
        confidence: 4,
        tags: &["domains", "impersonation"],
        center: (51.2, 6.8),
        zoom: 5.0,
        opened: 15 * 24,
        entities,
        links: &[
            ("l1", "thornfield", "thornfield-real", "runs", 5),
            ("l2", "thornfield-fake", "thornfield-real", "imitates", 4),
            ("l3", "thornfield-billing", "thornfield-real", "imitates", 4),
            ("l4", "thornfield-login", "thornfield-real", "imitates", 3),
            ("l5", "quillon", "thornfield-fake", "registered", 4),
            ("l6", "quillon", "thornfield-billing", "registered", 4),
            ("l7", "quillon", "thornfield-login", "registered", 3),
            ("l8", "thornfield-fake", "frankfurt-hall", "hosted in", 3),
            ("l9", "thornfield", "amsterdam-hall", "operates", 4),
            ("l10", "fake-support", "thornfield-fake", "links to", 4),
            ("l11", "takedown", "quillon", "addressed to", 5),
        ],
        sources: &[
            (
                "larkspur-web",
                SourceKind::Web,
                "Web archive",
                &[
                    "thornfield-real",
                    "thornfield-fake",
                    "thornfield-billing",
                    "thornfield-login",
                ],
            ),
            (
                "larkspur-registry",
                SourceKind::Registry,
                "Company registries",
                &["thornfield", "quillon"],
            ),
            (
                "larkspur-imagery",
                SourceKind::Imagery,
                "Overhead imagery",
                &["frankfurt-hall", "amsterdam-hall"],
            ),
            (
                "larkspur-records",
                SourceKind::Records,
                "Domain registration notices",
                &["thornfield-fake", "thornfield-billing", "thornfield-login"],
            ),
        ],
        events: &[
            (
                "l-opened",
                EventKind::Analysis,
                15 * 24,
                "Case opened",
                "Opened by margaret on a report from Thornfield’s customers.",
                Tone::Running,
                None,
            ),
            (
                "l-review",
                EventKind::Analysis,
                20,
                "Sent for review",
                "The findings are ready for a second analyst.",
                Tone::Waiting,
                None,
            ),
        ],
        notes: &[(
            "larkspur-pattern",
            "Registration pattern",
            "margaret",
            22,
            "\
# Registration pattern

All three look-alikes were registered through [[Quillon Domains]] within two days:

- [[thornfield-host1ng.example.org]]
- [[thornfield-billing.example.org]]
- [[login-thornfield.example.org]]

The [[@thornfield_support]] account links to the first. The genuine site is [[thornfield-hosting.example.org]].",
        )],
    }
}

/// What the findings say, each `(case, statement, confidence, author, the kinds of capture it rests on)`.
const FINDINGS: [(&str, &str, usize, &str, &[SourceKind]); 5] = [
    (
        "harbor",
        "Ferncastle Trading is the registered owner of the Silver Tern and holds no other vessel.",
        4,
        "ada",
        &[SourceKind::Registry, SourceKind::Records],
    ),
    (
        "harbor",
        "The Kelp Runner meets the Silver Tern offshore on each lap, with no port call reported for \
             those hours.",
        3,
        "grace",
        &[SourceKind::Ais],
    ),
    (
        "juniper",
        "Both jets are leased from Brightwater Aviation Leasing and operated by Gullwing Air Charter.",
        4,
        "linus",
        &[SourceKind::Registry, SourceKind::Web],
    ),
    (
        "larkspur",
        "Three look-alike domains of Thornfield Hosting were registered through Quillon Domains.",
        5,
        "margaret",
        &[SourceKind::Records, SourceKind::Web],
    ),
    (
        "larkspur",
        "The look-alike sign-in page is hosted in Frankfurt, not at Thornfield’s own sites.",
        3,
        "grace",
        &[SourceKind::Imagery, SourceKind::Web],
    ),
];

/// How many runs each source has made before the workbench opens, an hour apart.
const BACKFILL: usize = 4;

/// Every collection's first rows at `now`, each source's collector run a few times over the last
/// hours; the captures' files are stamped by `zone`'s clock.
pub fn seeded(now: i64, zone: &Zone) -> Seed {
    let mut seed = Seed {
        cases: Vec::new(),
        entities: Vec::new(),
        links: Vec::new(),
        sources: Vec::new(),
        captures: Vec::new(),
        events: Vec::new(),
        notes: Vec::new(),
        findings: Vec::new(),
    };
    for plan in [harbor(), juniper(), larkspur()] {
        seed.plant(plan, now);
    }
    for index in 0..seed.sources.len() {
        for run in 0..BACKFILL {
            let source = &seed.sources[index];
            // a minute between the sources, as their turns would be
            let at = now - (BACKFILL - run) as i64 * HOUR + index as i64 * 61_000;
            let take = collect(source, &seed.entities, at, zone);
            let (mut capture, events) = take.keep(format!("{}-{run}", source.id).into(), source, at);
            capture.reviewed = run < BACKFILL - 1;
            seed.captures.push(capture);
            seed.events.extend(events);
            let source = &mut seed.sources[index];
            (source.runs, source.last_run) = (run + 1, Some(at));
        }
    }
    for (index, (case, statement, confidence, author, kinds)) in FINDINGS.into_iter().enumerate() {
        let cited = seed.captures.iter().filter(|capture| {
            let kind = capture.kind.is_some_and(|kind| kinds.contains(&kind));
            capture.case == case && kind
        });
        let cited: Vec<_> = cited.map(|capture| capture.id.clone()).collect();
        seed.findings.push(Finding {
            id: format!("finding-{}", index + 1).into(),
            case: case.into(),
            statement: statement.into(),
            confidence,
            evidence: cited[cited.len() - 2..].to_vec(),
            author: author.into(),
            at: now - (FINDINGS.len() - index) as i64 * HOUR,
        });
    }
    seed.captures.sort_by_key(|capture| std::cmp::Reverse(capture.at));
    seed
}

impl Seed {
    fn plant(&mut self, plan: Plan, now: i64) {
        let id = plan.id;
        let opened = now - plan.opened * HOUR;
        let words = |words: &[&'static str]| words.iter().map(|word| (*word).into()).collect();
        self.cases.push(Case {
            id: id.into(),
            name: plan.name.into(),
            summary: plan.summary.into(),
            status: plan.status,
            lead: plan.analysts[0].into(),
            analysts: words(plan.analysts),
            confidence: plan.confidence,
            tags: words(plan.tags),
            region: Region {
                center: plan.center,
                zoom: plan.zoom,
            },
            opened,
            updated: now,
        });
        self.entities.extend(plan.entities.into_iter().map(|entity| Entity {
            case: id.into(),
            added: opened,
            ..entity
        }));
        let links = plan.links.iter().map(|&(link, from, to, relation, confidence)| Link {
            id: link.into(),
            case: id.into(),
            from: from.into(),
            to: to.into(),
            relation: relation.into(),
            confidence,
        });
        self.links.extend(links);
        let sources = plan.sources.iter().map(|&(source, kind, name, targets)| Source {
            id: source.into(),
            case: id.into(),
            kind,
            name: name.into(),
            targets: words(targets),
            active: true,
            runs: 0,
            last_run: None,
        });
        self.sources.extend(sources);
        let events = plan
            .events
            .iter()
            .map(|&(event, kind, ago, title, detail, tone, entity)| Event {
                id: event.into(),
                case: id.into(),
                kind,
                at: now - ago * HOUR,
                title: title.into(),
                detail: detail.into(),
                tone,
                entity: entity.map(Into::into),
                capture: None,
            });
        self.events.extend(events);
        let notes = plan.notes.iter().map(|&(note, title, author, ago, body)| Note {
            id: note.into(),
            case: id.into(),
            title: title.into(),
            body: body.into(),
            author: author.into(),
            updated: now - ago * HOUR,
        });
        self.notes.extend(notes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_794_992_400_000;

    /// Against the captures the web's own collectors make at that moment: the name, the size and the
    /// start of the hash of what each holds.
    #[test]
    fn the_collectors_take_what_the_webs_do() {
        let seed = seeded(NOW, &Zone::utc());
        assert_eq!(seed.captures.len(), 56);
        for (id, name, size, hash) in [
            ("harbor-ais-0", "ais-20261118-050000.nmea", 514, "9d3fe5136fcfc381"),
            ("harbor-ais-3", "ais-20261118-080000.nmea", 288, "df8e6dc11d3a9293"),
            (
                "harbor-registry-3",
                "registry-20261118-080101.csv",
                440,
                "5e39269abbe19e29",
            ),
            (
                "harbor-imagery-0",
                "north-quay-bergen-20261118-050202.svg",
                3510,
                "95ee3c70da6e0ce0",
            ),
            (
                "harbor-web-3",
                "ferncastle-trading-example-org-20261118-080303.html",
                595,
                "1e5be190e8192877",
            ),
            (
                "harbor-records-3",
                "notice-to-the-public-20261118-080404.txt",
                235,
                "5a7dab1736357851",
            ),
            (
                "juniper-flights-0",
                "flights-20261118-050505.json",
                480,
                "4baa1a43106ef8f1",
            ),
            (
                "juniper-flights-3",
                "flights-20261118-080505.json",
                478,
                "bfd23cfd3d2261ae",
            ),
            (
                "larkspur-web-2",
                "thornfield-billing-example-org-20261118-071010.html",
                593,
                "e6dcaa665cdb72c3",
            ),
            (
                "larkspur-imagery-3",
                "data-hall-amsterdam-20261118-081212.svg",
                2586,
                "401b417b4db8c57f",
            ),
        ] {
            let capture = seed.captures.iter().find(|capture| capture.id == id).unwrap();
            assert_eq!(
                (capture.name.as_ref(), capture.size, &capture.hash[..16]),
                (name, size, hash),
                "{id}"
            );
        }
    }

    #[test]
    fn the_findings_rest_on_the_latest_captures() {
        let seed = seeded(NOW, &Zone::utc());
        let cited: Vec<_> = seed.findings.iter().map(|finding| finding.evidence.join(" ")).collect();
        assert_eq!(
            cited,
            [
                "harbor-records-2 harbor-records-3",
                "harbor-ais-2 harbor-ais-3",
                "juniper-web-2 juniper-web-3",
                "larkspur-records-2 larkspur-records-3",
                "larkspur-imagery-2 larkspur-imagery-3",
            ]
        );
    }

    #[test]
    fn what_is_named_is_there() {
        let seed = seeded(NOW, &Zone::utc());
        let there = |id: &str, case: &str| {
            seed.entities
                .iter()
                .any(|entity| entity.id == id && entity.case == case)
        };
        for link in &seed.links {
            assert!(
                there(&link.from, &link.case) && there(&link.to, &link.case),
                "{}",
                link.id
            );
        }
        for source in &seed.sources {
            assert!(
                source.targets.iter().all(|target| there(target, &source.case)),
                "{}",
                source.id
            );
        }
        assert_eq!((seed.entities.len(), seed.links.len(), seed.events.len()), (29, 30, 29));
    }
}
