//! The calendars, the people and the events as the server keeps them, after the web's
//! `sim/calendar.ts`: the seed is placed around the day the demo starts on.

use serde::{Deserialize, Serialize};
use sokkel_gpui::dates::at_clock;
use sokkel_gpui::{Day, EventReply, KindColor, RepeatFrequency, RepeatRule, WORKING_DAYS, Zone};
use tidevann_shared::backend::Row;

/// The zones a calendar can be shown in, the first where its people work and its events were made.
pub const ZONES: [(&str, &str); 7] = [
    ("Europe/Oslo", "Oslo"),
    ("Europe/London", "London"),
    ("UTC", "UTC"),
    ("America/New_York", "New York"),
    ("America/Los_Angeles", "Los Angeles"),
    ("Asia/Tokyo", "Tokyo"),
    ("Australia/Sydney", "Sydney"),
];

pub const HOME_ZONE: &str = ZONES[0].0;

pub fn zone_label(id: &str) -> &str {
    ZONES
        .iter()
        .find(|(zone, _)| *zone == id)
        .map_or(id, |(_, label)| label)
}

/// A zone by its name; UTC for one this machine does not know.
pub fn zone_of(id: &str) -> Zone {
    Zone::named(id).unwrap_or_else(Zone::utc)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CalendarId {
    Team,
    OnCall,
    Harbor,
    Juniper,
    Larkspur,
}

impl CalendarId {
    pub const ALL: [Self; 5] = [Self::Team, Self::OnCall, Self::Harbor, Self::Juniper, Self::Larkspur];

    pub fn id(self) -> &'static str {
        match self {
            Self::Team => "team",
            Self::OnCall => "oncall",
            Self::Harbor => "harbor",
            Self::Juniper => "juniper",
            Self::Larkspur => "larkspur",
        }
    }

    pub fn of(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|calendar| calendar.id() == id)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Team => "Team",
            Self::OnCall => "On call",
            project => project.id(),
        }
    }

    pub fn color(self) -> KindColor {
        match self {
            Self::Team => KindColor::Green,
            Self::OnCall => KindColor::Pink,
            Self::Harbor => KindColor::Blue,
            Self::Juniper => KindColor::Violet,
            Self::Larkspur => KindColor::Teal,
        }
    }
}

pub const PEOPLE: [&str; 4] = ["ada", "grace", "linus", "margaret"];

/// Who is signed in.
pub const ME: &str = "ada";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reply {
    Yes,
    Maybe,
    No,
    Waiting,
}

impl From<Reply> for EventReply {
    fn from(reply: Reply) -> Self {
        match reply {
            Reply::Yes => Self::Accepted,
            Reply::Maybe => Self::Tentative,
            Reply::No => Self::Declined,
            Reply::Waiting => Self::Unanswered,
        }
    }
}

