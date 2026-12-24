//! The public sources a case's collectors read, whether each runs, when it last did and what it
//! brought in.

use gpui::{Context, prelude::*, px};
use sokkel_gpui::{
    Button, Cell, Column, PageHeader, RowAction, ShellPage, StackPlace, Switch, Table, TagChips, icons, row, tokens,
};

use super::{quiet_icon, strong, two_lines};
use crate::app::{Casework, Hand};
use crate::desk::CaseView;
use crate::dialogs::Asked;
use crate::format::Clock;
use crate::model::{CaseStatus, Source};

/// A source with what it brought in.
struct Listed {
    source: Source,
    about: Vec<gpui::SharedString>,
    captures: usize,
}

fn columns(clock: Clock, hand: &Hand) -> [Column<Listed>; 5] {
    let hand = hand.clone();
    [
        Column::drawn("name", "Source", |one: &Listed, window, cx| {
            let t = tokens(window, cx);
            let words = two_lines(strong(&one.source.name, &t), one.source.kind.word(), &t);
            let icon = quiet_icon(one.source.kind.icon(), &t);
            Cell::element(row().min_w_0().gap(px(8.0)).child(icon).child(words))
        })
        .share(px(192.0), 1.4)
        .always()
        .free_title()
        .sort(|one| one.source.name.clone()),
        Column::drawn("targets", "Reads about", |one: &Listed, _, _| {
            Cell::element(TagChips::new("targets", one.about.iter().cloned()).most(3).outline())
        })
        .share(px(160.0), 1.6)
        .stack(StackPlace::None),
        Column::new("captures", "Captures", |one: &Listed| one.captures.to_string())
            .width(px(96.0))
            .end()
            .stack(StackPlace::Secondary)
            .sort(|one| one.captures as f64),
        Column::new("last", "Last run", move |one: &Listed| match one.source.last_run {
            Some(at) => clock.ago(at),
            None => "Not yet".to_owned(),
        })
        .width(px(112.0))
        .end()
        .stack(StackPlace::Secondary)
        .sort(|one| one.source.last_run.unwrap_or(0) as f64),
        Column::drawn("active", "Collecting", move |one: &Listed, _, _| {
            let id = one.source.id.clone();
            let turn = hand.hear(move |app, on: &bool, _, cx| {
                app.change(|rows| rows.sources.update(&id, |row| row.active = *on), cx);
            });
            let label = format!("Collect from {}", one.source.name);
            Cell::element(Switch::new("active", label).checked(one.source.active).on_change(turn))
        })
        .width(px(104.0))
        .end()
        .stack(StackPlace::None),
    ]
}

fn actions(source: &Source, hand: &Hand) -> Vec<RowAction> {
    let (id, active) = (source.id.clone(), source.active);
    let run = hand.act({
        let id = id.clone();
        move |app, window, cx| app.run(&id, window, cx)
    });
    let turn = hand.act({
        let id = id.clone();
        move |app, _, cx| {
            app.change(|rows| rows.sources.update(&id, |row| row.active = !active), cx);
        }
    });
    let remove = hand.act(move |app, _, cx| {
        app.change(|rows| rows.sources.remove(&id), cx);
    });
    let turn = match active {
        true => RowAction::new("Pause", turn).icon(icons::PAUSE),
        false => RowAction::new("Resume", turn).icon(icons::PLAY),
    };
    vec![
        RowAction::new("Run now", run).icon(icons::REFRESH_CW).inline(),
        turn,
        RowAction::new("Remove", remove)
            .icon(icons::TRASH_2)
            .destructive()
            .apart(),
    ]
}

pub fn draw(app: &Casework, view: &CaseView, hand: &Hand, cx: &mut Context<Casework>) -> ShellPage {
    let status = if !app.prefs.collecting {
        "The collectors are paused in Settings.".to_owned()
    } else if view.row.status == CaseStatus::Closed {
        "The case is closed, so its collectors rest.".to_owned()
    } else {
        let every = app.prefs.every;
        format!("A collector runs every {every} seconds, taking the source that has waited longest.")
    };
    let case = view.row.id.clone();
    let new = Button::new("new", "New")
        .icon(icons::PLUS)
        .on_click(hand.press(move |app, window, cx| app.asked = Some(Asked::source(&case, window, cx))));
    let header = PageHeader::new("header", "Sources")
        .count(view.sources.len().to_string())
        .description(status)
        .action(new);
    let rows = view.sources.iter().map(|source| {
        let mine = |capture: &&crate::model::Capture| capture.source.as_ref() == Some(&source.id);
        Listed {
            source: source.clone(),
            about: source
                .targets
                .iter()
                .map(|id| view.entity(id).map_or(id, |row| &row.name).clone())
                .collect(),
            captures: view.captures.iter().filter(mine).count(),
        }
    });
    let acts = hand.clone();
    let table = Table::new(
        "sources",
        "Sources",
        rows.collect::<Vec<_>>(),
        |one| one.source.id.clone(),
        columns(Clock::read(cx), hand),
    )
    .named(|one| one.source.name.clone())
    .auto_rows()
    .actions(move |one| actions(&one.source, &acts))
    .empty("No source yet. New adds one for the collectors to read.");
    ShellPage::new().child(header).child(table)
}
