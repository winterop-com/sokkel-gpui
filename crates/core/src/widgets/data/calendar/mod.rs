//! Calendars: a week's hours, a month, a day as a list, and what an event is, after sokkel-ui's
//! `components/calendar`. Moments are milliseconds since the epoch, told in one zone.

mod change;
mod day_strip;
mod event_details;
mod hand;
mod layout;
mod month_grid;
mod opening;
mod week_grid;

pub use change::*;
pub use day_strip::*;
pub use event_details::*;
pub use layout::*;
pub use month_grid::*;
pub use week_grid::*;
pub(super) use {
    hand::event_name,
    opening::{Opening, Shown, opens},
};
