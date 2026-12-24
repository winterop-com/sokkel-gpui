//! The findings the report states, each with how sure and the captures it rests on, and the report
//! itself to read and export.

use gpui::{Context, SharedString, prelude::*, px};
use sokkel_gpui::files::format_size;
use sokkel_gpui::{
    Button, Cell, Column, DownloadButton, DownloadState, MarkdownScale, MarkdownView, PageHeader, Rating, RowAction,
    Section, ShellPage, Sort, StackPlace, Table, TextLink, col, icons, tokens,
};
use tidevann_shared::Demo as _;

use super::muted;
use crate::app::{Casework, Hand};
use crate::desk::CaseView;
use crate::dialogs::Asked;
use crate::format::Clock;
use crate::model::Finding;
use crate::report::report;

/// A finding with the captures it rests on that are still in the log: the id, the name and the hash
/// of each.
struct Stated {
    finding: Finding,
    cited: Vec<[SharedString; 3]>,
}

/// The name a report is saved under: `the-harbor-sweep.md`.
fn file_name(case: &str) -> String {
    let words = case.to_lowercase();
    let words = words
        .split(|letter: char| !letter.is_alphanumeric())
        .filter(|word| !word.is_empty());
    let name = words.collect::<Vec<_>>().join("-");
    format!("{}.md", if name.is_empty() { "report" } else { &name })
}

fn columns(clock: Clock, hand: &Hand) -> [Column<Stated>; 3] {
    let hand = hand.clone();
    [
        Column::drawn("statement", "Finding", move |one: &Stated, window, cx| {
            let t = tokens(window, cx);
            let row = &one.finding;
            let says = format!("{}, {}", row.author, clock.when(row.at));
            Cell::element(
                col()
                    .min_w_0()
                    .whitespace_normal()
                    .child(row.statement.clone())
                    .child(muted(says, &t).truncate()),
            )
        })
        .share(px(256.0), 3.0)
        .always()
        .free_title(),
        Column::drawn("confidence", "Confidence", move |one: &Stated, _, _| {
            let id = one.finding.id.clone();
            let rate = hand.hear(move |app, stars: &usize, _, cx| {
                app.change(|rows| rows.findings.update(&id, |row| row.confidence = *stars), cx);
            });
            let stars = Rating::new("confidence", "Confidence").value(one.finding.confidence as f64);
            Cell::element(stars.small().on_change(rate))
        })
        .width(px(128.0))
        .stack(StackPlace::Secondary)
        .sort(|one| one.finding.confidence as f64),
        Column::new("evidence", "Evidence", |one: &Stated| one.cited.len().to_string())
            .width(px(96.0))
            .end()
            .stack(StackPlace::Secondary)
            .sort(|one| one.cited.len() as f64),
    ]
}

pub fn draw(app: &Casework, view: &CaseView, hand: &Hand, cx: &mut Context<Casework>) -> ShellPage {
    let clock = Clock::read(cx);
    let text = report(view, &app.prefs, &clock);
    let case = view.row.id.clone();
    let state = Button::new("state", "New finding")
        .outline()
        .icon(icons::PLUS)
        .on_click(hand.press({
            let case = case.clone();
            move |app, window, cx| app.asked = Some(Asked::finding(&case, Vec::new(), window, cx))
        }));
    let (name, bytes) = (file_name(&view.row.name), text.clone().into_bytes());
    let export = hand.press(move |app, window, cx| {
        let detail = SharedString::from(format!("{name}, {}", format_size(bytes.len() as u64)));
        app.save(
            &name,
            bytes.clone(),
            move |app| app.open.exported = Some(detail),
            window,
            cx,
        );
    });
    let exported = app.open.exported.clone();
    let export = DownloadButton::new(
        "export",
        if exported.is_some() {
            DownloadState::Kept
        } else {
            DownloadState::Idle
        },
    )
    .words("Export", "Exported")
    .kept_detail(exported)
    .on_download(export);
    let header = PageHeader::new("header", "Report")
        .count(view.findings.len().to_string())
        .description(
            "The findings the case states, how sure the analysts are of each and the captures each rests on. Cite a \
             capture from its panel in the evidence log.",
        )
        .action(state)
        .action(export);

    let rows = view.findings.iter().map(|finding| Stated {
        finding: finding.clone(),
        cited: view
            .cited(finding)
            .map(|capture| [capture.id.clone(), capture.name.clone(), capture.hash.clone()])
            .collect(),
    });
    let (acts, opens) = (hand.clone(), hand.clone());
    let detail = move |one: &Stated, window: &mut gpui::Window, cx: &mut gpui::App| {
        if one.cited.is_empty() {
            return muted("It rests on no capture yet.", &tokens(window, cx));
        }
        let links = one.cited.iter().map(|[id, name, hash]| {
            let path = format!("cases/{case}/evidence/{id}");
            let words = format!("{name}  {}", hash.get(..16).unwrap_or(hash));
            let open = opens.press(move |app, _, _| app.go(&path));
            gpui::div()
                .flex()
                .child(TextLink::new(id.clone(), words).code().on_click(open))
        });
        col().gap(px(6.0)).children(links)
    };
    let table = Table::new(
        "findings",
        "Findings",
        rows.collect::<Vec<_>>(),
        |one| one.finding.id.clone(),
        columns(clock, hand),
    )
    .named(|one| one.finding.statement.clone())
    .auto_rows()
    .default_sort(Sort::down("confidence"))
    .detail(detail)
    .expand_label(|one, open| {
        let verb = if open { "Hide" } else { "Show" };
        format!("{verb} what \u{201c}{}\u{201d} rests on", one.finding.statement)
    })
    .actions(move |one| {
        let id = one.finding.id.clone();
        let remove = acts.act(move |app, _, cx| {
            app.change(|rows| rows.findings.remove(&id), cx);
        });
        vec![RowAction::new("Remove", remove).icon(icons::TRASH_2).destructive()]
    })
    .empty("No finding yet. State one here, or from a capture in the evidence log.");
    let written = Section::new("report", "The report")
        .description("As it is exported, in markdown. Settings say whether it lists the entities and the hashes.")
        .child(MarkdownView::new("text", text).scale(MarkdownScale::Document));
    ShellPage::new().child(header).child(table).child(written)
}

#[cfg(test)]
mod tests {
    use super::file_name;

    #[test]
    fn a_report_is_named_for_its_case() {
        assert_eq!(
            file_name("Harbor sweep: Bergen & Årdal"),
            "harbor-sweep-bergen-årdal.md"
        );
        assert_eq!(file_name(" ?! "), "report.md");
    }
}
