//! What lasts only while the app is open: who is around, who is typing where, the call, and the
//! message a search landed on.

use std::collections::{BTreeMap, BTreeSet};

use sokkel_gpui::Presence;
use sokkel_gpui::seconds::format_length;

use crate::model::{ME, Message};

/// A call going on in a conversation, and the state of each person on it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Call {
    pub channel: String,
    pub started: i64,
    /// Who has joined besides the reader, in the order they came.
    pub joined: Vec<String>,
    pub muted: BTreeSet<String>,
    pub hands: BTreeSet<String>,
    pub speaking: Option<String>,
}

/// Puts `who` among them, or takes them out.
pub fn set(among: &mut BTreeSet<String>, who: &str, on: bool) {
    if on {
        among.insert(who.to_owned());
    } else {
        among.remove(who);
    }
}

impl Call {
    /// How long it has run: `4:05`, `1:02:09`.
    pub fn length(&self, now: i64) -> String {
        format_length((now - self.started) as f64 / 1000.0)
    }

    /// The message the reader leaves behind: who was on it, and for how long.
    pub fn farewell(&self, now: i64) -> Message {
        let minutes = (now - self.started + 30_000) / 60_000;
        let who = match self.joined.is_empty() {
            true => "Nobody joined.".to_owned(),
            false => format!("With {}.", self.joined.join(", ")),
        };
        Message {
            channel: self.channel.clone(),
            author: ME.to_owned(),
            at: now,
            text: format!("Call ended after {} min. {who}", minutes.max(1)),
            ..Message::default()
        }
    }
}

pub struct Live {
    pub presence: BTreeMap<String, Presence>,
    /// Who is typing, by a conversation's id or `thread:<message id>`, the latest last.
    pub typing: Vec<(String, String)>,
    pub call: Option<Call>,
    /// The message landed on, and when its mark goes.
    pub landed: Option<(String, i64)>,
}

/// The place a thread is written in.
pub fn thread_place(parent: &str) -> String {
    format!("thread:{parent}")
}

impl Default for Live {
    fn default() -> Self {
        let around = [
            (ME, Presence::Active),
            ("grace", Presence::Active),
            ("linus", Presence::Away),
            ("margaret", Presence::Active),
        ];
        Self {
            presence: around.map(|(who, presence)| (who.to_owned(), presence)).into(),
            typing: Vec::new(),
            call: None,
            landed: None,
        }
    }
}

impl Live {
    pub fn presence(&self, who: &str) -> Presence {
        self.presence.get(who).copied().unwrap_or(Presence::Offline)
    }

    pub fn set_typing(&mut self, place: &str, who: &str, typing: bool) {
        self.typing.retain(|(there, one)| there != place || one != who);
        if typing {
            self.typing.push((place.to_owned(), who.to_owned()));
        }
    }

    pub fn typing_at(&self, place: &str) -> Vec<&str> {
        let there = self.typing.iter().filter(|(there, _)| there == place);
        there.map(|(_, who)| who.as_str()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_says_who_was_on_it() {
        let mut call = Call {
            channel: "harbor".into(),
            started: 1000,
            ..Call::default()
        };
        assert_eq!(call.farewell(20_000).text, "Call ended after 1 min. Nobody joined.");
        call.joined = vec!["grace".into(), "linus".into()];
        assert_eq!(
            call.farewell(151_000).text,
            "Call ended after 3 min. With grace, linus."
        );
        assert_eq!(call.length(246_000), "4:05");
    }

    #[test]
    fn typing_is_told_apart_by_place() {
        let mut live = Live::default();
        live.set_typing("harbor", "grace", true);
        live.set_typing("harbor", "linus", true);
        live.set_typing(&thread_place("m-1"), "grace", true);
        live.set_typing("harbor", "grace", true);
        assert_eq!(live.typing_at("harbor"), ["linus", "grace"]);
        live.set_typing("harbor", "linus", false);
        assert_eq!(live.typing_at("harbor"), ["grace"]);
        assert_eq!(live.typing_at("thread:m-1"), ["grace"]);
    }
}
