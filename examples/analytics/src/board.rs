//! The dashboards a person arranges: in edit mode their widgets are moved, sized and taken off, and
//! the others dragged in from the palette. Done keeps that, Cancel throws it away, and Reset puts
//! the dashboard as it came in the edits.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, SharedString, Window, prelude::*};
use sokkel_gpui::{Button, ControlSize, Empty, icons};
use sokkel_gpui_charts::{DashboardArrange, DashboardEdit, DashboardEditActions, DashboardItem, DashboardWidget};

use crate::app::{Analytics, Hand};
use crate::model::{BoardId, BoardLayout, Offer, WIDGETS};
use crate::panels::{self, Feed};
use crate::reads::Reads;

/// The buttons of the page's head that arrange `board`.
pub fn actions(app: &Analytics, board: BoardId, hand: &Hand) -> DashboardEditActions {
    let save = move |app: &mut Analytics, panels: &[DashboardItem], _: &mut Window, _: &mut Context<Analytics>| {
        let layout = BoardLayout {
            id: board.id().to_owned(),
            panels: panels.to_vec(),
        };
        app.layouts.upsert(layout).ok();
    };
    DashboardEditActions::new("edit", &app.edit, app.kept_layout(board))
        .default_layout(&board.layout())
        .on_change(hand.hear(|app, edit: &DashboardEdit, _, _| app.edit = edit.clone()))
        .on_save(hand.hear(save))
}

/// The dashboard itself.
pub fn draw(app: &Analytics, board: BoardId, reads: &Rc<Reads>, hand: &Hand) -> AnyElement {
    let kept = app.kept_layout(board);
    let layout = app.edit.layout(kept);
    if layout.is_empty() && !app.edit.editing() {
        let start = Button::new("start", "Edit")
            .size(ControlSize::Sm)
            .icon(icons::PENCIL)
            .on_click(hand.press(move |app, _, _| {
                let kept = app.kept_layout(board).to_vec();
                app.edit.edit(&kept);
            }));
        return Empty::new("nothing", "Nothing on this dashboard")
            .icon(icons::LAYOUT_DASHBOARD)
            .description("Edit it and drag in the figures and panels to show.")
            .action(start)
            .into_any_element();
    }
    let feed = app.feed();
    let (reads, own) = (reads.clone(), hand.clone());
    let label = |item: &DashboardItem| Offer::of(&item.id).map_or_else(SharedString::default, |one| one.label().into());
    let draw = move |item: &DashboardItem, window: &mut Window, cx: &mut App| match Offer::of(&item.id) {
        Some(offer) => panels::draw(item.id.clone(), offer.widget, &reads, &feed, &own, window, cx),
        None => gpui::Empty.into_any_element(),
    };
    let placed = |offer: &&Offer| layout.iter().any(|item| *item.id == *offer.id);
    let offers = WIDGETS.iter().filter(|offer| !placed(offer)).map(|offer| {
        DashboardWidget::new(offer.id, offer.label())
            .icon(offer.icon)
            .span(offer.span)
    });
    let adds = hand.clone();
    let add = move |added: &DashboardWidget, index: usize, window: &mut Window, cx: &mut App| {
        let item = DashboardItem::new(added.id.clone(), added.span);
        let add = move |app: &mut Analytics, _: &mut Window, _: &mut Context<Analytics>| {
            let mut layout = app.edit.layout(app.kept_layout(board)).to_vec();
            layout.insert(index.min(layout.len()), item.clone());
            app.edit.change(&layout);
        };
        adds.act(add)(window, cx);
    };
    DashboardArrange::new("board", layout, label, draw)
        .arranging(app.edit.editing())
        .palette(offers, add)
        .on_change(hand.hear(|app, layout: &[DashboardItem], _, _| app.edit.change(layout)))
        .into_any_element()
}

impl Analytics {
    fn kept_layout(&self, board: BoardId) -> &[DashboardItem] {
        self.layouts.get(board.id()).map_or(&[], |layout| &layout.panels)
    }

    /// What the live feed shows beside the figures.
    pub fn feed(&self) -> Feed {
        Feed {
            seen: self.prefs.feed_seen,
            read: self.feed_read.clone().into(),
            streaming: self.streaming,
            turn: self.turn_stream(),
        }
    }
}
