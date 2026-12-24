//! How the calendar is drawn, after the web's `settings.ts`.

use serde::{Deserialize, Serialize};
use sokkel_gpui::WeekStart;

use crate::data::{CalendarId, HOME_ZONE};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum View {
    Day,
    Week,
    Month,
    Agenda,
}

impl View {
    pub const ALL: [Self; 4] = [Self::Day, Self::Week, Self::Month, Self::Agenda];
    /// Those drawn as a grid.
    pub const GRIDS: [Self; 3] = [Self::Day, Self::Week, Self::Month];

    pub fn id(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
            Self::Agenda => "agenda",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Day => "Day",
            Self::Week => "Week",
            Self::Month => "Month",
            Self::Agenda => "Agenda",
        }
    }

    pub fn of(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|view| view.id() == id)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub sunday_first: bool,
    /// The working day's first and last hour: the week opens at the first, and a new event is
    /// placed inside them.
    pub day_start: u32,
    pub day_end: u32,
    /// The view the calendar opens on.
    pub default_view: View,
    /// Whether the week shows Saturday and Sunday.
    pub weekends: bool,
    /// The zone every time is shown and typed in.
    pub zone: String,
    /// A second zone whose hours stand beside the first; empty for none.
    pub second_zone: String,
    /// The calendars in the reader's order, and those hidden.
    pub order: Vec<CalendarId>,
    pub hidden: Vec<CalendarId>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            sunday_first: false,
            day_start: 8,
            day_end: 17,
            default_view: View::Week,
            weekends: true,
            zone: HOME_ZONE.to_owned(),
            second_zone: String::new(),
            order: CalendarId::ALL.to_vec(),
            hidden: Vec::new(),
        }
    }
}

impl Prefs {
    pub fn week_start(&self) -> WeekStart {
        if self.sunday_first {
            WeekStart::Sunday
        } else {
            WeekStart::Monday
        }
    }

    pub fn set_hidden(&mut self, calendar: CalendarId, hidden: bool) {
        self.hidden.retain(|one| *one != calendar);
        if hidden {
            self.hidden.push(calendar);
        }
    }
}
