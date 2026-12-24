//! How the board writes figures, times and states.

use sokkel_gpui::dates::on_clock;
use sokkel_gpui::numbers::locale_number;
use sokkel_gpui::{Day, Zone};

use crate::data::{DAY, HOUR, MINUTE};
use crate::live::Health;

pub fn count(value: f64) -> String {
    locale_number(value.round())
}

pub fn ms(value: f64) -> String {
    format!("{} ms", count(value))
}

/// As fine as a chart draws a share.
pub fn hundredths(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// A share in percent, with two decimals below one and one above.
pub fn rate(value: f64) -> String {
    if value < 1.0 {
        format!("{value:.2}%")
    } else {
        format!("{value:.1}%")
    }
}

/// `Mon, Nov 9`.
pub fn day(day: Day) -> String {
    format!("{}, {}", &day.full()[..3], day.short())
}

/// How long something lasted, said briefly: `42 min`, `2 h 10 min`, `3 days`.
pub fn lasted(ms: i64) -> String {
    let minutes = ((ms + MINUTE / 2) / MINUTE).max(1);
    let hours = minutes / 60;
    match (hours, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (48.., _) => format!("{} days", (hours * HOUR + DAY / 2) / DAY),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// The clock the board's times are written on.
#[derive(Clone, Debug)]
pub struct Clock {
    pub zone: Zone,
    pub twelve: bool,
}

impl Clock {
    fn write(&self, at: i64, seconds: bool) -> String {
        let minutes = on_clock(at, &self.zone).1;
        let (hour, minute) = (minutes / 60, minutes % 60);
        let tail = match seconds {
            true => format!(":{:02}", at.div_euclid(1000).rem_euclid(60)),
            false => String::new(),
        };
        if self.twelve {
            let half = if hour < 12 { "AM" } else { "PM" };
            format!("{}:{minute:02}{tail} {half}", (hour + 11) % 12 + 1)
        } else {
            format!("{hour:02}:{minute:02}{tail}")
        }
    }

    /// `14:02:11`, or `2:02:11 PM`.
    pub fn exact(&self, at: i64) -> String {
        self.write(at, true)
    }

    /// `14:02`, or `2:02 PM`.
    pub fn time(&self, at: i64) -> String {
        self.write(at, false)
    }

    /// `Mon, Nov 9, 14:02`.
    pub fn moment(&self, at: i64) -> String {
        format!("{}, {}", day(self.zone.day_at(at)), self.time(at))
    }
}

/// What the status page says over everything, by the worst state of any service.
pub fn overall(worst: Health) -> &'static str {
    match worst {
        Health::Operational => "All systems operational",
        Health::Maintenance => "Maintenance in progress",
        Health::Degraded => "Some systems are degraded",
        Health::Outage => "Some systems are down",
    }
}
