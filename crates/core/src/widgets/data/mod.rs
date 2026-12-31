//! The parts for data on a page: tables, trees, badges, boards, walls and runs.

mod activity_list;
mod agenda;
mod alert_ticker;
mod api_link;
mod api_playground;
mod asset_grid;
mod attachment_list;
mod badge;
mod bar_list;
mod board;
mod board_item_panel;
mod calendar;
mod carry;
mod check_list;
mod chip;
mod code_readout;
mod consequence_list;
mod countdown;
mod departure_board;
mod description_list;
mod download_button;
mod drag;
mod example_list;
mod file_grid;
mod file_list;
mod file_preview;
mod filter_bar;
mod filter_chip;
mod filters;
mod fitted;
mod freshness;
mod io_card;
mod item;
mod item_card;
mod json_tree;
mod lazy_column;
mod line_badge;
mod list_row;
mod message_row;
mod meter;
mod person_row;
mod pieces;
mod profile_row;
mod progress_bar;
mod progress_cell;
mod qr_code;
mod range_select;
mod rows;
mod run_timeline;
mod schema_view;
mod selection_bar;
mod series_scope_dialog;
mod sortable_grid;
mod star_button;
mod stat;
mod status_wall;
pub(in crate::widgets) mod sticky;
mod table;
mod tag_chips;
mod task_card;
mod tree;
mod uptime_bar;

pub use activity_list::*;
pub use agenda::*;
pub use alert_ticker::*;
pub use api_link::*;
pub use api_playground::*;
pub use asset_grid::*;
pub use attachment_list::*;
pub use badge::*;
pub use bar_list::*;
pub use board::*;
pub use board_item_panel::*;
pub use calendar::*;
pub use carry::*;
pub use check_list::*;
pub use chip::*;
pub use code_readout::*;
pub use consequence_list::*;
pub use countdown::*;
pub use departure_board::*;
pub use description_list::*;
pub use download_button::*;
pub use drag::*;
pub use example_list::*;
pub use file_grid::*;
pub use file_list::*;
pub use file_preview::*;
pub use filter_bar::*;
pub use filter_chip::*;
pub use filters::*;
pub use freshness::*;
pub use io_card::*;
pub use item::*;
pub use item_card::*;
pub use json_tree::*;
pub use lazy_column::*;
pub use line_badge::*;
pub use list_row::*;
pub use message_row::*;
pub use meter::*;
pub use person_row::*;
pub use profile_row::*;
pub use progress_bar::*;
pub use progress_cell::*;
pub use qr_code::*;
pub use range_select::*;
pub use rows::*;
pub use run_timeline::*;
pub use schema_view::*;
pub use selection_bar::*;
pub use series_scope_dialog::*;
pub use sortable_grid::*;
pub use star_button::*;
pub use stat::*;
pub use status_wall::*;
pub use sticky::*;
pub use table::*;
pub use tag_chips::*;
pub use task_card::*;
pub use tree::*;
pub use uptime_bar::*;

use gpui::{App, Div, ElementId, Pixels, Role, SharedString, Stateful, Window, div, prelude::*};

use super::button::Click;
use crate::{Focus, Tokens, probe};
pub use fitted::{Fitted, fitted};

/// Makes `el` a press target: its role and its name, its stop in the tab order, and a press that
/// stops there, so a row or a card around it is not pressed too.
fn press(
    el: Div,
    id: impl Into<ElementId>,
    role: Role,
    name: impl Into<SharedString>,
    focus: &Focus,
    click: Click,
) -> Stateful<Div> {
    let name = name.into();
    el.id(id)
        .role(role)
        .aria_label(name.clone())
        .track_focus(&focus.handle.clone().tab_stop(true))
        .cursor_pointer()
        .on_click(move |event, window, cx| {
            cx.stop_propagation();
            click(event, window, cx);
        })
        .child(probe(name))
}

/// Below 768, the finger's area around a press target drawn smaller than one: a child of it, as
/// wide as it is and `beside` more at each side.
fn finger(t: &Tokens, drawn: Pixels, beside: Pixels, click: &Click) -> Option<Stateful<Div>> {
    let more = (t.length("spacing-finger") - drawn) / 2.0;
    let click = click.clone();
    (t.phone && more > gpui::px(0.0)).then(|| {
        div()
            .id("finger")
            .absolute()
            .top(-more)
            .bottom(-more)
            .left(-beside)
            .right(-beside)
            .on_click(move |event, window: &mut Window, cx: &mut App| {
                cx.stop_propagation();
                click(event, window, cx);
            })
    })
}
