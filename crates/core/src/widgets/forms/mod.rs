//! The pickers for dates and records, and the parts of a form.

mod capability_picker;
mod code_field;
mod component_section;
mod cron_field;
mod date_field;
mod date_time_field;
mod day_picker;
mod drop_zone;
mod file_field;
mod inline_field;
mod issue_count;
mod letter;
mod line_items;
mod mini_month;
mod period_picker;
mod permission_matrix;
mod property_row;
mod reference_field;
mod repeat;
mod repeat_field;
mod repeated_group;
mod schema_form;
mod scrub;
mod section;
mod steps;
mod time_field;
mod time_range;
mod tree_select;
mod unfoldable;
mod upload_tray;
mod wizard_view;

pub use capability_picker::*;
pub use code_field::{CodeField, code_problem, normalize_code};
pub use component_section::*;
pub use cron_field::*;
pub use date_field::*;
pub use date_time_field::*;
pub use day_picker::*;
pub use drop_zone::*;
pub use file_field::*;
pub use inline_field::*;
pub use issue_count::*;
pub use letter::*;
pub use line_items::*;
pub use mini_month::*;
pub use period_picker::*;
pub use permission_matrix::*;
pub use property_row::*;
pub use reference_field::*;
pub use repeat::*;
pub use repeat_field::*;
pub use repeated_group::*;
pub use schema_form::*;
pub use scrub::*;
pub use section::*;
pub use steps::*;
pub use time_field::*;
pub(crate) use time_field::{TimeList, clock_format};
pub use time_range::*;
pub use tree_select::*;
pub use unfoldable::*;
pub use upload_tray::*;
pub use wizard_view::*;

use gpui::{App, ElementId, Window};

use crate::{PopoverHandle, widgets::values::Change};

/// Holds a part's popover as the app says, and tells it when a press or a key turned it.
pub(crate) fn hold_open(
    list: &PopoverHandle,
    part: &ElementId,
    open: Option<bool>,
    change: Option<Change<bool>>,
    window: &mut Window,
    cx: &mut App,
) {
    let is = list.is_open(cx);
    let seen = window.use_keyed_state((part.clone(), "seen open"), cx, |_, _| false);
    if is != *seen.read(cx) {
        seen.update(cx, |seen, _| *seen = is);
        if let Some(change) = change {
            window.defer(cx, move |window, cx| change(&is, window, cx));
        }
    } else if let Some(want) = open.filter(|want| *want != is) {
        let list = list.clone();
        seen.update(cx, |seen, _| *seen = want);
        window.defer(cx, move |window, cx| match want {
            true => list.show(window, cx),
            false => list.hide(window, cx),
        });
    }
}
