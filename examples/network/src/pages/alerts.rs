//! The alerts raised, newest first: open ones to acknowledge, one at a time or many, and the
//! acknowledged ones kept until they are cleared.

use gpui::{App, div, prelude::*, px};
use sokkel_gpui::{
    Button, Cell, Chip, Column, ControlSize, PageHeader, RowAction, ShellPage, StackPlace, Table, Zone, icons, now,
    tokens, zone,
};

use super::{choose, two_lines};
use crate::app::{Asked, Hand, Network};
use crate::format::moment;
use crate::model::{Alert, Showing};

fn columns(now: i64, zone: &Zone) -> [Column<Alert>; 4] {
    let (raised, acked) = (zone.clone(), zone.clone());
    [
        Column::drawn("alert", "Alert", |alert: &Alert, window, cx| {
            let t = tokens(window, cx);
            let detail = div().child(alert.detail.clone());
            Cell::element(two_lines(alert.title.clone(), detail, &t))
        })
        .share(px(256.0), 2.0)
        .sort(|alert| alert.title.clone())
        .free_title(),
        Column::drawn("kind", "Kind", |alert: &Alert, _, cx| {
            Cell::element(Chip::status("kind", alert.kind.status(), cx).label(alert.kind.label()))
        })
        .width(px(144.0))
        .sort(|alert| alert.kind.key())
        .stack(StackPlace::Secondary),
        Column::new("at", "Raised", move |alert: &Alert| moment(alert.at, now, &raised))
            .width(px(120.0))
            .sort(|alert| alert.at)
            .stack(StackPlace::Secondary),
        Column::drawn("state", "State", move |alert: &Alert, _, cx| {
            Cell::element(match alert.acknowledged {
                Some(at) => Chip::status("state", "succeeded", cx).label(format!("Acked {}", moment(at, now, &acked))),
                None => Chip::status("state", "queued", cx).label("Open"),
            })
        })
        .width(px(152.0))
        .sort(|alert| alert.acknowledged.is_some())
        .stack(StackPlace::Secondary),
    ]
}

/// What can be done with an alert.
fn acts(alert: &Alert, hand: &Hand) -> Vec<RowAction> {
    let act = |label: &'static str, act: fn(&mut Network, &str, &mut gpui::Context<Network>)| {
        let id = alert.id.clone();
        RowAction::new(label, hand.act(move |app, _, cx| act(app, &id, cx)))
    };
    let answer = match alert.acknowledged {
        Some(_) => act("Reopen", |app, id, cx| {
            app.change_alerts([id], |alert| alert.acknowledged = None, cx);
        })
        .icon(icons::ROTATE_CCW),
        None => act("Acknowledge", |app, id, cx| app.acknowledge([id], cx))
            .icon(icons::CHECK)
            .inline(),
    };
    let show = alert.address.clone().map(|address| {
        let show = hand.act(move |app, _, _| {
            app.shown_at = None;
            app.show_on_map(address.clone());
        });
        RowAction::new("Show on the map", show).icon(icons::MAP_PIN)
    });
    let delete = act("Delete", |app, id, cx| app.remove_alerts([id], cx))
        .icon(icons::TRASH_2)
        .destructive()
        .apart();
    [Some(answer), show, Some(delete)].into_iter().flatten().collect()
}

pub fn draw(app: &Network, hand: &Hand, cx: &App) -> ShellPage {
    let open = app.open_alerts();
    let done = app.alerts.rows().len() - open;
    let small = |id: &'static str, label: &'static str| Button::new(id, label).size(ControlSize::Sm);
    let header = PageHeader::new("header", "Alerts")
        .count(format!("{open} open"))
        .action(
            small("clear", "Clear acknowledged")
                .icon(icons::TRASH_2)
                .outline()
                .disabled(done == 0)
                .on_click(hand.press(|app, _, _| app.asked = Some(Asked::Clear))),
        )
        .action(
            small("all", "Acknowledge all")
                .icon(icons::CHECK_CHECK)
                .disabled(open == 0)
                .on_click(hand.press(|app, _, cx| {
                    let open = app.alerts.rows().iter().filter(|alert| alert.acknowledged.is_none());
                    let open: Vec<_> = open.map(|alert| alert.id.clone()).collect();
                    app.acknowledge(open.iter().map(String::as_str), cx);
                })),
        );
    let shown = |alert: &&Alert| match app.showing {
        Showing::Open => alert.acknowledged.is_none(),
        Showing::Acknowledged => alert.acknowledged.is_some(),
        Showing::All => true,
    };
    let mut rows: Vec<Alert> = app.alerts.rows().iter().filter(shown).cloned().collect();
    rows.sort_by_key(|alert| std::cmp::Reverse(alert.at));
    let showing = choose(
        "showing",
        "Show",
        [
            (Showing::Open, format!("Open ({open})")),
            (Showing::Acknowledged, "Acknowledged".into()),
            (Showing::All, "All".into()),
        ],
        app.showing,
        |app, showing| app.showing = showing,
        hand,
    );
    let (bulk, act) = (hand.clone(), hand.clone());
    let key = |alert: &Alert| alert.id.clone().into();
    let table = Table::new("alerts", "Alerts", rows, key, columns(now(cx), &zone(cx)))
        .named(|alert| alert.title.clone())
        .fill()
        .selected(app.checked.iter().cloned())
        .on_select(hand.hear(|app, ids: &[_], _, _| app.checked = ids.to_vec()))
        .bulk(move |ids, _, _| {
            let ids = ids.to_vec();
            Button::new("acknowledge", "Acknowledge")
                .icon(icons::CHECK)
                .outline()
                .size(ControlSize::Sm)
                .on_click(bulk.press(move |app, _, cx| {
                    app.acknowledge(ids.iter().map(AsRef::as_ref), cx);
                    app.checked.clear();
                }))
        })
        .search_by(|alert| format!("{} {} {}", alert.title, alert.detail, alert.kind.label()))
        .toolbar(showing)
        .actions(move |alert| acts(alert, &act))
        .empty(match app.showing {
            Showing::Open => "Nothing to acknowledge. New countries, new processes and spikes show here.",
            _ => "No alerts here.",
        });
    ShellPage::new()
        .fill()
        .child(header)
        .child(div().flex_1().min_h_0().child(table))
}
