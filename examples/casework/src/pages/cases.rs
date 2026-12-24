//! Every case, the latest changed first, with its state, confidence, lead and counts.

use gpui::{Context, prelude::*, px};
use sokkel_gpui::{
    AvatarSize, Button, Cell, Chip, Column, PageHeader, PersonAvatar, Rating, ShellPage, Sort, StackPlace, Table,
    TagChips, icons, row, tokens,
};
use tidevann_shared::Demo as _;

use super::{strong, two_lines};
use crate::app::{Casework, Hand};
use crate::desk::CaseLine;
use crate::dialogs::Asked;
use crate::format::Clock;

fn columns(clock: Clock) -> [Column<CaseLine>; 9] {
    [
        Column::drawn("name", "Case", |line: &CaseLine, window, cx| {
            let t = tokens(window, cx);
            Cell::element(two_lines(strong(&line.row.name, &t), line.row.summary.clone(), &t))
        })
        .share(px(256.0), 2.0)
        .always()
        .free_title()
        .sort(|line| line.row.name.clone()),
        Column::drawn("status", "Status", |line: &CaseLine, _, cx| {
            Cell::element(Chip::status("status", line.row.status.key(), cx))
        })
        .width(px(120.0))
        .stack(StackPlace::Secondary)
        .sort(|line| line.row.status.key()),
        Column::drawn("confidence", "Confidence", |line: &CaseLine, _, _| {
            let stars = line.row.confidence as f64;
            Cell::element(Rating::new("confidence", "Confidence").value(stars).small())
        })
        .width(px(112.0))
        .stack(StackPlace::None)
        .sort(|line| line.row.confidence as f64),
        Column::drawn("lead", "Lead", |line: &CaseLine, _, _| {
            let lead = &line.row.lead;
            let avatar = PersonAvatar::new(lead.clone()).size(AvatarSize::Sm);
            Cell::element(row().gap(px(8.0)).child(avatar).child(lead.clone()))
        })
        .width(px(112.0))
        .stack(StackPlace::Secondary)
        .sort(|line| line.row.lead.clone()),
        Column::drawn("tags", "Tags", |line: &CaseLine, _, _| {
            Cell::element(TagChips::new("tags", line.row.tags.iter().cloned()).most(3))
        })
        .share(px(128.0), 1.0)
        .stack(StackPlace::None),
        Column::new("entities", "Entities", |line: &CaseLine| line.entities.to_string())
            .width(px(88.0))
            .end()
            .stack(StackPlace::None)
            .sort(|line| line.entities as f64),
        Column::new("evidence", "Evidence", |line: &CaseLine| match line.unreviewed {
            0 => line.captures.to_string(),
            new => format!("{} ({new} new)", line.captures),
        })
        .width(px(112.0))
        .end()
        .stack(StackPlace::Secondary)
        .sort(|line| line.captures as f64),
        Column::new("findings", "Findings", |line: &CaseLine| line.findings.to_string())
            .width(px(88.0))
            .end()
            .stack(StackPlace::None)
            .sort(|line| line.findings as f64),
        Column::new("updated", "Updated", move |line: &CaseLine| clock.ago(line.row.updated))
            .width(px(112.0))
            .end()
            .stack(StackPlace::Secondary)
            .sort(|line| line.row.updated as f64),
    ]
}

pub fn draw(app: &Casework, hand: &Hand, cx: &mut Context<Casework>) -> ShellPage {
    let lines = app.desk.lines();
    let new = Button::new("new", "New")
        .icon(icons::PLUS)
        .on_click(hand.press(|app, window, cx| app.asked = Some(Asked::case(window, cx))));
    let header = PageHeader::new("header", "Cases")
        .count(lines.len().to_string())
        .description(
            "Each case is one question about public information, worked from its sources to a findings report.",
        )
        .action(new);
    let table = Table::new(
        "cases",
        "Cases",
        lines,
        |line| line.row.id.clone(),
        columns(Clock::read(cx)),
    )
    .named(|line| line.row.name.clone())
    .auto_rows()
    .on_open(hand.hear(|app, line: &CaseLine, _, _| app.go(&format!("cases/{}", line.row.id))))
    .empty("No case yet. New opens one.")
    .search_by(|line| {
        let row = &line.row;
        format!("{} {} {} {}", row.name, row.summary, row.tags.join(" "), row.lead)
    })
    .default_sort(Sort::down("updated"));
    ShellPage::new().child(header).child(table)
}