impl From<EventReply> for Reply {
    fn from(reply: EventReply) -> Self {
        match reply {
            EventReply::Accepted => Self::Yes,
            EventReply::Tentative => Self::Maybe,
            EventReply::Declined => Self::No,
            EventReply::Unanswered => Self::Waiting,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Guest {
    pub name: String,
    pub reply: Reply,
    /// When the invitation went out; the guest answers a few seconds after. None for one that
    /// waits on.
    #[serde(default)]
    pub asked: Option<i64>,
}

impl Guest {
    pub fn new(name: &str, reply: Reply) -> Self {
        Self {
            name: name.to_owned(),
            reply,
            asked: None,
        }
    }
}

/// When an event is: from a moment to another, or whole days, its last included.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum When {
    Timed {
        start: i64,
        end: i64,
    },
    Days {
        #[serde(with = "day")]
        first: Day,
        #[serde(with = "day")]
        last: Day,
    },
}

impl When {
    /// As a calendar in `zone` gives it: whole days by the midnights of the first and the last.
    pub fn of(all_day: bool, start: i64, end: i64, zone: &Zone) -> Self {
        if all_day {
            Self::Days {
                first: zone.day_at(start),
                last: zone.day_at(end),
            }
        } else {
            Self::Timed { start, end }
        }
    }

    pub fn all_day(self) -> bool {
        matches!(self, Self::Days { .. })
    }
}

/// How an event repeats, as it is kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "Kept", into = "Kept")]
pub struct Rule(pub RepeatRule);

#[derive(Serialize, Deserialize)]
struct Kept {
    frequency: String,
    interval: u32,
    weekdays: Vec<u32>,
    until: Option<String>,
    count: Option<u32>,
}

const FREQUENCIES: [(RepeatFrequency, &str); 4] = [
    (RepeatFrequency::Daily, "daily"),
    (RepeatFrequency::Weekly, "weekly"),
    (RepeatFrequency::Monthly, "monthly"),
    (RepeatFrequency::Yearly, "yearly"),
];

impl From<Rule> for Kept {
    fn from(Rule(rule): Rule) -> Self {
        let named = FREQUENCIES.iter().find(|(frequency, _)| *frequency == rule.frequency);
        Self {
            frequency: named.map_or("weekly", |(_, name)| name).to_owned(),
            interval: rule.interval,
            weekdays: rule.weekdays,
            until: rule.until.map(|day| day.to_string()),
            count: rule.count,
        }
    }
}

impl From<Kept> for Rule {
    fn from(kept: Kept) -> Self {
        let named = FREQUENCIES.iter().find(|(_, name)| *name == kept.frequency);
        Self(RepeatRule {
            frequency: named.map_or(RepeatFrequency::Weekly, |(frequency, _)| *frequency),
            interval: kept.interval,
            weekdays: kept.weekdays,
            until: kept.until.and_then(|day| Day::parse(&day)),
            count: kept.count,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EventRow {
    pub id: String,
    pub title: String,
    pub calendar: CalendarId,
    /// The first time it happens.
    pub when: When,
    /// The zone whose clock it repeats by.
    pub zone: String,
    pub location: Option<String>,
    pub notes: Option<String>,
    pub organizer: String,
    pub guests: Vec<Guest>,
    pub repeat: Option<Rule>,
    /// The days, of their own start, of the times taken out of a series.
    #[serde(with = "days")]
    pub skip: Vec<Day>,
}

impl Row for EventRow {
    fn id(&self) -> &str {
        &self.id
    }
}

impl EventRow {
    /// Whether the person signed in may change it: only the one who made it may.
    pub fn mine(&self) -> bool {
        self.organizer == ME
    }

    pub fn rule(&self) -> Option<&RepeatRule> {
        self.repeat.as_ref().map(|rule| &rule.0)
    }

    /// The day it first happens on, by its own clock.
    pub fn first_day(&self) -> Day {
        match self.when {
            When::Timed { start, .. } => zone_of(&self.zone).day_at(start),
            When::Days { first, .. } => first,
        }
    }

    pub fn reply_of(&self, name: &str) -> Option<Reply> {
        self.guests
            .iter()
            .find(|guest| guest.name == name)
            .map(|guest| guest.reply)
    }
}

/// A day as `YYYY-MM-DD`.
mod day {
    use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
    use sokkel_gpui::Day;

    pub fn serialize<S: Serializer>(day: &Day, to: S) -> Result<S::Ok, S::Error> {
        day.to_string().serialize(to)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Day, D::Error> {
        let text = String::deserialize(from)?;
        Day::parse(&text).ok_or_else(|| D::Error::custom("no day"))
    }
}

mod days {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use sokkel_gpui::Day;

    pub fn serialize<S: Serializer>(days: &[Day], to: S) -> Result<S::Ok, S::Error> {
        let days: Vec<String> = days.iter().map(|day| day.to_string()).collect();
        days.serialize(to)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<Day>, D::Error> {
        let days = Vec::<String>::deserialize(from)?;
        Ok(days.iter().filter_map(|day| Day::parse(day)).collect())
    }
}

/// An event of the seed, placed by days from today.
struct Seed {
    today: Day,
    zone: Zone,
}

impl Seed {
    fn event(&self, id: &str, title: &str, calendar: CalendarId, organizer: &str, when: When) -> EventRow {
        EventRow {
            id: id.to_owned(),
            title: title.to_owned(),
            calendar,
            when,
            zone: HOME_ZONE.to_owned(),
            location: None,
            notes: None,
            organizer: organizer.to_owned(),
            guests: Vec::new(),
            repeat: None,
            skip: Vec::new(),
        }
    }

    /// From an hour and minute to another, `days` from today in Oslo.
    fn at(&self, days: i32, from: (i64, i64), to: (i64, i64)) -> When {
        let at = |(hour, minute)| at_clock(self.today.plus(days), hour * 60 + minute, &self.zone);
        When::Timed {
            start: at(from),
            end: at(to),
        }
    }

    fn days(&self, first: i32, last: i32) -> When {
        When::Days {
            first: self.today.plus(first),
            last: self.today.plus(last),
        }
    }
}

impl EventRow {
    fn place(mut self, place: &str) -> Self {
        self.location = Some(place.to_owned());
        self
    }

    fn note(mut self, note: &str) -> Self {
        self.notes = Some(note.to_owned());
        self
    }

    fn with(mut self, guests: &[(&str, Reply)]) -> Self {
        self.guests = guests.iter().map(|(name, reply)| Guest::new(name, *reply)).collect();
        self
    }

    fn every(mut self, rule: RepeatRule) -> Self {
        self.repeat = Some(Rule(rule));
        self
    }
}

/// The calendar as the demo starts; on the web today is always a Thursday, here it is the day it is.
pub fn seed(today: Day) -> Vec<EventRow> {
    use CalendarId::{Harbor, Juniper, Larkspur, OnCall, Team};
    use Reply::{Maybe, No, Waiting, Yes};
    let s = Seed {
        today,
        zone: zone_of(HOME_ZONE),
    };
    let weekly = || RepeatRule::new(RepeatFrequency::Weekly);
    let mut standup = s
        .event("standup", "Standup", Team, "grace", s.at(-24, (9, 15), (9, 30)))
        .every(weekly().weekdays(WORKING_DAYS))
        .with(&[("ada", Yes), ("linus", Yes), ("margaret", Yes)])
        .place("Video call");
    standup.skip = vec![today.plus(1)];
    vec![
        standup,
        s.event("planning", "Planning", Team, "ada", s.at(-31, (10, 0), (11, 0)))
            .every(weekly())
            .with(&[("grace", Yes), ("linus", Yes), ("margaret", Maybe)])
            .place("Room Fjord")
            .note("What goes into Ready this week, and who takes it."),
        s.event("retro", "Retro", Team, "margaret", s.at(-20, (14, 0), (15, 0)))
            .every(weekly().interval(2))
            .with(&[("ada", Yes), ("grace", Yes), ("linus", No)])
            .place("Room Fjord"),
        s.event(
            "one-on-one",
            "1:1 ada and grace",
            Team,
            "grace",
            s.at(-29, (13, 0), (13, 30)),
        )
        .every(weekly())
        .with(&[("ada", Yes)])
        .place("Video call"),
        s.event(
            "juniper-sync",
            "juniper sync",
            Juniper,
            "ada",
            s.at(-14, (14, 0), (14, 45)),
        )
        .every(weekly().until(today.plus(42)))
        .with(&[("linus", Yes), ("grace", No)])
        .place("Video call")
        .note("Where the import-orders work stands, and what blocks it."),
        s.event(
            "month-review",
            "Monthly review",
            Team,
            "ada",
            s.at(-30, (15, 0), (16, 0)),
        )
        .every(RepeatRule::new(RepeatFrequency::Monthly))
        .with(&[("grace", Yes), ("linus", Maybe), ("margaret", Yes)])
        .place("Room Fjord"),
        s.event("oncall-grace", "On call: grace", OnCall, "grace", s.days(-10, -4)),
        s.event("oncall-linus", "On call: linus", OnCall, "linus", s.days(-3, 3)),
        s.event(
            "oncall-margaret",
            "On call: margaret",
            OnCall,
            "margaret",
            s.days(4, 10),
        ),
        s.event("oncall-ada", "On call: ada", OnCall, "ada", s.days(11, 17)),
        s.event(
            "incident-review",
            "Incident review: nightly-export",
            OnCall,
            "linus",
            s.at(-1, (13, 0), (14, 30)),
        )
        .with(&[("ada", Yes), ("grace", Yes)])
        .place("Video call")
        .note("Two failed nights in a row on an empty orders feed. What the alert should have said."),
        s.event(
            "harbor-design",
            "Design review: harbor",
            Harbor,
            "margaret",
            s.at(0, (11, 0), (12, 0)),
        )
        .with(&[("ada", Waiting), ("grace", Yes), ("linus", Maybe)])
        .place("Room Fjord")
        .note("The dark palette for the run graph, and the empty states."),
        s.event(
            "harbor-release",
            "Release harbor 1.4",
            Harbor,
            "linus",
            s.at(-2, (15, 0), (15, 45)),
        )
        .with(&[("ada", Yes), ("margaret", Yes)])
        .place("api.example.org"),
        s.event("harbor-freeze", "harbor change freeze", Harbor, "linus", s.days(1, 1)),
        s.event(
            "harbor-release-2",
            "Release harbor 1.5",
            Harbor,
            "ada",
            s.at(6, (11, 0), (11, 30)),
        )
        .with(&[("linus", Yes), ("margaret", Waiting)])
        .place("api.example.org"),
        s.event(
            "larkspur-plan",
            "larkspur planning",
            Larkspur,
            "ada",
            s.at(0, (13, 0), (14, 0)),
        )
        .with(&[("grace", Yes), ("margaret", Yes)])
        .place("Room Skog"),
        s.event(
            "larkspur-pairing",
            "Pairing: send-digest",
            Larkspur,
            "linus",
            s.at(0, (13, 30), (15, 0)),
        )
        .with(&[("ada", Maybe)]),
        s.event(
            "larkspur-workshop",
            "larkspur workshop",
            Larkspur,
            "grace",
            s.at(5, (9, 0), (16, 0)),
        )
        .with(&[("ada", Waiting), ("linus", Yes), ("margaret", Yes)])
        .place("Bergen")
        .note("A day on the sync-inventory rewrite. Bring the numbers from the last three runs."),
        s.event("juniper-launch", "juniper launch", Juniper, "linus", s.days(13, 13)),
        s.event("focus", "Focus: export formats", Team, "ada", s.at(1, (9, 30), (12, 0))),
        s.event("team-day", "Team day", Team, "margaret", s.at(14, (9, 0), (16, 0)))
            .with(&[("ada", Yes), ("grace", Yes), ("linus", Waiting)])
            .place("Oslo"),
        s.event("ada-away", "ada away", Team, "ada", s.days(18, 28)),
        s.event("grace-away", "grace away", Team, "grace", s.days(-2, -2)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_comes_back() {
        let rows = seed(Day::from_ymd(2026, 12, 3));
        let written = serde_json::to_string(&rows).expect("the events are written");
        let read: Vec<EventRow> = serde_json::from_str(&written).expect("and read");
        assert_eq!(read, rows);
        assert_eq!(rows.len(), 23);
    }
}
