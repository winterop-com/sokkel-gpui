//! The pages the rail lists. The overview and revenue are dashboards a person arranges.

use std::rc::Rc;

use gpui::{AnyElement, SharedString, prelude::*, px};
use sokkel_gpui::{Cell, Column, PageHeader, Section, Segment, Segmented, Table};
use tidevann_shared::Demo as _;
use tidevann_shared::backend::Row;

use crate::app::{Analytics, Hand};
use crate::board;
use crate::model::BoardId;
use crate::parts::view_bar;
use crate::reads::Reads;

pub mod customer;
pub mod customers;
pub mod funnels;
pub mod goals;
pub mod invoices;
pub mod reports;

/// The key figures and the panels as the person arranged them.
pub fn overview(app: &Analytics, reads: &Rc<Reads>, hand: &Hand) -> [AnyElement; 3] {
    let before = if reads.view.compare {
        ", against the period before"
    } else {
        ""
    };
    let header = PageHeader::new("header", "Overview")
        .description(format!(
            "{}'s sales, {}{before}.",
            app.prefs.workspace,
            reads.view.range.said()
        ))
        .action(board::actions(app, BoardId::Overview, hand));
    [
        header.into_any_element(),
        view_bar(reads, hand).into_any_element(),
        board::draw(app, BoardId::Overview, reads, hand),
    ]
}

/// The breakdowns of revenue; the invoices behind them are its other page.
pub fn revenue(app: &Analytics, reads: &Rc<Reads>, hand: &Hand) -> [AnyElement; 3] {
    let arrange = board::actions(app, BoardId::Revenue, hand);
    let header = revenue_header().action(arrange).action(turn("breakdowns", hand));
    [
        header.into_any_element(),
        view_bar(reads, hand).into_any_element(),
        board::draw(app, BoardId::Revenue, reads, hand),
    ]
}

fn revenue_header() -> PageHeader {
    PageHeader::new("header", "Revenue")
        .description("What the paying teams pay, where it comes from and where it goes.")
}

/// Turns between revenue's two pages.
fn turn(page: &'static str, hand: &Hand) -> Segmented {
    let turn = hand.hear(|app, to: &SharedString, _, _| {
        app.go(if *to == "invoices" {
            "revenue/invoices"
        } else {
            "revenue"
        });
    });
    let pages = [
        Segment::new("breakdowns", "Breakdowns"),
        Segment::new("invoices", "Invoices"),
    ];
    Segmented::new("page", "Revenue page", pages)
        .value(SharedString::from(page))
        .on_change(turn)
}

/// Which of the saved funnels or reports the address asks for; the first of them where it names none.
pub enum Chosen<T> {
    Saved(T),
    New,
    Missing(String),
}

impl<T: Row + Clone> Chosen<T> {
    pub fn of(id: Option<&str>, saved: &[T]) -> Self {
        let found = match id {
            None => saved.first(),
            Some("new") => None,
            Some(id) => match saved.iter().find(|one| one.id() == id) {
                None => return Self::Missing(id.to_owned()),
                found => found,
            },
        };
        found.map_or(Self::New, |one| Self::Saved(one.clone()))
    }

    pub fn saved(&self) -> Option<&T> {
        match self {
            Self::Saved(one) => Some(one),
            _ => None,
        }
    }
}

/// The saved funnels or reports beside the one shown: each one's id, name and what it is made of.
pub fn saved_list(
    page: &'static str,
    noun: &'static str,
    parts: &'static str,
    empty: &'static str,
    rows: impl IntoIterator<Item = (String, String, String)>,
    chosen: Option<&str>,
    hand: &Hand,
) -> Section {
    let rows: Vec<_> = rows.into_iter().collect();
    let count = rows.len().to_string();
    let hand = hand.clone();
    let columns = [
        Column::new("name", noun, |(_, name, _): &(String, String, String)| name.clone()).share(px(128.0), 1.0),
        Column::new("parts", parts, |(_, _, parts): &(String, String, String)| {
            Cell::text(parts.clone()).muted()
        })
        .width(px(88.0))
        .end(),
    ];
    let list = Table::new("saved", noun, rows, |(id, ..)| id.clone().into(), columns)
        .named(|(_, name, _)| name.clone())
        .list()
        .unframed()
        .compact()
        .opened(chosen.map(|id| SharedString::from(id.to_owned())))
        .on_open(move |(id, ..), window, cx| hand.go(format!("{page}/{id}"))(window, cx))
        .empty(empty);
    Section::new("saved", "Saved").meta(count).flush().child(list)
}
