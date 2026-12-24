//! Calendar, ported one to one from sokkel-ui's `examples/calendar/web`: the day, the week, the
//! month and an agenda, with events made, dragged, repeated and shared across calendars and zones.

mod app;
pub mod book;
pub mod data;
mod dialog;
mod pages;
mod parts;
pub mod prefs;
mod settings;
pub mod shown;

pub use app::Calendar;
