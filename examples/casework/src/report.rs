//! A case's findings report, as markdown.

use std::fmt::Write as _;

use crate::desk::CaseView;
use crate::format::Clock;
use crate::model::{EntityKind, Prefs, confidence_word};

/// The question, the findings with the captures each rests on and, as the settings say, the entities
/// and the hashes.
pub fn report(view: &CaseView, prefs: &Prefs, clock: &Clock) -> String {
    let row = &view.row;
    let sure = |confidence: usize| confidence_word(confidence).to_lowercase();
    let mut out = format!(
        "# {}\n\n> {}\n\nStatus: {}. Lead: {}. Analysts: {}. Confidence: {}.\nOpened {}, reported {}.\n\n## Findings\n\n",
        row.name,
        row.summary,
        row.status.word(),
        row.lead,
        row.analysts.join(", "),
        sure(row.confidence),
        clock.day(row.opened),
        clock.when(clock.now),
    );
    // a String takes whatever is written to it
    let mut line = |line: String| _ = writeln!(out, "{line}");
    if view.findings.is_empty() {
        line("No finding stated yet.\n".to_owned());
    }
    let mut findings: Vec<_> = view.findings.iter().collect();
    findings.sort_by_key(|finding| finding.at);
    for (index, finding) in findings.into_iter().enumerate() {
        line(format!(
            "{}. **{}** ({}, stated by {})",
            index + 1,
            finding.statement,
            sure(finding.confidence),
            finding.author
        ));
        if view.cited(finding).next().is_none() {
            line("   - Rests on no capture yet.".to_owned());
        }
        for capture in view.cited(finding) {
            let hash = match prefs.hashes {
                true => format!(", SHA-256 `{}`", capture.hash),
                false => String::new(),
            };
            line(format!(
                "   - `{}`, {}, {}{hash}",
                capture.name,
                capture.came_from().to_lowercase(),
                clock.when(capture.at)
            ));
        }
    }
    if prefs.entities {
        line("\n## Entities\n".to_owned());
        for kind in EntityKind::ALL {
            let mine: Vec<_> = view.entities.iter().filter(|entity| entity.kind == kind).collect();
            if mine.is_empty() {
                continue;
            }
            line(format!("### {}\n", kind.plural()));
            for entity in mine {
                let summary = match entity.summary.is_empty() {
                    true => "Nothing said yet.",
                    false => &entity.summary,
                };
                line(format!("- **{}**: {summary}", entity.name));
            }
            line(String::new());
        }
        line("## Links\n\n| From | Relation | To | Confidence |\n| --- | --- | --- | --- |".to_owned());
        let name = |id: &str| {
            view.entity(id)
                .map_or_else(|| id.to_owned(), |entity| entity.name.to_string())
        };
        for link in view.links.iter() {
            line(format!(
                "| {} | {} | {} | {} |",
                name(&link.from),
                link.relation,
                name(&link.to),
                confidence_word(link.confidence)
            ));
        }
    }
    line("\n---\n\nEvery source in this report is public. The names in it are fictional.".to_owned());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desk::tests::desk;
    use crate::format::tests::clock;
    use crate::sim::sha256;

    /// Against the reports the web writes of the same cases.
    #[test]
    fn a_report_reads_as_the_webs() {
        let desk = desk();
        let written = |case: &str, on: bool| {
            let prefs = Prefs {
                hashes: on,
                entities: on,
                ..Prefs::default()
            };
            let text = report(&desk.view(case).unwrap(), &prefs, &clock());
            (text.len(), sha256(text.as_bytes())[..16].to_owned())
        };
        assert_eq!(written("harbor", true), (2897, "afcfda02f3824048".into()));
        assert_eq!(written("harbor", false), (864, "e25736d87247daef".into()));
        assert_eq!(written("juniper", true), (2405, "0112938ee05aaec9".into()));
        assert_eq!(written("larkspur", true), (3083, "db7c65581a100fff".into()));
    }

    #[test]
    fn a_case_with_no_finding_says_so() {
        let mut desk = desk();
        for finding in ["finding-1", "finding-2"] {
            desk.edit().findings.remove(finding).unwrap();
        }
        let text = report(&desk.view("harbor").unwrap(), &Prefs::default(), &clock());
        assert!(text.contains("## Findings\n\nNo finding stated yet.\n\n"));
    }
}
